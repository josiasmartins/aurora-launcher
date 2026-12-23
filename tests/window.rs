//! A janela em tela cheia continua composta pelo Windows (borda de 1 ponto): sem isso a tela pisca em alguns notebooks.
mod common;
use common::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// A janela principal ("Aurora") do processo `pid`.
fn window_of(pid: u32) -> Option<HWND> {
    struct Find(u32, HWND);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
        let f = &mut *(l as *mut Find);
        let (mut pid, mut title) = (0u32, [0u16; 16]);
        GetWindowThreadProcessId(h, &mut pid);
        let n = GetWindowTextW(h, title.as_mut_ptr(), 16) as usize;
        if pid == f.0 && IsWindowVisible(h) != 0 && String::from_utf16_lossy(&title[..n]) == "Aurora" {
            f.1 = h;
            return 0;
        }
        1
    }
    let mut f = Find(pid, std::ptr::null_mut());
    unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
    (!f.1.is_null()).then_some(f.1)
}

/// (tem borda, cobre o monitor inteiro)
fn border_and_cover(h: HWND) -> (bool, bool) {
    unsafe {
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let mut r: RECT = std::mem::zeroed();
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetWindowRect(h, &mut r);
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcMonitor;
        (
            style & WS_BORDER != 0,
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom,
        )
    }
}

fn run(name: &str, fullscreen: bool) -> (Run, HWND) {
    let script = vec!["wait"; 60].join(",");
    let mut r = start_with(name, &script, |data, _| {
        std::fs::write(
            data.join("config.toml"),
            format!("first_run_done = true\naccount_asked = true\nwindow_fullscreen = {fullscreen}\n"),
        )
        .unwrap();
    });
    let pid = r.child.id();
    let mut found = None;
    wait_until(30, "a janela do Aurora", || {
        found = window_of(pid);
        found.is_some()
    });
    assert!(alive_for(&mut r, 3));
    (r, found.unwrap())
}

#[test]
fn e2e_window_in_fullscreen_keeps_a_one_point_border_and_still_covers_the_screen() {
    if skip() {
        return;
    }
    // sem roteiro com botões, a tela é desenhada só de vez em quando: o roteiro de esperas faz os quadros andarem
    std::env::set_var("AURORA_SCRIPT_NOWAIT", "1");
    let (mut r, h) = run("win-full", true);
    wait_until(20, "a borda de 1 ponto", || border_and_cover(h).0);
    assert!(alive_for(&mut r, 2));
    let (border, cover) = border_and_cover(h);
    assert!(border, "o winit tirou a borda");
    assert!(cover, "continua em tela cheia");
}
