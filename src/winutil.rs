//! Utilidades Win32: trazer o Aurora à frente, minimizar, teclas globais, encerrar jogo.
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateRectRgn, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F11;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, FindWindowExW, GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SetCursorPos,
    SetForegroundWindow, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, GW_OWNER, HWND_NOTOPMOST,
    HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_MINIMIZE, SW_RESTORE, WM_KEYDOWN, WM_KEYUP, WS_CAPTION, WS_EX_TOPMOST, WS_MAXIMIZEBOX,
};

/// A janela do Aurora: título "Aurora" E deste processo (uma pasta do Explorer chamada Aurora tem o mesmo título).
fn hwnd() -> windows_sys::Win32::Foundation::HWND {
    let title: Vec<u16> = "Aurora\0".encode_utf16().collect();
    let mut h: HWND = std::ptr::null_mut();
    loop {
        unsafe {
            h = FindWindowExW(std::ptr::null_mut(), h, std::ptr::null(), title.as_ptr());
            let mut pid = 0;
            if h.is_null() || (GetWindowThreadProcessId(h, &mut pid) != 0 && pid == std::process::id()) {
                return h;
            }
        }
    }
}

/// Quanto a janela em tela cheia passa da tela, para baixo.
const PAST_SCREEN: i32 = 2;
/// Se o recorte abaixo está aplicado (para tirá-lo ao voltar para janela).
static CLIPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Se a janela está exatamente do tamanho da tela (tela cheia), deixa-a 2 pontos mais alta e recorta o excesso.
fn stretch_past_screen(h: HWND, extra_flags: u32) -> bool {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(h, &mut r) == 0
            || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
        {
            return false;
        }
        let m = mi.rcMonitor;
        if (r.left, r.top, r.right, r.bottom) != (m.left, m.top, m.right, m.bottom) {
            return false;
        }
        let (w, hgt) = (m.right - m.left, m.bottom - m.top);
        SetWindowPos(
            h,
            std::ptr::null_mut(),
            m.left,
            m.top,
            w,
            hgt + PAST_SCREEN,
            SWP_NOZORDER | SWP_NOACTIVATE | extra_flags,
        );
        SetWindowRgn(h, CreateRectRgn(0, 0, w, hgt), 1); // o Windows passa a ser dono da região
        true
    }
}

/// Janelas visíveis de um processo.
fn visible_windows(pid: u32) -> Vec<HWND> {
    struct Find(u32, Vec<HWND>);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
        let f = &mut *(l as *mut Find);
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == f.0 && IsWindowVisible(h) != 0 {
            f.1.push(h);
        }
        1
    }
    let mut f = Find(pid, vec![]);
    unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
    f.1
}

/// Quantas vezes o ajuste é refeito numa mesma janela de jogo: se o emulador insiste em voltar ao tamanho dele, o
/// Aurora desiste (ficar brigando com ele faria a tela piscar mais).
const GAME_TRIES: u8 = 3;

