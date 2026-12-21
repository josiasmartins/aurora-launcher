//! PCSX2: deixa o emulador pronto antes do primeiro jogo, para o assistente de configuração ("Welcome to PCSX2!")
//! nunca aparecer. Pula o assistente, desliga a busca de atualização e aponta para a BIOS que já está no PC.
use std::path::{Path, PathBuf};

/// BIOS de PS2: arquivos .bin de 4 MB. Prefere a americana, depois qualquer outra.
pub(crate) fn find_bios(dir: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case("bin")) && p.metadata().map_or(false, |m| m.len() >= 3 * 1024 * 1024))
        .collect();
    v.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        (!n.contains("-us") && !n.contains("usa"), n)
    });
    v.into_iter().next()
}

/// Pastas "BIOS" ao lado das ROMs (D:\PS2\games -> D:\PS2\BIOS) e dentro delas.
fn bios_dirs(rom_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    for r in rom_dirs {
        let r = r.clone();
        for base in [Some(r.clone()), r.parent().map(Path::to_path_buf), r.parent().and_then(Path::parent).map(Path::to_path_buf)].into_iter().flatten() {
            for n in ["BIOS", "bios", "Bios"] {
                let d = base.join(n);
                if d.is_dir() && !out.contains(&d) {
                    out.push(d);
                }
            }
        }
    }
    out
}

pub(crate) fn configure(text: &str, bios: Option<(&Path, &str)>) -> String {
    let mut l: Vec<String> = text.lines().map(str::to_string).collect();
    crate::duck::set(&mut l, "UI", "SetupWizardIncomplete", "false");
    crate::duck::set(&mut l, "UI", "ConfirmShutdown", "false");
    crate::duck::set(&mut l, "AutoUpdater", "CheckAtStartup", "false");
    if let Some((dir, file)) = bios {
        crate::duck::set(&mut l, "Folders", "Bios", &dir.to_string_lossy());
        crate::duck::set(&mut l, "Filenames", "BIOS", file);
    }
    l.join("\n") + "\n"
}

/// Antes de abrir um jogo de PS2. Devolve true se mexeu no arquivo.
pub(crate) fn prepare(exe: &Path, rom_dirs: &[PathBuf]) -> bool {
    let Some(ini) = crate::gfx::config_path("pcsx2", exe).or_else(|| {
        let d = exe.parent()?;
        Some(if d.join("portable.ini").exists() { d.join("inis/PCSX2.ini") } else { directories::UserDirs::new()?.document_dir()?.join("PCSX2/inis/PCSX2.ini") })
    }) else {
        return false;
    };
    let old = std::fs::read_to_string(&ini).unwrap_or_default();
    let bios = bios_dirs(rom_dirs).into_iter().find_map(|d| find_bios(&d).map(|f| (d, f)));
    let bios_ref = bios.as_ref().map(|(d, f)| (d.as_path(), f.file_name().unwrap_or_default().to_string_lossy().to_string()));
    let new = configure(&old, bios_ref.as_ref().map(|(d, f)| (*d, f.as_str())));
    if new.trim() == old.trim() {
        return false;
    }
    if let Some(p) = ini.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(&ini, new).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setup_wizard_is_skipped() {
        let first_run = "[UI]\nTheme = darkfusionblue\nSetupWizardIncomplete = true\n\n[Folders]\nBios = bios\n\n[Filenames]\nBIOS = \n";
        let out = configure(first_run, Some((Path::new("D:\\PS2\\BIOS"), "scph77001-us.bin")));
        assert!(out.contains("SetupWizardIncomplete = false") && !out.contains("SetupWizardIncomplete = true"), "{out}");
        assert!(out.contains("Bios = D:\\PS2\\BIOS") && out.contains("BIOS = scph77001-us.bin"), "{out}");
        assert!(out.contains("CheckAtStartup = false") && out.contains("Theme = darkfusionblue"));
        assert_eq!(configure(&out, Some((Path::new("D:\\PS2\\BIOS"), "scph77001-us.bin"))).trim(), out.trim(), "aplicar duas vezes não muda nada");
    }

    #[test]
    fn an_empty_or_missing_file_also_gets_configured() {
        let out = configure("", None);
        assert!(out.contains("[UI]") && out.contains("SetupWizardIncomplete = false"));
    }

    #[test]
    fn it_finds_the_us_bios_next_to_the_games() {
        let t = std::env::temp_dir().join(format!("aurora-ps2bios-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("BIOS")).unwrap();
        std::fs::create_dir_all(t.join("games")).unwrap();
        for n in ["scph10000-jp.bin", "scph77001-us.bin"] {
            std::fs::write(t.join("BIOS").join(n), vec![0u8; 4 * 1024 * 1024]).unwrap();
        }
        std::fs::write(t.join("BIOS").join("scph77001-us.nvm"), b"x").unwrap();
        let dirs = bios_dirs(&[t.join("games")]);
        assert_eq!(dirs[0], t.join("BIOS"));
        let f = find_bios(&dirs[0]).unwrap();
        assert!(f.ends_with("scph77001-us.bin"), "{f:?}");
        let _ = std::fs::remove_dir_all(&t);
    }
}
