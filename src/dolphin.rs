//! Dolphin: os avisos são respondidos pela linha de comando (ver emulators.rs); aqui, só o controle.
use std::path::{Path, PathBuf};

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

/// (botão do GameCube, nome no controle XInput, tecla no teclado)
const BUTTONS: [(&str, &str, &str); 22] = [
    ("Buttons/A", "Button A", "K"),
    ("Buttons/B", "Button B", "L"),
    ("Buttons/X", "Button X", "J"),
    ("Buttons/Y", "Button Y", "I"),
    ("Buttons/Z", "Shoulder R", "E"),
    ("Buttons/Start", "Start", "RETURN"),
    ("Main Stick/Up", "Left Y+", "UP"),
    ("Main Stick/Down", "Left Y-", "DOWN"),
    ("Main Stick/Left", "Left X-", "LEFT"),
    ("Main Stick/Right", "Left X+", "RIGHT"),
    ("C-Stick/Up", "Right Y+", "T"),
    ("C-Stick/Down", "Right Y-", "G"),
    ("C-Stick/Left", "Right X-", "F"),
    ("C-Stick/Right", "Right X+", "H"),
    ("Triggers/L", "Trigger L", "1"),
    ("Triggers/R", "Trigger R", "3"),
    ("Triggers/L-Analog", "Trigger L", "1"),
    ("Triggers/R-Analog", "Trigger R", "3"),
    ("D-Pad/Up", "Pad N", "W"),
    ("D-Pad/Down", "Pad S", "S"),
    ("D-Pad/Left", "Pad W", "A"),
    ("D-Pad/Right", "Pad E", "D"),
];

const KEYBOARD: &str = "DInput/0/Keyboard Mouse";

/// O `[GCPad1]` do Aurora: no controle `slot` com o teclado junto, ou só no teclado.
fn section_for(slot: Option<u32>) -> String {
    let device = slot.map_or(KEYBOARD.to_string(), |n| format!("XInput/{n}/Gamepad"));
    let mut s = format!("[GCPad1]\nDevice = {device}\n");
    for (key, pad, k) in BUTTONS {
        match slot {
            Some(_) => s += &format!("{key} = `{pad}` | `{KEYBOARD}:{k}`\n"),
            None => s += &format!("{key} = `{k}`\n"),
        }
    }
    if slot.is_some() {
        s += "Rumble/Motor = `Motor L`|`Motor R`\n";
    }
    s
}

/// Troca o `[GCPad1]` de teclado (o padrão) pelo do Aurora; um mapeamento de controle feito pelo usuário fica.
fn map_pad(ini: &str, slot: Option<u32>) -> Option<String> {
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
    // o que o próprio Aurora escreveu (agora, ou antes de ter o teclado junto) pode ser trocado
    let ours = section.iter().all(|l| {
        let Some((k, v)) = l.split_once(" = ") else { return true };
        k == "Device"
            || k == "Rumble/Motor"
            || BUTTONS.iter().any(|(key, pad, kb)| {
                *key == k
                    && (v == format!("`{pad}`")
                        || v == format!("`{kb}`")
                        || v == format!("`{pad}` | `{KEYBOARD}:{kb}`"))
            })
    });
    if device.is_some_and(|d| !d.contains("Keyboard") && !ours) {
        return None;
    }
    let join = |v: &[&str]| v.iter().map(|l| format!("{l}\n")).collect::<String>();
    let new = join(&before) + &section_for(slot) + &join(&after);
    (new != join(&ini.lines().collect::<Vec<_>>())).then_some(new)
}

pub fn prepare(exe: &Path, any_pad: bool) {
    #[cfg(windows)]
    let connected = (0..4u32).find(|&i| {
        use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        unsafe { XInputGetState(i, &mut st) == 0 }
    });
    #[cfg(not(windows))]
    let connected = crate::winutil::first_pad();
    // controle que não é XInput: o Dolphin fica como está
    let slot = match connected {
        Some(n) => Some(n),
        None if !any_pad => None,
        None => return,
    };
    let Some(dir) = user_dir(exe) else { return };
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
        let factory = "[GCPad1]\nDevice = DInput/0/Keyboard Mouse\nButtons/A = `X`\n[GCPad2]\nDevice = x\n";
        let new = map_pad(factory, Some(0)).unwrap();
        assert!(new.contains("Device = XInput/0/Gamepad") && new.contains("[GCPad2]") && !new.contains("`X`\n["));
        assert!(
            new.contains("Buttons/A = `Button A` | `DInput/0/Keyboard Mouse:K`"),
            "o teclado continua: {new}"
        );
        assert!(map_pad(&new, Some(0)).is_none());
        let user = "[GCPad1]\nDevice = SDL/0/x\nButtons/A = `Button 3`\n";
        assert!(map_pad(user, Some(0)).is_none() && map_pad(user, None).is_none());
    }

    #[test]
    fn without_a_pad_the_keyboard_is_mapped_even_after_the_old_pad_only_file() {
        let old = "[GCPad1]\nDevice = XInput/0/Gamepad\nButtons/A = `Button A`\nStart = `x`\n";
        let old = old.replace("Start = `x`\n", "Buttons/Start = `Start`\n");
        for start in ["", old.as_str()] {
            let new = map_pad(start, None).unwrap();
            assert!(new.contains("Device = DInput/0/Keyboard Mouse"), "{new}");
            assert!(
                new.contains("Buttons/A = `K`") && new.contains("Buttons/Start = `RETURN`"),
                "{new}"
            );
            assert!(map_pad(&new, None).is_none());
        }
    }
}
