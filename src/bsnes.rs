//! bsnes (Super Nintendo): liga o controle Xbox nos botões do SNES.
//! O bsnes só vem com o teclado ligado. Os botões do controle ficam no `settings.bml` (que o pacote traz ao lado do
//! `bsnes.exe`, o que deixa o programa "portátil"), no formato `Botão: teclado;controle`. O que o usuário já ligou
//! fica como está: o Aurora só acrescenta o controle nas linhas que ainda não o têm.
use std::path::Path;

/// Controle XInput de índice `n` (0 a 3), no número que o bsnes usa: (n << 32) | 0x045e028e.
fn xinput_id(n: u64) -> String {
    format!("0x{:x}", (n << 32) | 0x045e_028e)
}

/// Grupos do controle no bsnes: 0 analógicos, 1 direcional (hat), 2 gatilhos, 3 botões.
/// Botões do XInput: A 0, B 1, X 2, Y 3, Back 4, Start 5, LB 6, RB 7.
/// O SNES tem o B embaixo e o A à direita, como o A e o B do Xbox; X e Y também seguem a posição.
fn pad_binding(key: &str, id: &str) -> Option<String> {
    let button = |n: u8| Some(format!("{id}/3/{n}"));
    match key {
        "Up" => Some(format!("{id}/1/1/Lo")),
        "Down" => Some(format!("{id}/1/1/Hi")),
        "Left" => Some(format!("{id}/1/0/Lo")),
        "Right" => Some(format!("{id}/1/0/Hi")),
        "B" => button(0),
        "A" => button(1),
        "Y" => button(2),
        "X" => button(3),
        "Select" => button(4),
        "Start" => button(5),
        "L" => button(6),
        "R" => button(7),
        _ => None,
    }
}

/// Acrescenta o controle 1 na porta 1 e o controle 2 na porta 2. `None` se não há nada a mudar.
pub fn add_pads(bml: &str) -> Option<String> {
    let mut port = 0usize; // 1 ou 2 dentro de "ControllerPortN"
    let mut in_gamepad = false;
    let mut changed = false;
    let mut out = String::with_capacity(bml.len() + 1024);
    for line in bml.lines() {
        let indent = line.len() - line.trim_start().len();
        let t = line.trim();
        let mut new = None;
        match indent {
            2 => {
                port = match t.split(':').next().unwrap_or("") {
                    "ControllerPort1" => 1,
                    "ControllerPort2" => 2,
                    _ => 0,
                };
                in_gamepad = false;
            }
            4 => in_gamepad = port > 0 && t == "Gamepad",
            6 if in_gamepad => {
                let (key, val) = match t.split_once(':') {
                    Some((k, v)) => (k.trim(), v.trim()),
                    None => (t, ""),
                };
                let id = xinput_id(port as u64 - 1);
                if let Some(b) = pad_binding(key, &id) {
                    if !val.contains(&format!("{id}/")) {
                        let v = if val.is_empty() { b } else { format!("{val};{b}") };
                        new = Some(format!("{}{key}: {v}", " ".repeat(indent)));
                    }
                }
            }
            _ => {}
        }
        match new {
            Some(n) => {
                changed = true;
                out.push_str(&n);
            }
            None => out.push_str(line),
        }
        out.push('\n');
    }
    changed.then_some(out)
}

/// Liga o controle no `settings.bml` que fica ao lado do `bsnes.exe`.
pub fn prepare(exe: &Path) {
    let Some(file) = exe.parent().map(|d| d.join("settings.bml")) else {
        return;
    };
    let Ok(cur) = std::fs::read_to_string(&file) else {
        return;
    };
    let cur = match restore_drivers(&cur) {
        Some(new) => new,
        None => cur,
    };
    let cur = match clear_crash_flag(&cur) {
        Some(new) => new,
        None => cur,
    };
    let cur = match add_pads(&cur) {
        Some(new) => new,
        None => cur,
    };
    if std::fs::read_to_string(&file).ok().as_deref() != Some(cur.as_str()) {
        let _ = std::fs::write(&file, cur);
    }
}

