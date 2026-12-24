//! mGBA: de fábrica ele liga só o direcional e o analógico do controle; os botões ficam sem função.
use std::path::{Path, PathBuf};

const SECTION: &str = "[gba.input.SDLB]";
/// Botões do controle XInput, na numeração do SDL: A, B, LB, RB, Back e Start.
const KEYS: [(&str, u8); 6] = [
    ("keyA", 0),
    ("keyB", 1),
    ("keyL", 4),
    ("keyR", 5),
    ("keySelect", 6),
    ("keyStart", 7),
];

fn config_file(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if dir.join("portable.ini").is_file() {
        return Some(dir.join("config.ini"));
    }
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("APPDATA")?).join("mGBA");
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?
        .join("mgba");
    Some(base.join("config.ini"))
}

/// Direcional (hat 0) do controle. Os números são as teclas do GBA no mGBA: direita 4, esquerda 5, cima 6, baixo 7.
/// Com a seção [gba.input.SDLB] presente o mGBA deixa de ligar a seta sozinho: se ela só tiver botões, a seta para
/// de funcionar. (O Game Boy não tem analógico, então não há nada para ligar nos eixos.)
const MOVE: [(&str, u8); 4] = [("hat0Up", 6), ("hat0Right", 4), ("hat0Down", 7), ("hat0Left", 5)];

/// Liga os botões e o direcional que ainda não têm função; o que o usuário configurou fica como está.
fn add_buttons(ini: &str) -> Option<String> {
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let start = match lines.iter().position(|l| l.trim() == SECTION) {
        Some(i) => i + 1,
        None => {
            lines.push(SECTION.to_string());
            lines.len()
        }
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.starts_with('['))
        .map_or(lines.len(), |n| start + n);
    let name = |l: &String| l.split('=').next().map(|k| k.trim().to_string()).unwrap_or_default();
    let has_buttons = lines[start..end]
        .iter()
        .any(|l| KEYS.iter().any(|(k, _)| name(l) == *k));
    let has_move = lines[start..end].iter().any(|l| name(l).starts_with("hat"));
    if has_buttons && has_move {
        return None; // o mapeamento é do usuário (ou já foi feito)
    }
    let mut add: Vec<String> = vec![];
    if !has_buttons {
        add.extend(KEYS.iter().map(|(k, v)| format!("{k}={v}")));
    }
    if !has_move {
        add.extend(MOVE.iter().map(|(k, v)| format!("{k}={v}")));
    }
    lines.splice(start..start, add);
    Some(lines.join("\n") + "\n")
}

pub fn prepare(exe: &Path) {
    let Some(file) = config_file(exe) else { return };
    if !crate::gfx::xinput_connected() {
        return;
    }
    if let Some(new) = add_buttons(&std::fs::read_to_string(&file).unwrap_or_default()) {
        if let Some(d) = file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&file, new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_once_and_keeps_user_mapping() {
        let new = add_buttons("[ports.qt]\nfullscreen=1\n").unwrap();
        assert!(new.starts_with("[ports.qt]") && new.contains("[gba.input.SDLB]\nkeyA=0\nkeyB=1"));
        assert!(
            new.contains("hat0Up=6") && new.contains("hat0Right=4") && !new.contains("axis"),
            "a seta também, e sem analógico: {new}"
        );
        assert!(add_buttons(&new).is_none());
        // quem já tem só os botões (versão anterior) ganha o direcional, sem perder os botões
        let old = "[gba.input.SDLB]\nkeyA=0\nkeyB=1\n";
        let fixed = add_buttons(old).unwrap();
        assert!(
            fixed.contains("keyA=0") && fixed.contains("hat0Right=4") && !fixed.contains("keyL="),
            "{fixed}"
        );
        // mapeamento completo do usuário (botões e direcional): intocado
        assert!(add_buttons("[gba.input.SDLB]\nkeyA=3\nhat0Up=6\n").is_none());
    }
}
