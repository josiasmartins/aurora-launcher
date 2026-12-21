//! Painel de desempenho por cima do jogo: FPS, CPU, GPU e memória. Não injeta nada no emulador:
//! é uma janela própria, que deixa os cliques passarem, e o FPS é o de quadros entregues à tela.
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO,
};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, RECT, WAIT_TIMEOUT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{GetSystemTimes, OpenProcess, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Conta os quadros novos do monitor (desktop duplication).
struct Frames(IDXGIOutputDuplication);

impl Frames {
    fn new(monitor: HMONITOR) -> Option<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            for a in 0.. {
                let adapter = factory.EnumAdapters1(a).ok()?;
                for o in 0.. {
                    let Ok(output) = adapter.EnumOutputs(o) else { break };
                    if !std::ptr::eq(output.GetDesc().ok()?.Monitor.0, monitor) {
                        continue;
                    }
                    let mut device: Option<ID3D11Device> = None;
                    D3D11CreateDevice(
                        &adapter,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        None,
                        D3D11_CREATE_DEVICE_FLAG(0),
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        None,
                    )
                    .ok()?;
                    return output
                        .cast::<IDXGIOutput1>()
                        .ok()?
                        .DuplicateOutput(&device?)
                        .ok()
                        .map(Frames);
                }
            }
            None
        }
    }

    /// Espera até `ms` por um quadro; `None` = é preciso recriar.
    fn next(&self, ms: u32) -> Option<u32> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut res: Option<IDXGIResource> = None;
        match unsafe { self.0.AcquireNextFrame(ms, &mut info, &mut res) } {
            Ok(()) => {
                let n = if info.LastPresentTime != 0 {
                    info.AccumulatedFrames
                } else {
                    0
                };
                drop(res);
                unsafe { self.0.ReleaseFrame() }.ok()?;
                Some(n)
            }
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => Some(0),
            Err(_) => None,
        }
    }
}

fn times() -> (u64, u64) {
    let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    let mut a: [FILETIME; 3] = unsafe { std::mem::zeroed() };
    let [idle, kernel, user] = &mut a;
    unsafe { GetSystemTimes(idle, kernel, user) };
    (t(a[0]), t(a[1]) + t(a[2]))
}

fn ram() -> (f64, f64) {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut m) };
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    (gb(m.ullTotalPhys - m.ullAvailPhys), gb(m.ullTotalPhys))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Uso do motor 3D das placas de vídeo (o mesmo número do Gerenciador de Tarefas), da mais ocupada.
struct Gpu {
    query: isize,
    counter: isize,
}

impl Gpu {
    fn new() -> Option<Self> {
        let (mut query, mut counter) = (0isize, 0isize);
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 {
                return None;
            }
            let path = wide("\\GPU Engine(*engtype_3D)\\Utilization Percentage");
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
        }
        Some(Gpu { query, counter })
    }

    fn usage(&self) -> Option<f64> {
        unsafe {
            PdhCollectQueryData(self.query);
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut());
            if size == 0 {
                return None;
            }
            let mut buf = vec![0u64; size as usize / 8 + 1];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
                return None;
            }
            let mut per_gpu: HashMap<String, f64> = HashMap::new();
            for it in std::slice::from_raw_parts(items, count as usize) {
                let len = (0..).take_while(|&i| *it.szName.add(i) != 0).count();
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, len));
                // nome: pid_N_luid_0xAAAA_0xBBBB_phys_0_eng_0_engtype_3D
                let adapter = name
                    .split("luid_")
                    .nth(1)
                    .and_then(|r| r.split("_phys").next())
                    .unwrap_or("")
                    .to_string();
                *per_gpu.entry(adapter).or_default() += it.FmtValue.Anonymous.doubleValue;
            }
            per_gpu
                .values()
                .copied()
                .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
                .map(|v| v.min(100.0))
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

struct Panel(HWND);