/// O mesmo ajuste de `keep_fullscreen_composed` nas janelas do JOGO, enquanto `alive` for verdadeiro. Só mexe numa
/// janela que ficou do tamanho da tela em duas olhadas seguidas (o emulador já terminou de entrar em tela cheia).
pub fn watch_game_windows(pid: u32, alive: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    std::thread::spawn(move || {
        let mut seen: std::collections::HashMap<usize, (bool, u8)> = Default::default();
        while alive.load(std::sync::atomic::Ordering::SeqCst) {
            let windows = visible_windows(pid);
            hide_behind_game(&windows);
            for h in windows {
                let e = seen.entry(h as usize).or_default();
                let full = exactly_monitor(h);
                if full && e.0 && e.1 < GAME_TRIES && stretch_past_screen(h, SWP_ASYNCWINDOWPOS) {
                    e.1 += 1;
                    crate::paths::dbg(&format!("game window kept composed ({}x)", e.1));
                }
                e.0 = full;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

/// Nenhum programa de emulador aparece: com a janela do jogo cobrindo a tela, as outras janelas "de programa" do
/// mesmo processo (a lista de jogos do PCSX2, por exemplo) vão para trás dela. Só muda a ordem: nada é fechado.
fn hide_behind_game(windows: &[HWND]) {
    let Some(&game) = windows.iter().find(|&&h| covers_monitor(h) && !is_program_window(h)) else {
        return;
    };
    for &h in windows {
        if h == game || !is_program_window(h) || !is_above(h, game) {
            continue;
        }
        unsafe {
            if GetForegroundWindow() == h {
                keybd_event(VK_MENU as u8, 0, 0, 0);
                keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                SetForegroundWindow(game);
            }
            SetWindowPos(
                h,
                game,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
        crate::paths::dbg("emulator window moved behind the game");
    }
}

/// Janela principal de um programa: sem dono, com barra de título e botão de maximizar. Diálogos ficam de fora.
fn is_program_window(h: HWND) -> bool {
    unsafe {
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        GetWindow(h, GW_OWNER).is_null() && style & WS_CAPTION == WS_CAPTION && style & WS_MAXIMIZEBOX != 0
    }
}

fn is_above(h: HWND, other: HWND) -> bool {
    let mut w = other;
    for _ in 0..500 {
        w = unsafe { GetWindow(w, GW_HWNDPREV) };
        if w.is_null() || w == h {
            break;
        }
    }
    w == h
}

fn exactly_monitor(h: HWND) -> bool {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(h, &mut r) == 0
            || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
        {
            return false;
        }
        let m = mi.rcMonitor;
        (r.left, r.top, r.right, r.bottom) == (m.left, m.top, m.right, m.bottom)
    }
}

/// Em tela cheia a janela fica 2 pontos mais alta que a tela. Uma janela OpenGL do tamanho exato da tela pode passar
/// para "tela cheia exclusiva" pela placa de vídeo, e em alguns notebooks isso pisca: aparece só o fundo e o resto some
/// e volta. É o que o Godot faz (`display_server_windows.cpp`, "prevent switching to exclusive_fs"). O excesso é
/// recortado para não aparecer num monitor de baixo. Chamar de tempos em tempos; devolve true quando precisou aplicar.
pub fn keep_fullscreen_composed(fullscreen: bool) -> bool {
    use std::sync::atomic::Ordering;
    unsafe {
        let h = hwnd();
        if h.is_null() {
            return false;
        }
        if !fullscreen {
            if CLIPPED.swap(false, Ordering::SeqCst) {
                SetWindowRgn(h, std::ptr::null_mut(), 1);
            }
            return false;
        }
        if !stretch_past_screen(h, 0) {
            return false;
        }
        CLIPPED.store(true, Ordering::SeqCst);
        true
    }
}

pub fn bring_to_front() {
    unsafe {
        let h = hwnd();
        if h.is_null() {
            return;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        // O toque em ALT libera o SetForegroundWindow para processos em segundo plano.
        keybd_event(VK_MENU as u8, 0, 0, 0);
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        SetForegroundWindow(h);
        BringWindowToTop(h);
    }
}

/// Traz o Aurora para a frente para o menu em jogo. Alguns emuladores em tela cheia (o bsnes, por exemplo) ficam
/// "sempre por cima": só ser a janela ativa não basta, o menu abriria escondido atrás do jogo.
pub fn show_over_everything() {
    bring_to_front();
    unsafe {
        let h = hwnd();
        if !h.is_null() {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
    }
    crate::paths::dbg(&format!("menu em jogo: janela por cima de tudo = {}", is_topmost()));
}

/// Mantém o Aurora acima das janelas "sempre por cima" que se reafirmam (o bsnes faz isso a cada poucos segundos).
/// Não rouba o foco. Chamar de tempos em tempos enquanto o menu em jogo está aberto.
pub fn keep_on_top() {
    unsafe {
        let h = hwnd();
        if !h.is_null() {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// O centro da janela do Aurora está de fato visível (nenhuma outra janela cobre esse ponto)?
pub fn menu_visible() -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT};
    unsafe {
        let h = hwnd();
        if h.is_null() {
            return false;
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        let p = POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        };
        let top = WindowFromPoint(p);
        !top.is_null() && GetAncestor(top, GA_ROOT) == h
    }
}

/// O Aurora volta a ser uma janela comum (depois de `bring_to_front`).
pub fn release_topmost() {
    unsafe {
        let h = hwnd();
        if !h.is_null() {
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    crate::paths::dbg(&format!("janela do Aurora por cima de tudo = {}", is_topmost()));
}

/// A janela do Aurora está acima de todas as outras (teste e diagnóstico).
pub fn is_topmost() -> bool {
    unsafe {
        let h = hwnd();
        !h.is_null() && (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST) != 0
    }
}

pub fn minimize() {
    unsafe {
        let h = hwnd();
        if !h.is_null() {
            ShowWindow(h, SW_MINIMIZE);
        }
    }
}

fn down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

/// Ctrl+Alt+Q (atalho global do menu em jogo).
pub fn menu_hotkey_down() -> bool {
    // Backspace + Enter = Select + Start, como no controle
    (down(0x08) && down(0x0D)) || (down(VK_CONTROL as i32) && down(VK_MENU as i32) && down(b'Q' as i32))
}

/// Fecha o processo e seus filhos: primeiro com educação (WM_CLOSE), e à força se não sair em 6 s.
pub fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    let run = move |force: bool| {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T"]);
        if force {
            c.arg("/F");
        }
        let _ = c.creation_flags(0x0800_0000).output();
    };
    // direto à força: fechar "com educação" faz emuladores abrirem diálogos de confirmação
    std::thread::spawn(move || run(true));
}

/// Há algum processo com este nome de executável (ex.: "rpcs3.exe") em execução?
pub fn process_running(exe_name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {exe_name}"), "/NH"])
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&exe_name.to_lowercase())
        })
        .unwrap_or(false)
}

/// Fecha todas as instâncias de um executável: primeiro com educação, depois à força.
pub fn close_by_name(name: &str) {
    use std::os::windows::process::CommandExt;
    let tk = |force: bool| {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/IM", name, "/T"]);
        if force {
            c.arg("/F");
        }
        let _ = c.creation_flags(0x0800_0000).output();
    };
    let wait = |secs: u32| {
        for _ in 0..secs * 4 {
            if !process_running(name) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        !process_running(name)
    };
    tk(true);
    wait(6);
}

/// Botões de todos os controles XInput (funciona mesmo com outra janela em primeiro plano).
/// Bits: START = 0x0010, BACK/SELECT = 0x0020, GUIDE = 0x0400 (só via API não documentada).
pub fn xinput_buttons() -> u16 {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    type GetStateEx = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
    // XInputGetStateEx (ordinal 100) expõe o botão Guide.
    static EX: OnceLock<Option<GetStateEx>> = OnceLock::new();
    let ex = *EX.get_or_init(|| unsafe {
        let lib = LoadLibraryA(b"xinput1_4.dll\0".as_ptr());
        if lib.is_null() {
            return None;
        }
        GetProcAddress(lib, 100usize as *const u8).map(|f| std::mem::transmute::<_, GetStateEx>(f))
    });
    let mut acc = 0u16;
    for i in 0..4u32 {
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        let r = unsafe {
            match ex {
                Some(f) => f(i, &mut st),
                None => XInputGetState(i, &mut st),
            }
        };
        if r == 0 {
            acc |= st.Gamepad.wButtons;
        }
    }
    acc
}

/// Estado do primeiro controle conectado: (botões OR de todos, analógico esquerdo X, Y).
pub fn xinput_state() -> (u16, i16, i16) {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    let (mut b, mut lx, mut ly, mut got) = (0u16, 0i16, 0i16, false);
    for i in 0..4u32 {
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        if unsafe { XInputGetState(i, &mut st) } == 0 {
            b |= st.Gamepad.wButtons;
            if !got {
                lx = st.Gamepad.sThumbLX;
                ly = st.Gamepad.sThumbLY;
                got = true;
            }
        }
    }
    (b, lx, ly)
}

/// Leitura barata para "acordar" a interface: só consulta slots já conectados (reprocura os outros só quando `rescan`).
/// Devolve uma máscara com botões, direções do analógico e gatilhos; qualquer mudança nela é uma ação do usuário.
pub fn xinput_poll(conn: &mut [bool; 4], rescan: bool) -> u32 {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    let mut m = 0u32;
    for i in 0..4usize {
        if !conn[i] && !rescan {
            continue;
        }
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        conn[i] = unsafe { XInputGetState(i as u32, &mut st) } == 0;
        if conn[i] {
            let g = st.Gamepad;
            m |= g.wButtons as u32;
            if g.sThumbLY > 18000 {
                m |= 0x10000;
            }
            if g.sThumbLY < -18000 {
                m |= 0x20000;
            }
            if g.sThumbLX < -18000 {
                m |= 0x40000;
            }
            if g.sThumbLX > 18000 {
                m |= 0x80000;
            }
            if g.bLeftTrigger > 100 {
                m |= 0x100000;
            }
            if g.bRightTrigger > 100 {
                m |= 0x200000;
            }
        }
    }
    m
}

/// Algum controle está sendo mexido agora (botão, gatilho ou qualquer analógico fora do centro)?
pub fn xinput_active(conn: &[bool; 4]) -> bool {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    (0..4u32).filter(|i| conn[*i as usize]).any(|i| {
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        if unsafe { XInputGetState(i, &mut st) } != 0 {
            return false;
        }
        let g = st.Gamepad;
        let out = |v: i16| v.unsigned_abs() > 9000;
        g.wButtons != 0
            || g.bLeftTrigger > 40
            || g.bRightTrigger > 40
            || out(g.sThumbLX)
            || out(g.sThumbLY)
            || out(g.sThumbRX)
            || out(g.sThumbRY)
    })
}

fn covers_monitor(h: HWND) -> bool {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(h, &mut r) == 0
            || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
        {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Com controle não há ponteiro, como num console: manda o mouse para o canto da tela.
/// Só quando a janela da frente está em tela cheia (em janela, o mouse continua com o usuário).
pub fn park_pointer() {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || !covers_monitor(h) {
            return;
        }
        SetCursorPos(GetSystemMetrics(SM_CXSCREEN) - 1, GetSystemMetrics(SM_CYSCREEN) - 1);
    }
}

/// O Xenia às vezes abre em janela mesmo pedindo tela cheia: confere depois de abrir e aperta F11 nele.
pub fn ensure_fullscreen(pid: u32) {
    std::thread::spawn(move || {
        for _ in 0..80 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if crate::xenia::window_of(pid).is_some() {
                std::thread::sleep(std::time::Duration::from_secs(3));
                if let Some(h) = crate::xenia::window_of(pid) {
                    if !covers_monitor(h) {
                        unsafe {
                            PostMessageW(h, WM_KEYDOWN, VK_F11 as usize, 1);
                            PostMessageW(h, WM_KEYUP, VK_F11 as usize, 0xC000_0001u32 as isize);
                        }
                    }
                }
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    /// Abre um emulador de verdade em tela cheia e mostra a janela antes e depois do ajuste
    /// (AURORA_REAL_EMU = "exe|argumento|argumento...").
    #[test]
    #[ignore]
    fn real_emulator_window() {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, SetProcessDPIAware};
        let line = std::env::var("AURORA_REAL_EMU").unwrap();
        let mut parts = line.split('|');
        let exe = std::path::PathBuf::from(parts.next().unwrap());
        unsafe { SetProcessDPIAware() };
        let mut c = std::process::Command::new(&exe)
            .current_dir(exe.parent().unwrap())
            .args(parts)
            .spawn()
            .unwrap();
        let show = |when: &str, pid: u32| {
            for h in visible_windows(pid) {
                let mut r: RECT = unsafe { std::mem::zeroed() };
                let mut class = [0u16; 64];
                let mut title = [0u16; 128];
                let t =
                    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(h, title.as_mut_ptr(), 128) }
                        as usize;
                println!("titulo: {}", String::from_utf16_lossy(&title[..t]));

                let n = unsafe {
                    GetWindowRect(h, &mut r);
                    GetClassNameW(h, class.as_mut_ptr(), 64)
                } as usize;
                println!(
                    "{when}: {} {},{} {}x{}",
                    String::from_utf16_lossy(&class[..n]),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top
                );
            }
        };
        std::thread::sleep(std::time::Duration::from_secs(14));
        show("antes", c.id());
        let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        watch_game_windows(c.id(), alive.clone());
        std::thread::sleep(std::time::Duration::from_secs(7));
        show("depois", c.id());
        alive.store(false, std::sync::atomic::Ordering::SeqCst);
        println!("vivo={}", c.try_wait().unwrap().is_none());
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &c.id().to_string(), "/T", "/F"])
            .output();
        let _ = c.wait();
    }

    /// Abre um Xenia em janela e confirma que vai para tela cheia (AURORA_XENIA_TEST = caminho do exe numa cópia).
    #[test]
    #[ignore]
    fn forces_fullscreen() {
        use super::*;
        let exe = std::env::var("AURORA_XENIA_TEST").unwrap();
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware() };
        let mut c = std::process::Command::new(&exe)
            .current_dir(std::path::Path::new(&exe).parent().unwrap())
            .arg("--fullscreen=false")
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let before = crate::xenia::window_of(c.id()).map(covers_monitor);
        ensure_fullscreen(c.id());
        std::thread::sleep(std::time::Duration::from_secs(6));
        let after = crate::xenia::window_of(c.id()).map(covers_monitor);
        let _ = c.kill();
        println!("tela cheia antes={before:?} depois={after:?}");
        assert_eq!((before, after), (Some(false), Some(true)));
    }

    #[test]
    fn xinput_reads() {
        let mut seen = 0u16;
        for _ in 0..20 {
            seen |= super::xinput_buttons();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        println!("xinput ok, botões vistos: {seen:#06x}");
    }
}

#[cfg(test)]
mod xinput_cost {
    /// Medição: custo de consultar os 4 slots do XInput (a tela de configuração fazia isso a cada quadro).
    #[test]
    #[ignore]
    fn probe_rescan_cost() {
        let t = std::time::Instant::now();
        for _ in 0..50 {
            super::xinput_poll(&mut [true; 4], true);
        }
        println!("xinput_poll com rescan: {:?} por chamada", t.elapsed() / 50);
        let mut known = [true, false, false, false];
        let t = std::time::Instant::now();
        for _ in 0..50 {
            super::xinput_poll(&mut known, false);
        }
        println!("xinput_poll sem rescan: {:?} por chamada", t.elapsed() / 50);
    }
}

/// PID do processo dono da janela em primeiro plano (0 se não houver).
pub fn foreground_pid() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() {
            return 0;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        pid
    }
}

/// Aperta (`down`) ou solta uma tecla do teclado, como se fosse digitada.
pub fn send_key(vk: u16, down: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, KEYEVENTF_EXTENDEDKEY};
    let scan = unsafe { MapVirtualKeyW(vk as u32, 0) } as u8;
    // setas são teclas "estendidas"
    let ext = if (0x25..=0x28).contains(&vk) {
        KEYEVENTF_EXTENDEDKEY
    } else {
        0
    };
    let flags = ext | if down { 0 } else { KEYEVENTF_KEYUP };
    unsafe { keybd_event(vk as u8, scan, flags, 0) };
}

/// Modo ultra: o Windows atende o emulador antes dos programas que ficam em segundo plano.
pub fn raise_priority(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::{SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS};
    // SAFETY: o identificador é do processo que acabamos de criar e continua aberto enquanto `child` existir
    unsafe { SetPriorityClass(child.as_raw_handle() as _, ABOVE_NORMAL_PRIORITY_CLASS) };
}
