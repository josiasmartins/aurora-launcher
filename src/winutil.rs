//! Utilidades Win32: trazer o Aurora à frente, minimizar, teclas globais, encerrar jogo.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, keybd_event, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
};

fn hwnd() -> windows_sys::Win32::Foundation::HWND {
    let title: Vec<u16> = "Aurora\0".encode_utf16().collect();
    unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) }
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
    down(VK_CONTROL as i32) && down(VK_MENU as i32) && down(b'Q' as i32)
}

/// Encerra o processo e seus filhos.
pub fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(0x0800_0000)
        .spawn();
}
