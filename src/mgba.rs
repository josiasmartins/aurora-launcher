//! mGBA: de fábrica ele liga só o direcional e o analógico do controle; os botões ficam sem função.
use std::path::{Path, PathBuf};

const SECTION: &str = "[gba.input.SDLB]";
/// Botões do controle XInput, na numeração do SDL: A, B, LB, RB, Back e Start.
const KEYS: [(&str, u8); 6] = [("keyA", 0), ("keyB", 1), ("keyL", 4), ("keyR", 5), ("keySelect", 6), ("keyStart", 7)];

fn config_file(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if dir.join("portable.ini").is_file() {
        return Some(dir.join("config.ini"));
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("mGBA").join("config.ini"))
}

/// Liga os botões que ainda não têm função; o que o usuário configurou fica como está.
fn add_buttons(ini: &str) -> Option<String> {
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let start = match lines.iter().position(|l| l.trim() == SECTION) {
        Some(i) => i + 1,
        None => {
            lines.push(SECTION.to_string());
            lines.len()
        }
    };
    let end = lines[start..].iter().position(|l| l.starts_with('[')).map_or(lines.len(), |n| start + n);
    // com qualquer botão já definido, o mapeamento é do usuário
    if lines[start..end].iter().any(|l| KEYS.iter().any(|(k, _)| l.split('=').next().map(str::trim) == Some(*k))) {
        return None;
    }
    lines.splice(start..start, KEYS.iter().map(|(k, v)| format!("{k}={v}")));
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
        assert!(add_buttons(&new).is_none());
        assert!(add_buttons("[gba.input.SDLB]\nkeyA=3\n").is_none());
    }
}
