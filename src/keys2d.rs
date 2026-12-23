//! Teclado dos emuladores de PSP, PS Vita, Game Boy, NES, Super Nintendo, Mega Drive, DS, Dreamcast e PS4, no desenho único do Aurora:
//! cada tecla faz o papel de um botão do controle (setas = direcional, K L J I = A B X Y, Q/E = LB/RB, 1/3 =
//! LT/RT, Enter = Start, Backspace = Select), e o emulador trata como trata o controle. Só troca o que está de
//! fábrica; o que o usuário mudou fica.
use std::path::{Path, PathBuf};

/// mGBA, `[gba.input.QT_K]`: (botão, tecla Qt nova). O controle A vira o A do Game Boy, como no controle.
const MGBA: [(&str, u32); 10] = [
    ("keyA", 75),
    ("keyB", 76),
    ("keyL", 81),
    ("keyR", 69),
    ("keyStart", 16777220),
    ("keySelect", 16777219),
    ("keyUp", 16777235),
    ("keyDown", 16777237),
    ("keyLeft", 16777234),
    ("keyRight", 16777236),
];

pub fn mgba_text(ini: &str) -> Option<String> {
    const SECTION: &str = "[gba.input.QT_K]";
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let start = match lines.iter().position(|l| l.trim() == SECTION) {
        Some(i) => i + 1,
        None => {
            lines.push(SECTION.into());
            lines.len()
        }
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.starts_with('['))
        .map_or(lines.len(), |n| start + n);
    let value = |k: &str| {
        lines[start..end]
            .iter()
            .filter_map(|l| l.split_once('='))
            .find(|(n, _)| n.trim() == k)
            .map(|(_, v)| v.trim().to_string())
    };
    // de fábrica o A é a tecla X (88); qualquer outra coisa é escolha de alguém
    if value("keyA").is_some_and(|v| v != "88") {
        return None;
    }
    let rest: Vec<String> = lines[start..end]
        .iter()
        .filter(|l| !MGBA.iter().any(|(k, _)| l.split('=').next().map(str::trim) == Some(k)))
        .cloned()
        .collect();
    let new: Vec<String> = MGBA.iter().map(|(k, v)| format!("{k}={v}")).chain(rest).collect();
    lines.splice(start..end, new);
    Some(lines.join("\n") + "\n")
}

/// PPSSPP, `controls.ini`: (nome, teclado, XInput, controle DirectInput). Uma linha ausente apaga o mapeamento de
/// fábrica daquele botão, por isso o controle vai junto.
const PPSSPP: [(&str, &str, &str, &str); 22] = [
    ("Up", "1-19", "20-19", "10-19"),
    ("Down", "1-20", "20-20", "10-20"),
    ("Left", "1-21", "20-21", "10-21"),
    ("Right", "1-22", "20-22", "10-22"),
    ("Circle", "1-40", "20-97", "10-190"),
    ("Cross", "1-39", "20-96", "10-189"),
    ("Square", "1-38", "20-99", "10-191"),
    ("Triangle", "1-37", "20-100", "10-188"),
    ("Start", "1-66", "20-108", "10-197"),
    ("Select", "1-67", "20-109", "10-196"),
    ("L", "1-45", "20-102", "10-194"),
    ("R", "1-33", "20-103", "10-195"),
    ("An.Up", "1-51", "20-4002", "10-4003"),
    ("An.Down", "1-47", "20-4003", "10-4002"),
    ("An.Left", "1-29", "20-4001", "10-4001"),
    ("An.Right", "1-32", "20-4000", "10-4000"),
    ("RightAn.Up", "1-48", "20-4028", "10-4029"),
    ("RightAn.Down", "1-35", "20-4029", "10-4028"),
    ("RightAn.Left", "1-34", "20-4023", "10-4023"),
    ("RightAn.Right", "1-36", "20-4022", "10-4022"),
    ("Fast-forward", "1-61", "20-4036", ""),
    ("Pause", "1-111", "20-4034,20-3", "10-4034"),
];