impl Panel {
    fn new() -> Option<Self> {
        let class = wide("AuroraStats");
        unsafe {
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(
                ex,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if h.is_null() {
                return None;
            }
            SetLayeredWindowAttributes(h, 0, 215, LWA_ALPHA);
            Some(Panel(h))
        }
    }

    /// Escreve a linha no canto superior esquerdo do monitor `area`.
    fn show(&self, text: &str, area: RECT) {
        let text = wide(text);
        let len = text.len() as i32 - 1;
        let h = ((area.bottom - area.top) / 54).max(14);
        unsafe {
            let dc = GetDC(self.0);
            let face = wide("Segoe UI");
            let font = CreateFontW(h, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let old = SelectObject(dc, font);
            let mut size = std::mem::zeroed();
            GetTextExtentPoint32W(dc, text.as_ptr(), len, &mut size);
            let (w, hh, pad) = (size.cx + h, size.cy + h / 3, h / 2);
            SetWindowPos(
                self.0,
                HWND_TOPMOST,
                area.left + pad,
                area.top + pad,
                w,
                hh,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let brush = CreateSolidBrush(0x0018_1210);
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: hh,
                },
                brush,
            );
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, 0x00F0_F0F0);
            TextOutW(dc, pad, h / 6, text.as_ptr(), len);
            SelectObject(dc, old);
            DeleteObject(font);
            DeleteObject(brush);
            ReleaseDC(self.0, dc);
        }
    }

    fn hide(&self) {
        unsafe { ShowWindow(self.0, SW_HIDE) };
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

/// Mostra o painel enquanto o processo `pid` existir e a janela dele estiver na frente.
pub fn start(pid: u32) {
    std::thread::spawn(move || run(pid));
}

fn run(pid: u32) {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let process = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if process.is_null() {
        return;
    }
    let Some(panel) = Panel::new() else { return };
    let gpu = Gpu::new();
    let mut frames: Option<(HMONITOR, Frames)> = None;
    let (mut count, mut since, mut last) = (0u32, Instant::now(), times());
    while unsafe { WaitForSingleObject(process, 0) } == WAIT_TIMEOUT {
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe { DispatchMessageW(&msg) };
        }
        let front = unsafe { GetForegroundWindow() };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(front, &mut owner) };
        if owner != pid {
            panel.hide();
            frames = None;
            (count, since, last) = (0, Instant::now(), times());
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let monitor = unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) };
        if frames.as_ref().is_none_or(|f| f.0 != monitor) {
            frames = Frames::new(monitor).map(|f| (monitor, f));
        }
        match frames.as_ref().map(|f| f.1.next(100)) {
            Some(Some(n)) => count += n,
            Some(None) => frames = None,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
        let dt = since.elapsed().as_secs_f64();
        if dt < 1.0 {
            continue;
        }
        let now = times();
        // o tempo de kernel já inclui o ocioso
        let total = now.1.saturating_sub(last.1).max(1);
        let cpu = 100.0 * total.saturating_sub(now.0.saturating_sub(last.0)) as f64 / total as f64;
        let fps = frames
            .as_ref()
            .map_or("—".to_string(), |_| format!("{:.0}", count as f64 / dt));
        let gpu = gpu
            .as_ref()
            .and_then(Gpu::usage)
            .map_or("—".to_string(), |v| format!("{v:.0}%"));
        let (used, all) = ram();
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        unsafe { GetMonitorInfoW(monitor, &mut info) };
        panel.show(
            &format!("FPS {fps}   CPU {cpu:.0}%   GPU {gpu}   RAM {used:.1}/{all:.0} GB"),
            info.rcMonitor,
        );
        (count, since, last) = (0, Instant::now(), now);
    }
    unsafe { CloseHandle(process) };
}

#[cfg(test)]
mod tests {
    /// AURORA_PID = processo com uma janela em primeiro plano.
    #[test]
    #[ignore]
    fn overlay() {
        super::run(std::env::var("AURORA_PID").unwrap().parse().unwrap());
    }
}
