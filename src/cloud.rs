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
    if let Some(p) = c.into_iter().find(|p| p.is_dir()) {
        return Some(p);
    }
    // OneDrive já vem configurado no Windows 10/11: nenhuma conta nem instalação extra
    for var in ["OneDriveConsumer", "OneDrive"] {
        if let Some(p) = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_dir()) {
            return Some(p);
        }
    }
    None
}

/// Nome amigável do serviço da pasta de nuvem.
pub fn provider_name(p: &Path) -> &'static str {
    let s = p.to_string_lossy().to_lowercase();
    if s.contains("onedrive") { "OneDrive" } else { "Google Drive" }
}

/// Pastas de saves de cada emulador: (rótulo, caminho).
pub fn save_dirs(emu: &str, exe: &Path) -> Vec<(String, PathBuf)> {
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut v: Vec<(String, PathBuf)> = vec![];
    match emu {
        "pcsx2" => {
            let base = if dir.join("portable.ini").exists() { dir.clone() } else { docs().join("PCSX2") };
            v.push(("memcards".into(), base.join("memcards")));
        }
        "rpcs3" => v.push(("savedata".into(), dir.join("dev_hdd0/home/00000001/savedata"))),
        "ppsspp" => {
            let base = if dir.join("memstick").exists() { dir.join("memstick/PSP") } else { docs().join("PPSSPP/PSP") };
            v.push(("SAVEDATA".into(), base.join("SAVEDATA")));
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
fn mirror(src: &Path, dst: &Path, only: Option<&str>) -> usize {
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(src) else { return 0 };
    for e in rd.flatten() {
        let p = e.path();
        if let Some(o) = only {
            if !e.file_name().to_string_lossy().starts_with(o) {
                continue;
            }
        }
        let target = dst.join(e.file_name());
        if p.is_dir() {
            n += mirror(&p, &target, None);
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

/// Identifica o jogo na nuvem: Aurora/Saves/<Console>/<Jogo>/
#[derive(Clone, Debug)]
pub struct GameRef {
    pub system: String,
    pub title: String,
    pub code: Option<String>,
}

fn safe(n: &str) -> String {
    let s: String = n.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() { "Sem nome".into() } else { s }
}

fn game_root(cloud: &Path, g: &GameRef) -> PathBuf {
    cloud.join("Aurora").join("Saves").join(safe(&g.system)).join(safe(&g.title))
}

/// Só RPCS3 e PPSSPP guardam os saves em pastas/arquivos nomeados pelo código do jogo.
fn filter_for<'a>(emu: &str, label: &str, code: Option<&'a str>) -> Option<&'a str> {
    match (emu, label) {
        ("rpcs3", "savedata") | ("ppsspp", _) => code,
        _ => None,
    }
}

/// Pasta de um item de save: por jogo quando dá para separar pelo código; senão compartilhada do console (uma cópia só).
fn dest(cloud: &Path, emu: &str, label: &str, g: &GameRef) -> PathBuf {
    if filter_for(emu, label, g.code.as_deref()).is_some() {
        game_root(cloud, g).join(emu).join(label)
    } else {
        cloud.join("Aurora").join("Saves").join(safe(&g.system)).join("_Compartilhado").join(emu).join(label)
    }
}

/// Envia os saves do jogo para a nuvem e grava um manifesto legível.
pub fn backup(cloud: &Path, emu: &str, exe: &Path, g: &GameRef) -> usize {
    let root = game_root(cloud, g);
    let n = save_dirs(emu, exe).iter().map(|(l, p)| mirror(p, &dest(cloud, emu, l, g), filter_for(emu, l, g.code.as_deref()))).sum();
    let when = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let m = format!(
        "{{\n  \"jogo\": {:?},\n  \"console\": {:?},\n  \"emulador\": {:?},\n  \"codigo\": {:?},\n  \"ultimo_backup\": {:?}\n}}\n",
        g.title, g.system, emu, g.code.clone().unwrap_or_default(), when
    );
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::write(root.join("aurora.json"), m);
    n
}

/// Traz da nuvem os saves de um jogo para o emulador.
pub fn restore(cloud: &Path, emu: &str, exe: &Path, g: &GameRef) -> usize {
    save_dirs(emu, exe).iter().map(|(l, p)| mirror(&dest(cloud, emu, l, g), p, filter_for(emu, l, g.code.as_deref()))).sum()
}

fn json_field(t: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\":");
    let i = t.find(&k)? + k.len();
    let rest = t[i..].trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for c in rest.chars() {
        if esc {
            out.push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

/// Lista o que existe na nuvem: (console, jogo, emulador, código).
pub fn list_cloud(cloud: &Path) -> Vec<(GameRef, String)> {
    let mut v = vec![];
    let base = cloud.join("Aurora").join("Saves");
    let Ok(sys) = std::fs::read_dir(&base) else { return v };
    for s in sys.flatten().filter(|e| e.path().is_dir()) {
        let Ok(games) = std::fs::read_dir(s.path()) else { continue };
        for g in games.flatten().filter(|e| e.path().is_dir()) {
            let Ok(t) = std::fs::read_to_string(g.path().join("aurora.json")) else { continue };
            let (Some(emu), title) = (json_field(&t, "emulador"), json_field(&t, "jogo")) else { continue };
            let code = json_field(&t, "codigo").filter(|c| !c.is_empty());
            v.push((GameRef { system: s.file_name().to_string_lossy().to_string(), title: title.unwrap_or_else(|| g.file_name().to_string_lossy().to_string()), code }, emu));
        }
    }
    v
}

/// Onde ficam os saves: uma pasta sincronizada pelo OneDrive ou pelo Google Drive para computador.
#[derive(Clone)]
pub enum Target {
    Folder(PathBuf),
}

pub fn backup_game(t: &Target, emu: &str, exe: &Path, g: &GameRef) -> Result<usize, String> {
    let Target::Folder(d) = t;
    Ok(backup(d, emu, exe, g))
}

pub fn restore_game(t: &Target, emu: &str, exe: &Path, g: &GameRef) -> Result<usize, String> {
    let Target::Folder(d) = t;
    Ok(restore(d, emu, exe, g))
}

/// Restaura tudo que existe na nuvem. Devolve (jogos, arquivos, jogos sem emulador instalado).
pub fn restore_everything(t: &Target, emus: &[(String, PathBuf)]) -> Result<(usize, usize, usize), String> {
    let Target::Folder(base) = t;
    let base = base.clone();
    let (mut games, mut files, mut none) = (0, 0, 0);
    for (g, emu) in list_cloud(&base) {
        match emus.iter().find(|(id, _)| *id == emu) {
            Some((_, exe)) => {
                files += restore(&base, &emu, exe, &g);
                games += 1;
            }
            None => none += 1,
        }
    }
    Ok((games, files, none))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let t = std::env::temp_dir().join("aurora-cloud-test");
        let _ = std::fs::remove_dir_all(&t);
        let emu = t.join("rpcs3");
        let sd = emu.join("dev_hdd0/home/00000001/savedata");
        std::fs::create_dir_all(sd.join("BLUS30769-AUTO")).unwrap();
        std::fs::create_dir_all(sd.join("BLUS99999-OUTRO")).unwrap();
        std::fs::write(sd.join("BLUS30769-AUTO/DATA.BIN"), b"bleach").unwrap();
        std::fs::write(sd.join("BLUS99999-OUTRO/DATA.BIN"), b"outro").unwrap();
        let drive = t.join("Meu Drive");
        std::fs::create_dir_all(&drive).unwrap();
        let exe = emu.join("rpcs3.exe");
        let g = GameRef { system: "PlayStation 3".into(), title: "BLEACH: Soul Resurreccion".into(), code: Some("BLUS30769".into()) };
        assert_eq!(backup(&drive, "rpcs3", &exe, &g), 1, "só o save do jogo");
        let man = drive.join("Aurora/Saves/PlayStation 3/BLEACH_ Soul Resurreccion/aurora.json");
        println!("{}", std::fs::read_to_string(&man).unwrap());
        std::fs::create_dir_all(t.join("pcsx2/memcards")).unwrap();
        std::fs::write(t.join("pcsx2/memcards/Mcd001.ps2"), b"mc").unwrap();
        let g2 = GameRef { system: "PlayStation 2".into(), title: "GTA SA".into(), code: None };
        let g3 = GameRef { system: "PlayStation 2".into(), title: "God of War".into(), code: None };
        let pexe = t.join("pcsx2/pcsx2-qt.exe");
        std::fs::write(t.join("pcsx2/portable.ini"), b"").unwrap();
        assert_eq!(backup(&drive, "pcsx2", &pexe, &g2), 1);
        assert_eq!(backup(&drive, "pcsx2", &pexe, &g3), 0, "cartão compartilhado enviado só uma vez");
        assert!(drive.join("Aurora/Saves/PlayStation 2/_Compartilhado/pcsx2/memcards/Mcd001.ps2").exists());
        assert_eq!(list_cloud(&drive).len(), 3);
        let l: Vec<_> = list_cloud(&drive).into_iter().filter(|(g, _)| g.title.starts_with("BLEACH")).collect();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0.title, "BLEACH: Soul Resurreccion");
        assert_eq!(l[0].0.code.as_deref(), Some("BLUS30769"));
        std::fs::remove_dir_all(sd.join("BLUS30769-AUTO")).unwrap();
        assert_eq!(restore(&drive, "rpcs3", &exe, &l[0].0), 1);
        assert_eq!(std::fs::read(sd.join("BLUS30769-AUTO/DATA.BIN")).unwrap(), b"bleach");
        let _ = std::fs::remove_dir_all(&t);
    }
}