/// None = o teclado do PPSSPP não está de fábrica (nada a fazer).
pub fn ppsspp_text(ini: &str) -> Option<String> {
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let start = match lines
        .iter()
        .position(|l| l.trim_start_matches('\u{feff}').trim() == "[ControlMapping]")
    {
        Some(i) => i + 1,
        None => {
            lines.push("[ControlMapping]".into());
            lines.len()
        }
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.starts_with('['))
        .map_or(lines.len(), |n| start + n);
    let find = |lines: &[String], k: &str| {
        lines
            .iter()
            .position(|l| l.split_once('=').is_some_and(|(n, _)| n.trim() == k))
    };
    let fresh = find(&lines[start..end], "Cross").is_none();
    if !fresh {
        // de fábrica: Cross = Z (1-54) e Circle = X (1-52)
        let has = |k: &str, v: &str| {
            find(&lines[start..end], k).is_some_and(|i| {
                lines[start + i]
                    .split_once('=')
                    .is_some_and(|(_, x)| x.split(',').any(|m| m.trim() == v))
            })
        };
        if !has("Cross", "1-54") || !has("Circle", "1-52") {
            return None;
        }
    }
    let mut section: Vec<String> = lines[start..end].to_vec();
    for (name, key, xinput, pad) in PPSSPP {
        let at = find(&section, name);
        // o que não é teclado continua como está
        let others: Vec<String> = match at {
            Some(i) => section[i]
                .split_once('=')
                .map(|(_, v)| v)
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|m| !m.is_empty() && !m.starts_with("1-"))
                .map(str::to_string)
                .collect(),
            None => [xinput, pad]
                .into_iter()
                .filter(|m| !m.is_empty())
                .map(str::to_string)
                .collect(),
        };
        let line = format!(
            "{name} = {}",
            std::iter::once(key.to_string())
                .chain(others)
                .collect::<Vec<_>>()
                .join(",")
        );
        match at {
            Some(i) => section[i] = line,
            None => section.push(line),
        }
    }
    lines.splice(start..end, section);
    Some(lines.join("\n") + "\n")
}

/// Vita3K, `config.yml`: (opção, tecla de fábrica, tecla do Aurora).
const VITA: [(&str, &str, &str); 16] = [
    ("keyboard-button-cross", "KeyX", "KeyK"),
    ("keyboard-button-circle", "KeyC", "KeyL"),
    ("keyboard-button-square", "KeyZ", "KeyJ"),
    ("keyboard-button-triangle", "KeyV", "KeyI"),
    ("keyboard-button-select", "ShiftRight", "Backspace"),
    ("keyboard-button-l2", "KeyU", "Digit1"),
    ("keyboard-button-r2", "KeyO", "Digit3"),
    ("keyboard-button-l3", "KeyF", "Digit2"),
    ("keyboard-button-r3", "KeyH", "Digit4"),
    ("keyboard-rightstick-left", "KeyJ", "KeyF"),
    ("keyboard-rightstick-right", "KeyL", "KeyH"),
    ("keyboard-rightstick-up", "KeyI", "KeyT"),
    ("keyboard-rightstick-down", "KeyK", "KeyG"),
    ("keyboard-gui-toggle-touch", "KeyT", "KeyY"),
    ("keyboard-button-start", "Return", "Enter"),
    ("keyboard-button-psbutton", "KeyP", "KeyP"),
];

pub fn vita_text(yml: &str) -> Option<String> {
    let mut changed = false;
    let out: Vec<String> = yml
        .lines()
        .map(|l| {
            if let Some((k, v)) = l.split_once(':') {
                if let Some((_, _, new)) = VITA
                    .iter()
                    .find(|(n, old, new)| *n == k && v.trim() == *old && old != new)
                {
                    changed = true;
                    return format!("{k}: {new}");
                }
            }
            l.to_string()
        })
        .collect();
    changed.then(|| out.join("\n") + "\n")
}

