//! DuckStation (PS1) pronto para usar: sem assistente, com o controle mapeado e a BIOS achada sozinha.
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const PAD: &[(&str, &str)] = &[
    ("Up", "DPadUp"),
    ("Down", "DPadDown"),
    ("Left", "DPadLeft"),
    ("Right", "DPadRight"),
    ("Cross", "A"),
    ("Circle", "B"),
    ("Square", "X"),
    ("Triangle", "Y"),
    ("Start", "Start"),
    ("Select", "Back"),
    ("L1", "LeftShoulder"),
    ("R1", "RightShoulder"),
    ("L2", "+LeftTrigger"),
    ("R2", "+RightTrigger"),
    ("L3", "LeftStick"),
    ("R3", "RightStick"),
    ("LLeft", "-LeftX"),
    ("LRight", "+LeftX"),
    ("LUp", "-LeftY"),
    ("LDown", "+LeftY"),
    ("RLeft", "-RightX"),
    ("RRight", "+RightX"),
    ("RUp", "-RightY"),
    ("RDown", "+RightY"),
];

pub(crate) fn data_dir(exe: &Path) -> Option<PathBuf> {
    let beside = exe.parent()?;
    if beside.join("portable.txt").is_file() || beside.join("settings.ini").is_file() {
        return Some(beside.to_path_buf());
    }
    let dirs = directories::UserDirs::new()?;
    let local = directories::BaseDirs::new()?.data_local_dir().join("DuckStation");
    let docs = dirs.document_dir().map(|d| d.join("DuckStation"));
    match docs {
        Some(d) if !local.is_dir() && d.is_dir() => Some(d),
        _ => Some(local),
    }
}

/// Início e fim (linhas) do corpo da seção, criando-a se faltar.
fn section(lines: &mut Vec<String>, name: &str) -> (usize, usize) {
    let head = format!("[{name}]");
    let start = match lines.iter().position(|l| l.trim() == head) {
        Some(i) => i + 1,
        None => {
            lines.push(head);
            lines.len()
        }
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |n| start + n);
    (start, end)
}

pub(crate) fn set(lines: &mut Vec<String>, sec: &str, key: &str, value: &str) {
    let (a, b) = section(lines, sec);
    let line = format!("{key} = {value}");
    match (a..b).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
        Some(i) => lines[i] = line,
        None => lines.insert(a, line),
    }
}

fn configure(text: &str) -> String {
    let mut l: Vec<String> = text.lines().map(str::to_string).collect();
    set(&mut l, "Main", "SettingsVersion", "3");
    set(&mut l, "Main", "SetupWizardIncomplete", "false");
    set(&mut l, "Main", "ConfirmPowerOff", "false");
    set(&mut l, "AutoUpdater", "CheckAtStartup", "false");
    let (a, b) = section(&mut l, "Pad1");
    if !l[a..b].iter().any(|x| x.contains("SDL-")) {
        // mantém o teclado e acrescenta o controle
        for (key, btn) in PAD.iter().rev() {
            l.insert(a, format!("{key} = SDL-0/{btn}"));
        }
    }
    // sem isto o teclado não faz nada: o DuckStation não completa um settings.ini que já tem a seção
    let keys: Vec<(&str, &str)> = crate::keyboard::PS.iter().map(|k| (k.0, k.1)).collect();
    crate::keyboard::add_to_ini(&mut l, "Pad1", &keys);
    set(&mut l, "Pad1", "Type", "AnalogController");
    l.join("\n") + "\n"
}

/// BIOS de PS1 tem exatamente 512 KB.
fn is_bios(p: &Path) -> bool {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let folder = p
        .parent()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    (name.ends_with(".bin") || name.ends_with(".rom"))
        && (name.starts_with("scph") || name.starts_with("ps") || folder == "bios")
        && p.metadata().is_ok_and(|m| m.len() == 512 * 1024)
}

fn find_bios(dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter()
        .flat_map(|d| WalkDir::new(d).max_depth(3).into_iter().filter_map(Result::ok))
        .map(|e| e.into_path())
        .filter(|p| is_bios(p))
        .take(8)
        .collect()
}

/// Deixa o DuckStation pronto. `Err(pasta)` = não há BIOS nenhuma ali (o emulador só mostraria uma janela de erro).
pub fn prepare(exe: &Path, rom_dirs: &[PathBuf]) -> Result<(), PathBuf> {
    let Some(data) = data_dir(exe) else { return Ok(()) };
    let bios = data.join("bios");
    let _ = std::fs::create_dir_all(&bios);
    let ini = data.join("settings.ini");
    let text = std::fs::read_to_string(&ini).unwrap_or_default();
    let new = configure(&text);
    if new != text {
        let _ = std::fs::write(&ini, &new);
    }
    let has = |d: &Path| {
        std::fs::read_dir(d).is_ok_and(|r| r.flatten().any(|e| e.metadata().is_ok_and(|m| m.len() == 512 * 1024)))
    };
    // pasta de BIOS que o usuário já tenha escolhido no próprio DuckStation
    let custom = new
        .split("[BIOS]")
        .nth(1)
        .and_then(|s| s.split("\n[").next())
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.split_once('=')
                    .filter(|(k, _)| k.trim() == "SearchDirectory")
                    .map(|(_, v)| data.join(v.trim()))
            })
        });
    if has(&bios) || custom.is_some_and(|c| has(&c)) {
        return Ok(());
    }
    let found = find_bios(rom_dirs);
    for f in &found {
        if let Some(n) = f.file_name() {
            let _ = std::fs::copy(f, bios.join(n));
        }
    }
    if has(&bios) {
        Ok(())
    } else {
        Err(bios)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configures_once_and_keeps_keyboard() {
        let out = configure("[Pad1]\nCross = Keyboard/K\n\n[Hotkeys]\nX = 1\n");
        assert!(out.contains("Cross = Keyboard/K") && out.contains("Cross = SDL-0/A"));
        assert!(out.contains("SetupWizardIncomplete = false") && out.contains("SettingsVersion = 3"));
        assert_eq!(configure(&out), out);
    }

    #[test]
    fn finds_bios_only_by_size_and_name() {
        let base = std::env::temp_dir().join(format!("aurora-bios-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("scph5501.bin"), vec![0u8; 512 * 1024]).unwrap();
        std::fs::write(base.join("jogo.bin"), vec![0u8; 512 * 1024]).unwrap();
        let f = find_bios(std::slice::from_ref(&base));
        assert_eq!(f.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// AURORA_DUCK = DuckStation numa cópia portátil: configura e abre por alguns segundos.
    #[test]
    #[ignore]
    fn real_duck() {
        let exe = PathBuf::from(std::env::var("AURORA_DUCK").unwrap());
        println!("tem BIOS: {}", prepare(&exe, &[]).is_ok());
        let mut c = std::process::Command::new(&exe)
            .current_dir(exe.parent().unwrap())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_secs(20));
        let _ = c.kill();
        let _ = c.wait();
    }
}
