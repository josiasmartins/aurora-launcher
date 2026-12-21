//! Dolphin: os avisos são respondidos pela linha de comando (ver emulators.rs); aqui, só o controle.
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

pub(crate) fn user_dir(exe: &Path) -> Option<PathBuf> {
    let beside = exe.parent()?;
    if beside.join("portable.txt").is_file() {
        return Some(beside.join("User"));
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    let old = home.join("Documents").join("Dolphin Emulator");
    if old.is_dir() {
        return Some(old);
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Dolphin Emulator"))
}

/// Troca o `[GCPad1]` de teclado (o padrão) por controle; um mapeamento que o usuário fez fica como está.
fn map_pad(ini: &str, slot: u32) -> Option<String> {
    let mut before = vec![];
    let mut section = vec![];
    let mut after = vec![];
    let mut state = 0;
    for l in ini.lines() {
        if l.trim().eq_ignore_ascii_case("[GCPad1]") {
            state = 1;
            continue;
        }
        if state == 1 && l.starts_with('[') {
            state = 2;
        }
        match state {
            0 => before.push(l),
            1 => section.push(l),
            _ => after.push(l),
        }
    }
    let device = section.iter().find_map(|l| l.strip_prefix("Device = "));
    if device.is_some_and(|d| !d.contains("Keyboard")) {
        return None;
    }
    let mut pad = format!("[GCPad1]\nDevice = XInput/{slot}/Gamepad\n");
    for (key, value) in [
        ("Buttons/A", "Button A"),
        ("Buttons/B", "Button B"),
        ("Buttons/X", "Button X"),
        ("Buttons/Y", "Button Y"),
        ("Buttons/Z", "Shoulder R"),
        ("Buttons/Start", "Start"),
        ("Main Stick/Up", "Left Y+"),
        ("Main Stick/Down", "Left Y-"),
        ("Main Stick/Left", "Left X-"),
        ("Main Stick/Right", "Left X+"),
        ("C-Stick/Up", "Right Y+"),
        ("C-Stick/Down", "Right Y-"),
        ("C-Stick/Left", "Right X-"),
        ("C-Stick/Right", "Right X+"),
        ("Triggers/L", "Trigger L"),
        ("Triggers/R", "Trigger R"),
        ("Triggers/L-Analog", "Trigger L"),
        ("Triggers/R-Analog", "Trigger R"),
        ("D-Pad/Up", "Pad N"),
        ("D-Pad/Down", "Pad S"),
        ("D-Pad/Left", "Pad W"),
        ("D-Pad/Right", "Pad E"),
        ("Rumble/Motor", "Motor L|Motor R"),
    ] {
        let value = if key == "Rumble/Motor" {
            "`Motor L`|`Motor R`".to_string()
        } else {
            format!("`{value}`")
        };
        pad.push_str(&format!("{key} = {value}\n"));
    }
    let join = |v: &[&str]| v.iter().map(|l| format!("{l}\n")).collect::<String>();
    Some(join(&before) + &pad + &join(&after))
}

pub fn prepare(exe: &Path) {
    let connected = (0..4u32).find(|&i| {
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        unsafe { XInputGetState(i, &mut st) == 0 }
    });
    let (Some(slot), Some(dir)) = (connected, user_dir(exe)) else {
        return;
    };
    let file = dir.join("Config").join("GCPadNew.ini");
    if let Some(new) = map_pad(&std::fs::read_to_string(&file).unwrap_or_default(), slot) {
        let _ = std::fs::create_dir_all(dir.join("Config")).and_then(|_| std::fs::write(&file, new));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_becomes_pad_and_user_mapping_stays() {
        let new = map_pad(
            "[GCPad1]\nDevice = DInput/0/Keyboard Mouse\nButtons/A = `X`\n[GCPad2]\nDevice = x\n",
            0,
        )
        .unwrap();
        assert!(new.contains("Device = XInput/0/Gamepad") && new.contains("[GCPad2]") && !new.contains("`X`\n["));
        assert!(map_pad(&new, 0).is_none());
    }
}