/// Mesen: o quarto conjunto de teclas do controle 1 do NES (códigos de tecla do Avalonia). O de fábrica continua,
/// porque a ponte do controle aperta aquelas teclas. Controle A = B do NES, controle B = A do NES.
pub fn mesen_text(json: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let port = v
        .as_object_mut()?
        .get_mut("Nes")?
        .as_object_mut()?
        .get_mut("Port1")?
        .as_object_mut()?;
    let map = port
        .entry("Mapping4")
        .or_insert_with(|| serde_json::Value::Object(Default::default()))
        .as_object_mut()?;
    if map.values().any(|x| x.as_i64().is_some_and(|n| n != 0)) {
        return None;
    }
    for (k, code) in [
        ("A", 55),
        ("B", 54),
        ("Up", 24),
        ("Down", 26),
        ("Left", 23),
        ("Right", 25),
        ("Start", 6),
        ("Select", 2),
    ] {
        map.insert(k.into(), serde_json::Value::from(code));
    }
    serde_json::to_string_pretty(&v).ok()
}

/// bsnes, `settings.bml`: (botão, índice de fábrica, índice novo) na lista de teclas do bsnes.
const BSNES: [(&str, u32, u32); 7] = [
    ("B", 60, 45),
    ("A", 58, 46),
    ("Y", 35, 44),
    ("X", 53, 43),
    ("L", 38, 51),
    ("R", 37, 39),
    ("Select", 65, 28),
];

pub fn bsnes_text(bml: &str) -> Option<String> {
    let (mut port1, mut gamepad, mut changed) = (false, false, false);
    let mut out = vec![];
    for line in bml.lines() {
        let indent = line.len() - line.trim_start().len();
        let t = line.trim();
        match indent {
            2 => (port1, gamepad) = (t.starts_with("ControllerPort1"), false),
            4 => gamepad = port1 && t == "Gamepad",
            _ => {}
        }
        let mut new = line.to_string();
        if indent == 6 && gamepad {
            if let Some((k, v)) = t.split_once(':') {
                if let Some((_, old, key)) = BSNES.iter().find(|(n, _, _)| *n == k) {
                    let from = format!("0x1/0/{old}");
                    let v = v.trim();
                    if v == from || v.starts_with(&format!("{from};")) {
                        new = format!("      {k}: 0x1/0/{key}{}", &v[from.len()..]);
                        changed = true;
                    }
                }
            }
        }
        out.push(new);
    }
    changed.then(|| out.join("\n") + "\n")
}

/// BlastEm: as teclas do jogo, pelo nome do botão do controle que cada uma substitui.
const BLASTEM: [(&str, &str); 12] = [
    ("up", "up"),
    ("down", "down"),
    ("left", "left"),
    ("right", "right"),
    ("k", "a"),
    ("l", "b"),
    ("e", "c"),
    ("j", "x"),
    ("i", "y"),
    ("q", "z"),
    ("backspace", "mode"),
    ("enter", "start"),
];

/// Troca o bloco `keys` do arquivo do BlastEm: sai o controle 1 de fábrica e os atalhos nas teclas que passam a jogar.
pub fn blastem_text(cfg: &str) -> String {
    let mut out = String::new();
    let mut in_keys = false;
    for line in cfg.lines() {
        let t = line.trim();
        if in_keys {
            let mut words = t.split_whitespace();
            let (key, action) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
            if action.starts_with("gamepads.1.") || BLASTEM.iter().any(|(k, _)| *k == key) {
                continue;
            }
            in_keys = t != "}";
        }
        out.push_str(line);
        out.push('\n');
        if t == "keys {" {
            in_keys = true;
            for (key, button) in BLASTEM {
                out.push_str(&format!("\t\t{key} gamepads.1.{button}\n"));
            }
        }
    }
    out
}

