//! Backup de saves em uma pasta sincronizada (Google Drive para computador).
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
}
fn docs() -> PathBuf {
    directories::UserDirs::new().and_then(|u| u.document_dir().map(|p| p.to_path_buf())).unwrap_or_default()
}

/// Procura a pasta do Google Drive para computador.
pub fn detect_drive() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = vec![];
    for l in b'D'..=b'Z' {
        for n in ["My Drive", "Meu Drive"] {
            c.push(PathBuf::from(format!("{}:\\{n}", l as char)));
        }
    }
    if let Some(u) = directories::UserDirs::new() {
        for n in ["Google Drive", "My Drive", "Meu Drive"] {
            c.push(u.home_dir().join(n));
        }
    }
    c.into_iter().find(|p| p.is_dir())
}

/// Pastas de saves de cada emulador: (rótulo, caminho).
pub fn save_dirs(emu: &str, exe: &Path) -> Vec<(String, PathBuf)> {
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut v: Vec<(String, PathBuf)> = vec![];
    match emu {
        "pcsx2" => {
            let base = if dir.join("portable.ini").exists() { dir.clone() } else { docs().join("PCSX2") };
            v.push(("memcards".into(), base.join("memcards")));
            v.push(("sstates".into(), base.join("sstates")));
        }
        "rpcs3" => v.push(("savedata".into(), dir.join("dev_hdd0/home/00000001/savedata"))),
        "ppsspp" => {
            let base = if dir.join("memstick").exists() { dir.join("memstick/PSP") } else { docs().join("PPSSPP/PSP") };
            v.push(("SAVEDATA".into(), base.join("SAVEDATA")));
            v.push(("PPSSPP_STATE".into(), base.join("PPSSPP_STATE")));
        }
        "eden" | "yuzu" | "suyu" | "citron" | "sudachi" => {
            let a = appdata().join(emu).join("nand/user/save");
            let p = dir.join("user/nand/user/save");
            v.push(("save".into(), if p.exists() { p } else { a }));
        }
        "ryujinx" => {
            let p = dir.join("portable/bis/user/save");
            v.push(("save".into(), if p.exists() { p } else { appdata().join("Ryujinx/bis/user/save") }));
        }
        "shadps4" => {
            let p = dir.join("user/savedata");
            v.push(("savedata".into(), if p.exists() { p } else { appdata().join("shadPS4/savedata") }));
        }
        "xenia" => v.push(("content".into(), dir.join("content"))),
        _ => {}
    }
    v.into_iter().filter(|(_, p)| p.parent().map_or(false, |x| x.exists())).collect()
}

fn mtime(p: &Path) -> SystemTime {
    std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Copia apenas arquivos mais novos (nunca apaga nada). Devolve quantos copiou.
fn mirror(src: &Path, dst: &Path) -> usize {
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(src) else { return 0 };
    for e in rd.flatten() {
        let p = e.path();
        let target = dst.join(e.file_name());
        if p.is_dir() {
            n += mirror(&p, &target);
        } else if !target.exists() || mtime(&p) > mtime(&target) {
            if let Some(par) = target.parent() {
                let _ = std::fs::create_dir_all(par);
            }
            if std::fs::copy(&p, &target).is_ok() {
                n += 1;
            }
        }
    }
    n
}

fn root(cloud: &Path, emu: &str) -> PathBuf {
    cloud.join("Aurora").join("Saves").join(emu)
}

pub fn backup(cloud: &Path, emu: &str, exe: &Path) -> usize {
    save_dirs(emu, exe).iter().map(|(l, p)| mirror(p, &root(cloud, emu).join(l))).sum()
}

pub fn restore(cloud: &Path, emu: &str, exe: &Path) -> usize {
    save_dirs(emu, exe).iter().map(|(l, p)| mirror(&root(cloud, emu).join(l), p)).sum()
}
