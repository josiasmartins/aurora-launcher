//! Jogos baixados em .zip/.7z: descompacta sozinho, ao lado do arquivo (que é mantido).
//! Só em pastas de um console (ex.: D:\PS1) e só quando o conteúdo é de jogo: nada de programas.
use crate::systems;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

/// Arquivos que são um jogo por si só (um pacote precisa ter pelo menos um).
const GAME: &[&str] = &[
    "cue", "chd", "iso", "gcm", "rvz", "gcz", "wbfs", "nsp", "xci", "cso", "pbp", "gba", "3ds", "cci", "nds", "sfc",
    "smc", "n64", "z64", "v64", "nes", "gdi", "cdi",
];
/// Acompanhantes aceitos. Qualquer outra extensão faz o pacote ser ignorado.
const EXTRA: &[&str] = &[
    "bin", "raw", "sub", "sbi", "ccd", "img", "m3u", "txt", "nfo", "jpg", "png",
];
const TEMP: &str = ".aurora-tmp";

fn ext(p: &str) -> String {
    Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn safe_contents(names: &[&str]) -> bool {
    let files: Vec<&&str> = names.iter().filter(|n| !n.ends_with('/')).collect();
    let inside = |n: &str| !n.contains(':') && !n.starts_with(['/', '\\']) && !n.split(['/', '\\']).any(|p| p == "..");
    !files.is_empty()
        && files
            .iter()
            .all(|n| inside(n) && (GAME.contains(&ext(n).as_str()) || EXTRA.contains(&ext(n).as_str())))
        && files.iter().any(|n| GAME.contains(&ext(n).as_str()))
}

pub(crate) fn tar() -> Command {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into());
    let mut c = Command::new(root.join("System32").join("tar.exe"));
    c.creation_flags(0x0800_0000); // sem janela
    c
}

fn extract(archive: &Path) {
    let Some(stem) = archive.file_stem() else { return };
    let dest = archive.with_file_name(stem);
    if dest.exists() {
        return; // já descompactado
    }
    // arquivo com senha ou corrompido não é listado: fica como está
    let Ok(list) = tar().arg("-tf").arg(archive).output() else {
        return;
    };
    let text = String::from_utf8_lossy(&list.stdout);
    if !list.status.success() || !safe_contents(&text.lines().collect::<Vec<_>>()) {
        return;
    }
    let mut tmp = dest.clone().into_os_string();
    tmp.push(TEMP);
    let tmp = PathBuf::from(tmp);
    if tmp.exists() || std::fs::create_dir(&tmp).is_err() {
        return;
    }
    let ok = tar()
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&tmp)
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok || std::fs::rename(&tmp, &dest).is_err() {
        let _ = std::fs::remove_dir_all(&tmp); // pasta criada aqui mesmo, incompleta
    }
}

pub fn extract_all(dirs: &[PathBuf]) {
    for root in dirs {
        let walk = WalkDir::new(root).max_depth(4).into_iter().filter_entry(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            e.depth() == 0
                || !(n.starts_with('$') || n.ends_with(TEMP) || crate::library::SKIP_DIRS.contains(&n.as_str()))
        });
        for e in walk.flatten().filter(|e| e.file_type().is_file()) {
            let p = e.path();
            if matches!(ext(&p.to_string_lossy()).as_str(), "zip" | "7z") && systems::hint_from_path(p).is_some() {
                extract(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_game_packages() {
        assert!(safe_contents(&["Jogo (Track 01).bin", "Jogo.cue"]));
        assert!(!safe_contents(&["Jogo.cue", "setup.exe"]));
        assert!(!safe_contents(&["../fora.iso"]));
        assert!(!safe_contents(&["C:/x.iso"]));
        assert!(!safe_contents(&["leia.txt"]));
    }

    #[test]
    fn extracts_into_sibling_folder() {
        let base = std::env::temp_dir().join(format!("aurora-zip-{}", std::process::id()));
        let ps1 = base.join("PS1");
        std::fs::create_dir_all(&ps1).unwrap();
        std::fs::write(ps1.join("a.cue"), "FILE").unwrap();
        assert!(tar()
            .args(["-a", "-cf", "Jogo.zip", "a.cue"])
            .current_dir(&ps1)
            .status()
            .unwrap()
            .success());
        std::fs::remove_file(ps1.join("a.cue")).unwrap();
        extract_all(std::slice::from_ref(&base));
        assert!(ps1.join("Jogo").join("a.cue").is_file());
        assert!(ps1.join("Jogo.zip").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Descompacta de verdade a pasta indicada em AURORA_ROMS e lista o que a biblioteca passa a ver.
    #[test]
    #[ignore]
    fn real_folder() {
        let dir = PathBuf::from(std::env::var("AURORA_ROMS").unwrap());
        for g in crate::library::scan(&[dir], &[]) {
            println!("jogo: {} [{}] {}", g.title, g.system, g.path.display());
        }
    }
}