/// melonDS, `melonDS.toml`, `[Instance0.Keyboard]`: de fábrica o DS não tem tecla nenhuma (-1). Códigos do Qt. Os
/// botões do DS seguem a posição: o A fica à direita (L) e o B embaixo (K).
const MELONDS: [(&str, i64); 12] = [
    ("A", 76),
    ("B", 75),
    ("X", 73),
    ("Y", 74),
    ("L", 81),
    ("R", 69),
    ("Start", 16777220),
    ("Select", 16777219),
    ("Up", 16777235),
    ("Down", 16777237),
    ("Left", 16777234),
    ("Right", 16777236),
];

pub fn melonds_text(toml: &str) -> Option<String> {
    const SECTION: &str = "[Instance0.Keyboard]";
    let mut lines: Vec<String> = toml.lines().map(str::to_string).collect();
    let start = match lines.iter().position(|l| l.trim() == SECTION) {
        Some(i) => i + 1,
        None => {
            lines.push(SECTION.into());
            lines.len()
        }
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.starts_with('['))
        .map_or(lines.len(), |n| start + n);
    let taken = lines[start..end].iter().any(|l| {
        l.split_once('=')
            .is_some_and(|(k, v)| MELONDS.iter().any(|(n, _)| *n == k.trim()) && v.trim() != "-1")
    });
    if taken {
        return None;
    }
    let rest: Vec<String> = lines[start..end]
        .iter()
        .filter(|l| {
            !MELONDS
                .iter()
                .any(|(k, _)| l.split('=').next().map(str::trim) == Some(k))
        })
        .cloned()
        .collect();
    let new: Vec<String> = MELONDS.iter().map(|(k, v)| format!("{k} = {v}")).chain(rest).collect();
    lines.splice(start..end, new);
    Some(lines.join("\n") + "\n")
}

/// Flycast, `mappings/SDL_Keyboard.cfg` (scancodes do SDL): o mapa de fábrica trocado pelo do Aurora. O controle
/// principal do Dreamcast é o analógico: setas; o direcional fica no WASD.
pub const FLYCAST: &str = "[digital]
bind0 = 14:btn_a
bind1 = 15:btn_b
bind2 = 13:btn_x
bind3 = 12:btn_y
bind4 = 40:btn_start
bind5 = 26:btn_dpad1_up
bind6 = 22:btn_dpad1_down
bind7 = 4:btn_dpad1_left
bind8 = 7:btn_dpad1_right
bind9 = 82:btn_analog_up
bind10 = 81:btn_analog_down
bind11 = 80:btn_analog_left
bind12 = 79:btn_analog_right
bind13 = 20:btn_trigger_left
bind14 = 8:btn_trigger_right
bind15 = 43:btn_menu

[emulator]
dead_zone = 10
mapping_name = Keyboard
rumble_power = 100
saturation = 100
version = 4
";

/// shadPS4, `input_config/default.ini`: (linha de fábrica, linha do Aurora).
const SHADPS4: [(&str, &str); 8] = [
    ("triangle = c", "triangle = i"),
    ("circle = b", "circle = l"),
    ("cross = n", "cross = k"),
    ("square = v", "square = j"),
    ("r1 = u", "r1 = e"),
    ("l2 = e", "l2 = 1"),
    ("r2 = o", "r2 = 3"),
    ("options = enter", "options = enter"),
];

/// Os analógicos de fábrica usam J/L/I/K no direito, que agora são botões: vão para F H T G.
const SHADPS4_STICK: [(&str, &str); 6] = [
    ("axis_right_x_minus = j", "axis_right_x_minus = f"),
    ("axis_right_x_plus = l", "axis_right_x_plus = h"),
    ("axis_right_y_minus = i", "axis_right_y_minus = t"),
    ("axis_right_y_plus = k", "axis_right_y_plus = g"),
    ("l3 = x", "l3 = 2"),
    ("r3 = m", "r3 = 4"),
];

pub fn shadps4_text(ini: &str) -> Option<String> {
    // só o arquivo de fábrica: se o usuário mudou um botão da frente, fica como está
    if !ini.lines().any(|l| l.trim() == "cross = n") {
        return None;
    }
    let out: Vec<&str> = ini
        .lines()
        .map(|l| {
            SHADPS4
                .iter()
                .chain(&SHADPS4_STICK)
                .find(|(old, _)| l.trim() == *old)
                .map_or(l, |(_, new)| *new)
        })
        .collect();
    Some(out.join("\n") + "\n")
}