/// Depois de um crash o bsnes desliga os drivers de hardware e GRAVA isso (`Driver: None` em Video, Audio e Input):
/// a janela fica preta e pequena, sem tela cheia, som nem controle. Volta aos drivers que o pacote traz.
pub fn restore_drivers(bml: &str) -> Option<String> {
    let mut section = "";
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for line in bml.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            section = line.trim();
        }
        let fixed = match (section, line.trim()) {
            ("Video", "Driver: None") => Some("OpenGL 3.2"),
            ("Audio", "Driver: None") => Some("waveOut"),
            ("Input", "Driver: None") => Some("Windows"),
            _ => None,
        };
        match fixed {
            Some(d) => {
                changed = true;
                let indent: String = line.chars().take_while(|c| *c == ' ').collect();
                out.push(format!("{indent}Driver: {d}"));
            }
            None => out.push(line.to_string()),
        }
    }
    if !changed {
        return None;
    }
    let nl = if bml.contains("\r\n") { "\r\n" } else { "\n" };
    if bml.ends_with('\n') {
        out.push(String::new());
    }
    Some(out.join(nl))
}

/// O bsnes grava `Crashed: true` ao abrir e `false` ao sair direito. Como o Aurora fecha o jogo à força, o marcador
/// fica verdadeiro e o próximo início mostra "Driver crash detected" (janela que trava o jogo). Limpamos antes de abrir.
pub fn clear_crash_flag(bml: &str) -> Option<String> {
    if !bml.lines().any(|l| l.trim() == "Crashed: true") {
        return None;
    }
    let nl = if bml.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = bml
        .lines()
        .map(|l| match l.trim() {
            "Crashed: true" => l.replace("true", "false"),
            _ => l.to_string(),
        })
        .collect();
    if bml.ends_with('\n') {
        out.push(String::new());
    }
    Some(out.join(nl))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BML: &str = "SuperFamicom\n  ControllerPort1: Gamepad\n    Gamepad\n      Up: 0x1/0/86\n      B: 0x1/0/60\n      Start: 0x1/0/91\n      TurboB\n    Mouse\n      Left: 0x2/1/0\n  ControllerPort2: Gamepad\n    Gamepad\n      Up\n      A\n";

    #[test]
    fn the_crash_flag_is_cleared_so_bsnes_never_shows_the_driver_crash_window() {
        let o = clear_crash_flag("General\n  Crashed: true\n  Other: true\n").unwrap();
        assert_eq!(o, "General\n  Crashed: false\n  Other: true\n");
        assert!(clear_crash_flag("General\n  Crashed: false\n").is_none());
    }

    #[test]
    fn drivers_the_crash_handler_turned_off_come_back() {
        let bml = "Video\n  Driver: None\n  Exclusive: false\nAudio\n  Driver: None\nInput\n  Driver: None\nOther\n  Driver: None\n";
        let o = restore_drivers(bml).unwrap();
        assert_eq!(
            o,
            "Video\n  Driver: OpenGL 3.2\n  Exclusive: false\nAudio\n  Driver: waveOut\nInput\n  Driver: Windows\nOther\n  Driver: None\n"
        );
        assert!(restore_drivers(&o).is_none());
    }

    #[test]
    fn the_xbox_pad_is_added_next_to_the_keyboard_keys() {
        let o = add_pads(BML).unwrap();
        assert!(o.contains("      Up: 0x1/0/86;0x45e028e/1/1/Lo\n"), "{o}");
        assert!(o.contains("      B: 0x1/0/60;0x45e028e/3/0\n"), "{o}");
        assert!(o.contains("      Start: 0x1/0/91;0x45e028e/3/5\n"), "{o}");
        // porta 2 (linhas vazias) usa o controle 2
        assert!(o.contains("      Up: 0x1045e028e/1/1/Lo\n"), "{o}");
        assert!(o.contains("      A: 0x1045e028e/3/1\n"), "{o}");
        // o mouse e o turbo ficam como estavam
        assert!(
            o.contains("      Left: 0x2/1/0\n") && o.contains("      TurboB\n"),
            "{o}"
        );
    }

    #[test]
    fn adding_twice_changes_nothing_more() {
        let once = add_pads(BML).unwrap();
        assert_eq!(add_pads(&once), None);
    }

    #[test]
    fn the_file_the_package_ships_gets_all_twelve_buttons_on_pad_one() {
        let o = add_pads(include_str!("../assets/bsnes-settings.bml")).unwrap();
        for k in [
            "Up", "Down", "Left", "Right", "B", "A", "Y", "X", "L", "R", "Select", "Start",
        ] {
            let line = o
                .lines()
                .find(|l| l.trim_start().starts_with(&format!("{k}: 0x1/0/")))
                .unwrap();
            assert!(line.contains(";0x45e028e/"), "{k}: {line}");
        }
    }
}