/// Onde o melonDS guarda a configuração: pasta `portable`, a do usuário (se já existe lá) ou ao lado do programa.
fn melonds_config(dir: &Path) -> PathBuf {
    if dir.join("portable").is_dir() {
        return dir.join("portable").join("melonDS.toml");
    }
    let user = std::env::var_os("AURORA_DATA")
        .is_none()
        .then(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .flatten()
        .map(|d| d.join("melonDS").join("melonDS.toml"));
    user.filter(|f| f.is_file()).unwrap_or_else(|| dir.join("melonDS.toml"))
}

fn rewrite(file: &Path, f: impl Fn(&str) -> Option<String>, create: bool) {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(_) if create => String::new(),
        Err(_) => return,
    };
    if let Some(new) = f(&text) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, new);
    }
}

fn mgba_config(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if dir.join("portable.ini").is_file() {
        return Some(dir.join("config.ini"));
    }
    let base = std::env::var_os("AURORA_DATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))?;
    Some(base.join("mGBA").join("config.ini"))
}

/// Antes de abrir o jogo (depois dos outros ajustes de cada emulador).
pub fn prepare(emu: &str, exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    match emu {
        "mgba" => {
            if let Some(f) = mgba_config(exe) {
                rewrite(&f, mgba_text, true);
            }
        }
        "ppsspp" => {
            let system = dir.join("memstick").join("PSP").join("SYSTEM");
            if dir.join("memstick").is_dir() {
                rewrite(&system.join("controls.ini"), ppsspp_text, true);
            }
        }
        "vita3k" => rewrite(&dir.join("config.yml"), vita_text, false),
        "mesen" if crate::store::is_managed(exe) => rewrite(&dir.join("settings.json"), mesen_text, false),
        "bsnes" => rewrite(&dir.join("settings.bml"), bsnes_text, false),
        "melonds" => rewrite(&melonds_config(dir), melonds_text, true),
        "flycast" => {
            let file = dir.join("mappings").join("SDL_Keyboard.cfg");
            rewrite(&file, |t| t.is_empty().then(|| FLYCAST.to_string()), true);
        }
        "shadps4" => {
            // o arquivo nasce na primeira abertura do shadPS4; vale a partir da segunda
            rewrite(
                &dir.join("user").join("input_config").join("default.ini"),
                shadps4_text,
                false,
            );
            if std::env::var_os("AURORA_DATA").is_none() {
                if let Some(a) = std::env::var_os("APPDATA") {
                    let file = PathBuf::from(a)
                        .join("shadPS4")
                        .join("input_config")
                        .join("default.ini");
                    rewrite(&file, shadps4_text, false);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gba_gets_the_keys_once_and_keeps_a_users_choice() {
        let new = mgba_text("[gba.input.QT_K]\nkeyA=88\nkeyB=90\ntiltAxisX=1\n").unwrap();
        assert!(new.contains("keyA=75") && new.contains("keySelect=16777219") && new.contains("tiltAxisX=1"));
        assert!(!new.contains("keyA=88"));
        assert!(mgba_text(&new).is_none());
        assert!(mgba_text("[gba.input.QT_K]\nkeyA=32\n").is_none());
        assert!(mgba_text("").unwrap().contains("[gba.input.QT_K]\nkeyA=75"));
    }

    #[test]
    fn psp_keys_change_only_from_the_factory_and_the_pads_stay() {
        let fresh = ppsspp_text("").unwrap();
        assert!(fresh.contains("Cross = 1-39,20-96,10-189"), "{fresh}");
        assert!(ppsspp_text(&fresh).is_none());
        let factory = "[ControlMapping]\nCross = 1-54,20-96\nCircle = 1-52,20-97\n";
        let new = ppsspp_text(factory).unwrap();
        assert!(
            new.contains("Cross = 1-39,20-96\n") && new.contains("Circle = 1-40,20-97\n"),
            "{new}"
        );
        assert!(ppsspp_text("[ControlMapping]\nCross = 1-62\nCircle = 1-52\n").is_none());
    }

    #[test]
    fn vita_keys_move_to_the_layout_without_clashes() {
        let factory = "keyboard-button-cross: KeyX\nkeyboard-rightstick-left: KeyJ\nkeyboard-button-square: KeyZ\n";
        let new = vita_text(factory).unwrap();
        assert!(new.contains("cross: KeyK") && new.contains("rightstick-left: KeyF") && new.contains("square: KeyJ"));
        assert!(vita_text(&new).is_none(), "rodar de novo não pode desfazer: {new}");
        assert!(vita_text("keyboard-button-cross: KeyB\n").is_none());
    }

    #[test]
    fn nes_gets_an_extra_set_of_keys_and_keeps_the_factory_one() {
        let new = mesen_text("{\"Nes\":{\"Port1\":{\"Mapping2\":{\"A\":44},\"Mapping4\":{}}}}").unwrap();
        let v: serde_json::Value = serde_json::from_str(&new).unwrap();
        assert_eq!(v["Nes"]["Port1"]["Mapping4"]["A"], 55);
        assert_eq!(v["Nes"]["Port1"]["Mapping2"]["A"], 44);
        assert!(mesen_text(&new).is_none());
    }

    #[test]
    fn snes_keys_change_and_the_pad_stays() {
        let bml = "Input\n  ControllerPort1: Gamepad\n    Gamepad\n      B: 0x1/0/60;0x45e028e/3/0\n      A: 0x1/0/12\n      Select: 0x1/0/65\n  ControllerPort2\n    Gamepad\n      B: 0x1/0/60\n";
        let new = bsnes_text(bml).unwrap();
        assert!(new.contains("B: 0x1/0/45;0x45e028e/3/0") && new.contains("Select: 0x1/0/28"));
        assert!(new.contains("A: 0x1/0/12"), "escolha do usuário");
        assert_eq!(new.matches("0x1/0/60").count(), 1, "a porta 2 fica como está");
        assert!(bsnes_text(&new).is_none());
    }

    #[test]
    fn ds_gets_keys_only_when_it_has_none() {
        let new = melonds_text("[Instance0.Keyboard]\nA = -1\nHK_Pause = -1\n").unwrap();
        assert!(new.contains("A = 76") && new.contains("HK_Pause = -1") && !new.contains("A = -1"));
        assert!(melonds_text(&new).is_none());
        assert!(melonds_text("[Instance0.Keyboard]\nA = 65\n").is_none());
    }

    #[test]
    fn ps4_factory_keys_move_to_the_layout_without_clashes() {
        let factory = "cross = kp2\ncross = n\nl2 = e\nr1 = u\naxis_right_x_plus = l\n";
        let new = shadps4_text(factory).unwrap();
        for line in ["cross = k", "l2 = 1", "r1 = e", "axis_right_x_plus = h", "cross = kp2"] {
            assert!(new.lines().any(|l| l == line), "{line}\n{new}");
        }
        assert!(shadps4_text(&new).is_none());
    }

    #[test]
    fn mega_drive_keys_replace_the_factory_ones_and_the_clashing_shortcuts() {
        let cfg = "bindings {\n\tkeys {\n\t\tup gamepads.1.up\n\t\ta gamepads.1.a\n\t\tu ui.enter_debugger\n\t\tp ui.screenshot\n\t}\n\tpads {\n\t}\n}\n";
        let new = blastem_text(cfg);
        assert!(new.contains("k gamepads.1.a") && new.contains("enter gamepads.1.start"));
        assert!(
            !new.contains("a gamepads.1.a\n\t\tu") && new.contains("p ui.screenshot"),
            "{new}"
        );
        assert_eq!(new.matches("gamepads.1.up").count(), 1);
        assert_eq!(blastem_text(&new), new);
    }
}
