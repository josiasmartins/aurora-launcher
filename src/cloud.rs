//! Backup de saves em uma pasta sincronizada (OneDrive ou Dropbox).
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
}
fn docs() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.document_dir().map(|p| p.to_path_buf()))
        .unwrap_or_default()
}

/// Procura a pasta do OneDrive (já vem configurada no Windows: nenhuma conta nem instalação extra).
pub fn detect_onedrive() -> Option<PathBuf> {
    // instância isolada (testes): nunca mexe na nuvem de verdade (AURORA_ONEDRIVE_DIR finge uma)
    if std::env::var_os("AURORA_DATA").is_some() {
        return std::env::var_os("AURORA_ONEDRIVE_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
    }
    for var in ["OneDriveConsumer", "OneDrive"] {
        if let Some(p) = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_dir()) {
            return Some(p);
        }
    }
    directories::UserDirs::new()
        .map(|u| u.home_dir().join("OneDrive"))
        .filter(|p| p.is_dir())
}

/// Lê o `info.json` do Dropbox: a conta pessoal primeiro, a de trabalho só se não houver outra.
fn dropbox_from_info(files: &[PathBuf]) -> Option<PathBuf> {
    for f in files {
        let Some(v) = std::fs::read_to_string(f)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        else {
            continue;
        };
        for k in ["personal", "business"] {
            if let Some(p) = v[k]["path"].as_str().map(PathBuf::from).filter(|p| p.is_dir()) {
                return Some(p);
            }
        }
    }
    None
}

/// Pasta do Dropbox: quem diz onde ela está é o próprio Dropbox (`info.json`), com a pasta padrão como reserva.
pub fn detect_dropbox() -> Option<PathBuf> {
    if std::env::var_os("AURORA_DATA").is_some() {
        return std::env::var_os("AURORA_DROPBOX_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
    }
    let mut infos = vec![appdata().join("Dropbox/info.json")];
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        infos.push(PathBuf::from(l).join("Dropbox/info.json"));
    }
    if let Some(p) = dropbox_from_info(&infos) {
        return Some(p);
    }
    directories::UserDirs::new()
        .map(|u| u.home_dir().join("Dropbox"))
        .filter(|p| p.is_dir())
}

/// Os serviços de nuvem encontrados neste PC: (nome, pasta). OneDrive primeiro.
pub fn providers() -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![];
    if let Some(p) = detect_onedrive() {
        v.push(("OneDrive", p));
    }
    if let Some(p) = detect_dropbox() {
        v.push(("Dropbox", p));
    }
    v
}

/// O aplicativo do Dropbox está instalado neste PC? (AURORA_DROPBOX_INSTALLED finge isso nos testes.)
fn dropbox_installed() -> bool {
    if std::env::var_os("AURORA_DATA").is_some() {
        return std::env::var_os("AURORA_DROPBOX_INSTALLED").is_some();
    }
    appdata().join("Dropbox").is_dir()
        || ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
            .iter()
            .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
            .any(|d| d.join("Dropbox/Client/Dropbox.exe").is_file())
}

/// O aplicativo do OneDrive está instalado neste PC? (AURORA_ONEDRIVE_INSTALLED finge isso nos testes.)
fn onedrive_installed() -> bool {
    if std::env::var_os("AURORA_DATA").is_some() {
        return std::env::var_os("AURORA_ONEDRIVE_INSTALLED").is_some();
    }
    std::env::var_os("LOCALAPPDATA")
        .map(|l| PathBuf::from(l).join("Microsoft/OneDrive/OneDrive.exe"))
        .is_some_and(|p| p.is_file())
}

/// Quais serviços estão instalados mas sem conta conectada (não há pasta sincronizada para usar).
pub fn login_needed_for(installed: &[(&'static str, bool)], found: &[&str]) -> Vec<&'static str> {
    installed
        .iter()
        .filter(|(n, inst)| *inst && !found.contains(n))
        .map(|(n, _)| *n)
        .collect()
}

/// Serviços instalados neste PC que ainda pedem login.
pub fn login_needed() -> Vec<&'static str> {
    let found: Vec<&str> = providers().iter().map(|(n, _)| *n).collect();
    login_needed_for(
        &[("OneDrive", onedrive_installed()), ("Dropbox", dropbox_installed())],
        &found,
    )
}

/// A pasta de nuvem que o Aurora usa quando você ainda não escolheu: a primeira encontrada.
pub fn detect_drive() -> Option<PathBuf> {
    providers().into_iter().next().map(|(_, p)| p)
}

/// O OneDrive e o Dropbox só enviam os arquivos se o programa deles estiver aberto. Se estiver fechado,
/// abre em segundo plano (sem janela).
pub fn ensure_sync_running(cloud: &Path) {
    // no Linux quem sincroniza a pasta é o serviço que o usuário já usa; não há o que abrir
    if cfg!(not(windows)) || std::env::var_os("AURORA_DATA").is_some() {
        return;
    }
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let env_dir = |v: &str| std::env::var_os(v).map(PathBuf::from);
    match provider_name(cloud) {
        "OneDrive" if !crate::winutil::process_running("OneDrive.exe") => {
            let exe = env_dir("LOCALAPPDATA")
                .map(|l| l.join("Microsoft/OneDrive/OneDrive.exe"))
                .filter(|p| p.is_file());
            if let Some(exe) = exe {
                let mut c = std::process::Command::new(exe);
                c.arg("/background");
                #[cfg(windows)]
                c.creation_flags(0x0800_0000);
                let _ = c.spawn();
            }
        }
        "Dropbox" if !crate::winutil::process_running("Dropbox.exe") => {
            let exe = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
                .iter()
                .filter_map(|v| env_dir(v))
                .map(|d| d.join("Dropbox/Client/Dropbox.exe"))
                .find(|p| p.is_file());
            if let Some(exe) = exe {
                let mut c = std::process::Command::new(exe);
                #[cfg(windows)]
                c.creation_flags(0x0800_0000);
                let _ = c.spawn();
            }
        }
        _ => {}
    }
}

/// Nome amigável da pasta de nuvem.
pub fn provider_name(p: &Path) -> &'static str {
    let l = p.to_string_lossy().to_lowercase();
    if l.contains("onedrive") {
        "OneDrive"
    } else if l.contains("dropbox") {
        "Dropbox"
    } else {
        "Pasta sincronizada"
    }
}

/// Pastas de saves de cada emulador: (rótulo, caminho).
pub fn save_dirs(emu: &str, exe: &Path) -> Vec<(String, PathBuf)> {
    save_dirs_all(emu, exe)
        .into_iter()
        .filter(|(_, p)| matches!(emu, "dolphin" | "duckstation") || p.parent().is_some_and(|x| x.exists()))
        .collect()
}

/// Todas as pastas de saves do emulador, existam ou não ainda (a restauração as cria: PC novo, emulador recém-instalado).
pub fn save_dirs_all(emu: &str, exe: &Path) -> Vec<(String, PathBuf)> {
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut v: Vec<(String, PathBuf)> = vec![];
    match emu {
        "pcsx2" => {
            let base = if dir.join("portable.ini").exists() {
                dir.clone()
            } else {
                docs().join("PCSX2")
            };
            v.push(("memcards".into(), base.join("memcards")));
        }
        "rpcs3" => v.push(("savedata".into(), dir.join("dev_hdd0/home/00000001/savedata"))),
        "ppsspp" => {
            let base = if dir.join("memstick").exists() {
                dir.join("memstick/PSP")
            } else {
                docs().join("PPSSPP/PSP")
            };
            v.push(("SAVEDATA".into(), base.join("SAVEDATA")));
        }
        "eden" | "yuzu" | "suyu" | "citron" | "sudachi" => {
            let a = appdata().join(emu).join("nand/user/save");
            let p = dir.join("user/nand/user/save");
            v.push(("save".into(), if p.exists() { p } else { a }));
        }
        "ryujinx" => {
            let p = dir.join("portable/bis/user/save");
            v.push((
                "save".into(),
                if p.exists() {
                    p
                } else {
                    appdata().join("Ryujinx/bis/user/save")
                },
            ));
        }
        "shadps4" => {
            let p = dir.join("user/savedata");
            v.push((
                "savedata".into(),
                if p.exists() {
                    p
                } else {
                    appdata().join("shadPS4/savedata")
                },
            ));
        }
        "xenia" => v.push(("content".into(), dir.join("content"))),
        // o Project64 guarda saves e estados de todos os jogos ao lado do .exe
        "project64" => {
            v.push(("Save".into(), dir.join("Save")));
            v.push(("MemPaks".into(), dir.join("MemPaks")));
        }
        // o Mesen (modo portátil) guarda tudo ao lado do .exe: saves e savestates de todos os jogos
        "mesen" => {
            v.push(("Saves".into(), dir.join("Saves")));
            v.push(("SaveStates".into(), dir.join("SaveStates")));
        }
        // o BlastEm guarda save e savestate de cada jogo em %LOCALAPPDATA%\blastem\<jogo>
        "blastem" => v.push(("blastem".into(), crate::blastem::data_dir())),
        "vita3k" => v.push((
            "savedata".into(),
            crate::vita::pref_dir(exe).join("ux0/user/00/savedata"),
        )),
        "dolphin" => {
            if let Some(u) = crate::dolphin::user_dir(exe) {
                v.push(("GC".into(), u.join("GC")));
                v.push(("Wii-title".into(), u.join("Wii").join("title")));
            }
        }
        "duckstation" => {
            if let Some(d) = crate::duck::data_dir(exe) {
                v.push(("memcards".into(), d.join("memcards")));
            }
        }
        _ => {}
    }
    v
}

fn mtime(p: &Path) -> SystemTime {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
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
    /// Arquivo do jogo (o mGBA guarda o save ao lado dele, como "Jogo.sav").
    pub rom: Option<PathBuf>,
}

fn safe(n: &str) -> String {
    let s: String = n
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() {
        "Sem nome".into()
    } else {
        s
    }
}

fn game_root(cloud: &Path, g: &GameRef) -> PathBuf {
    cloud
        .join("Aurora")
        .join("Saves")
        .join(safe(&g.system))
        .join(safe(&g.title))
}

/// Só RPCS3 e PPSSPP guardam os saves em pastas/arquivos nomeados pelo código do jogo.
fn filter_for<'a>(emu: &str, label: &str, code: Option<&'a str>) -> Option<&'a str> {
    match (emu, label) {
        ("rpcs3", "savedata") | ("ppsspp", _) | ("vita3k", "savedata") => code,
        _ => None,
    }
}

/// Pasta de um item de save: por jogo quando dá para separar pelo código; senão compartilhada do console (uma cópia só).
fn dest(cloud: &Path, emu: &str, label: &str, g: &GameRef) -> PathBuf {
    if filter_for(emu, label, g.code.as_deref()).is_some() {
        game_root(cloud, g).join(emu).join(label)
    } else {
        cloud
            .join("Aurora")
            .join("Saves")
            .join(safe(&g.system))
            .join("_Compartilhado")
            .join(emu)
            .join(label)
    }
}

/// Envia os saves do jogo para a nuvem e grava um manifesto legível.
pub fn backup(cloud: &Path, emu: &str, exe: &Path, g: &GameRef) -> usize {
    let root = game_root(cloud, g);
    let n: usize = save_dirs(emu, exe)
        .iter()
        .map(|(l, p)| mirror(p, &dest(cloud, emu, l, g), filter_for(emu, l, g.code.as_deref())))
        .sum::<usize>()
        + rom_saves(emu, g, mirror_file, &root.join(emu).join("ao-lado-do-jogo"), false);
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
    let n: usize = save_dirs_all(emu, exe)
        .iter()
        .map(|(l, p)| mirror(&dest(cloud, emu, l, g), p, filter_for(emu, l, g.code.as_deref())))
        .sum();
    n + rom_saves(
        emu,
        g,
        mirror_file,
        &game_root(cloud, g).join(emu).join("ao-lado-do-jogo"),
        true,
    )
}

/// Saves que o mGBA grava ao lado do jogo ("Jogo.sav", "Jogo.ss1"...). `up`: do jogo para a nuvem; senão da nuvem para o jogo.
fn rom_saves(emu: &str, g: &GameRef, copy: impl Fn(&Path, &Path) -> bool, cloud: &Path, restoring: bool) -> usize {
    let (true, Some(rom)) = (matches!(emu, "mgba" | "bsnes"), g.rom.as_ref()) else {
        return 0;
    };
    let (Some(dir), Some(stem)) = (rom.parent(), rom.file_stem().map(|s| s.to_string_lossy().to_string())) else {
        return 0;
    };
    let mut n = 0;
    let (from_dir, to_dir): (&Path, &Path) = if restoring { (cloud, dir) } else { (dir, cloud) };
    let Ok(rd) = std::fs::read_dir(from_dir) else { return 0 };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let ext = Path::new(&name)
            .extension()
            .map(|x| x.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        // mGBA: Jogo.sav e Jogo.ss1…; bsnes: Jogo.srm (bateria), .rtc (relógio) e os savestates (.bsz/.bst/.bsa)
        let kind = if emu == "bsnes" {
            matches!(ext.as_str(), "srm" | "rtc" | "bsz" | "bst" | "bsa")
        } else {
            ext == "sav" || ext.starts_with("ss")
        };
        let is_save = name.starts_with(&format!("{stem}.")) && kind;
        if is_save && copy(&e.path(), &to_dir.join(&name)) {
            n += 1;
        }
    }
    n
}

/// Copia um arquivo só se for mais novo que o destino (ou se o destino não existe).
fn mirror_file(from: &Path, to: &Path) -> bool {
    if to.exists() && mtime(from) <= mtime(to) {
        return false;
    }
    if let Some(p) = to.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::copy(from, to).is_ok()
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
        let Ok(games) = std::fs::read_dir(s.path()) else {
            continue;
        };
        for g in games.flatten().filter(|e| e.path().is_dir()) {
            let Ok(t) = std::fs::read_to_string(g.path().join("aurora.json")) else {
                continue;
            };
            let (Some(emu), title) = (json_field(&t, "emulador"), json_field(&t, "jogo")) else {
                continue;
            };
            let code = json_field(&t, "codigo").filter(|c| !c.is_empty());
            v.push((
                GameRef {
                    system: s.file_name().to_string_lossy().to_string(),
                    title: title.unwrap_or_else(|| g.file_name().to_string_lossy().to_string()),
                    code,
                    rom: None,
                },
                emu,
            ));
        }
    }
    v
}

/// Onde ficam os saves: uma pasta sincronizada (OneDrive ou Dropbox).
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

    /// Envia o save real do Dolphin do Simpsons (AURORA_CLOUD = pasta do OneDrive, AURORA_DOLPHIN = Dolphin.exe).
    #[test]
    #[ignore]
    fn real_dolphin_backup() {
        let cloud = PathBuf::from(std::env::var("AURORA_CLOUD").unwrap());
        let exe = PathBuf::from(std::env::var("AURORA_DOLPHIN").unwrap());
        let g = GameRef {
            system: "GameCube".into(),
            title: "Simpsons, The - Hit & Run".into(),
            code: None,
            rom: None,
        };
        println!("copiados: {}", backup(&cloud, "dolphin", &exe, &g));
    }

    #[test]
    fn dolphin_and_duckstation_roundtrip() {
        let t = std::env::temp_dir().join(format!("aurora-cloud-dd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let exe = t.join("dolphin").join("Dolphin.exe");
        let card = t.join("dolphin/User/GC/USA/Card A");
        std::fs::create_dir_all(&card).unwrap();
        std::fs::write(t.join("dolphin/portable.txt"), b"").unwrap();
        std::fs::write(card.join("save.gci"), b"gc").unwrap();
        let drive = t.join("OneDrive");
        let g = GameRef {
            system: "GameCube".into(),
            title: "Jogo".into(),
            code: None,
            rom: None,
        };
        assert_eq!(backup(&drive, "dolphin", &exe, &g), 1);
        assert!(drive
            .join("Aurora/Saves/GameCube/_Compartilhado/dolphin/GC/USA/Card A/save.gci")
            .exists());
        std::fs::remove_dir_all(t.join("dolphin/User")).unwrap();
        assert_eq!(restore(&drive, "dolphin", &exe, &g), 1);
        assert_eq!(std::fs::read(card.join("save.gci")).unwrap(), b"gc");
        let _ = std::fs::remove_dir_all(&t);
    }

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
        let drive = t.join("OneDrive");
        std::fs::create_dir_all(&drive).unwrap();
        let exe = emu.join("rpcs3.exe");
        let g = GameRef {
            system: "PlayStation 3".into(),
            title: "BLEACH: Soul Resurreccion".into(),
            code: Some("BLUS30769".into()),
            rom: None,
        };
        assert_eq!(backup(&drive, "rpcs3", &exe, &g), 1, "só o save do jogo");
        let man = drive.join("Aurora/Saves/PlayStation 3/BLEACH_ Soul Resurreccion/aurora.json");
        println!("{}", std::fs::read_to_string(&man).unwrap());
        std::fs::create_dir_all(t.join("pcsx2/memcards")).unwrap();
        std::fs::write(t.join("pcsx2/memcards/Mcd001.ps2"), b"mc").unwrap();
        let g2 = GameRef {
            system: "PlayStation 2".into(),
            title: "GTA SA".into(),
            code: None,
            rom: None,
        };
        let g3 = GameRef {
            system: "PlayStation 2".into(),
            title: "God of War".into(),
            code: None,
            rom: None,
        };
        let pexe = t.join("pcsx2/pcsx2-qt.exe");
        std::fs::write(t.join("pcsx2/portable.ini"), b"").unwrap();
        assert_eq!(backup(&drive, "pcsx2", &pexe, &g2), 1);
        assert_eq!(
            backup(&drive, "pcsx2", &pexe, &g3),
            0,
            "cartão compartilhado enviado só uma vez"
        );
        assert!(drive
            .join("Aurora/Saves/PlayStation 2/_Compartilhado/pcsx2/memcards/Mcd001.ps2")
            .exists());
        assert_eq!(list_cloud(&drive).len(), 3);
        let l: Vec<_> = list_cloud(&drive)
            .into_iter()
            .filter(|(g, _)| g.title.starts_with("BLEACH"))
            .collect();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0.title, "BLEACH: Soul Resurreccion");
        assert_eq!(l[0].0.code.as_deref(), Some("BLUS30769"));
        std::fs::remove_dir_all(sd.join("BLUS30769-AUTO")).unwrap();
        assert_eq!(restore(&drive, "rpcs3", &exe, &l[0].0), 1);
        assert_eq!(std::fs::read(sd.join("BLUS30769-AUTO/DATA.BIN")).unwrap(), b"bleach");
        let _ = std::fs::remove_dir_all(&t);
    }

    fn tmp(name: &str) -> PathBuf {
        let t = std::env::temp_dir().join(format!("aurora-cloud-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        t
    }

    fn write(p: &Path, c: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, c).unwrap();
    }

    /// Joga, envia para a nuvem, APAGA tudo do emulador (PC novo / limpeza) e restaura: o save tem de voltar idêntico.
    fn survives_a_fresh_install(emu: &str, exe: &Path, saves: &[(PathBuf, &[u8])], g: &GameRef) {
        let t = exe.parent().unwrap().parent().unwrap().join("OneDrive");
        for (p, c) in saves {
            write(p, c);
        }
        assert!(backup(&t, emu, exe, g) >= saves.len(), "{emu}: backup não enviou tudo");
        for (p, _) in saves {
            assert!(
                cloud_has(&t, p.file_name().unwrap().to_str().unwrap()),
                "{emu}: {p:?} não chegou na nuvem"
            );
            std::fs::remove_file(p).unwrap();
        }
        // pastas do emulador recém-instalado: nem as de saves existem mais
        for (l, d) in save_dirs_all(emu, exe) {
            let _ = l;
            let _ = std::fs::remove_dir_all(&d);
        }
        assert!(
            restore(&t, emu, exe, g) >= saves.len(),
            "{emu}: restauração não trouxe tudo"
        );
        for (p, c) in saves {
            assert_eq!(&std::fs::read(p).unwrap(), c, "{emu}: {p:?} voltou diferente");
        }
    }

    fn cloud_has(root: &Path, file: &str) -> bool {
        walkdir::WalkDir::new(root)
            .into_iter()
            .flatten()
            .any(|e| e.file_name().to_string_lossy() == file)
    }

    #[test]
    fn rpcs3_save_comes_back_on_a_fresh_install() {
        let t = tmp("rpcs3");
        let exe = t.join("rpcs3/rpcs3.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let sd = t.join("rpcs3/dev_hdd0/home/00000001/savedata/BLUS30769-AUTO/DATA.BIN");
        let g = GameRef {
            system: "PlayStation 3".into(),
            title: "Bleach".into(),
            code: Some("BLUS30769".into()),
            rom: None,
        };
        survives_a_fresh_install("rpcs3", &exe, &[(sd, b"ps3")], &g);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn xbox360_dantes_inferno_style_save_comes_back() {
        let t = tmp("xenia");
        let exe = t.join("xenia/xenia_canary.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let sv = t.join("xenia/content/E000000000000000/454109E9/00000001/SaveGame.dat");
        let g = GameRef {
            system: "Xbox 360".into(),
            title: "Dante's Inferno".into(),
            code: None,
            rom: None,
        };
        survives_a_fresh_install("xenia", &exe, &[(sv, b"dante")], &g);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn vita_save_is_per_game_and_comes_back() {
        let t = tmp("vita");
        let exe = t.join("vita3k/Vita3K.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let a = t.join("vita3k/dados/ux0/user/00/savedata/PCSA00011/sce_sys/sdslot.dat");
        let other = t.join("vita3k/dados/ux0/user/00/savedata/PCSB00000/data.bin");
        write(&other, b"outro jogo");
        let g = GameRef {
            system: "PlayStation Vita".into(),
            title: "Gravity Rush".into(),
            code: Some("PCSA00011".into()),
            rom: None,
        };
        survives_a_fresh_install("vita3k", &exe, &[(a, b"gravity")], &g);
        assert!(
            !cloud_has(&t.join("OneDrive"), "data.bin"),
            "o save de outro jogo não pode ir junto"
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn gba_sav_next_to_the_rom_comes_back_and_other_games_are_left_alone() {
        let t = tmp("mgba");
        let exe = t.join("mgba/mGBA.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let rom = t.join("GBA/Super Mario Advance 2.gba");
        write(&rom, b"rom");
        write(&t.join("GBA/Outro Jogo.sav"), b"outro");
        let sav = t.join("GBA/Super Mario Advance 2.sav");
        let g = GameRef {
            system: "Game Boy Advance".into(),
            title: "Super Mario Advance 2".into(),
            code: None,
            rom: Some(rom),
        };
        survives_a_fresh_install("mgba", &exe, &[(sav, b"mario")], &g);
        assert!(!cloud_has(&t.join("OneDrive"), "Outro Jogo.sav"));
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn snes_srm_and_states_next_to_the_rom_come_back_and_other_games_are_left_alone() {
        let t = tmp("bsnes");
        let exe = t.join("bsnes/bsnes.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let rom = t.join("SNES/Super Metroid.sfc");
        write(&rom, b"rom");
        write(&t.join("SNES/Outro Jogo.srm"), b"outro");
        let srm = t.join("SNES/Super Metroid.srm");
        let state = t.join("SNES/Super Metroid.bsz");
        let g = GameRef {
            system: "Super Nintendo".into(),
            title: "Super Metroid".into(),
            code: None,
            rom: Some(rom),
        };
        survives_a_fresh_install("bsnes", &exe, &[(srm, b"metroid"), (state, b"estado")], &g);
        assert!(!cloud_has(&t.join("OneDrive"), "Outro Jogo.srm"));
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn nes_saves_and_states_live_next_to_the_mesen_exe_and_survive_a_reinstall() {
        let t = tmp("mesen");
        let exe = t.join("mesen/Mesen.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let g = GameRef {
            system: "Nintendinho (NES)".into(),
            title: "Zelda".into(),
            code: None,
            rom: None,
        };
        let sav = t.join("mesen/Saves/Zelda.sav");
        let st = t.join("mesen/SaveStates/Zelda_1.mss");
        survives_a_fresh_install("mesen", &exe, &[(sav, b"zelda"), (st, b"estado")], &g);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn mega_drive_saves_of_every_game_live_in_the_blastem_data_folder() {
        let t = tmp("blastem");
        let exe = t.join("blastem/blastem.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let dirs = save_dirs_all("blastem", &exe);
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].1.ends_with("blastem"), "{:?}", dirs[0].1);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn a_newer_local_save_is_never_overwritten_by_an_older_cloud_copy() {
        let t = tmp("newer");
        let exe = t.join("rpcs3/rpcs3.exe");
        let f = t.join("rpcs3/dev_hdd0/home/00000001/savedata/BLUS30769-AUTO/DATA.BIN");
        let g = GameRef {
            system: "PlayStation 3".into(),
            title: "Bleach".into(),
            code: Some("BLUS30769".into()),
            rom: None,
        };
        write(&f, b"velho");
        backup(&t.join("OneDrive"), "rpcs3", &exe, &g);
        std::thread::sleep(std::time::Duration::from_millis(1200));
        write(&f, b"novo e maior");
        assert_eq!(
            restore(&t.join("OneDrive"), "rpcs3", &exe, &g),
            0,
            "restaurar não pode sobrescrever o save mais novo"
        );
        assert_eq!(std::fs::read(&f).unwrap(), b"novo e maior");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn backup_and_restore_never_delete_anything() {
        let t = tmp("nodelete");
        let exe = t.join("rpcs3/rpcs3.exe");
        let sd = t.join("rpcs3/dev_hdd0/home/00000001/savedata");
        let g = GameRef {
            system: "PlayStation 3".into(),
            title: "Bleach".into(),
            code: Some("BLUS30769".into()),
            rom: None,
        };
        write(&sd.join("BLUS30769-AUTO/DATA.BIN"), b"a");
        let cloud = t.join("OneDrive");
        write(&cloud.join("Aurora/Saves/PlayStation 3/Outro/importante.bin"), b"nuvem");
        backup(&cloud, "rpcs3", &exe, &g);
        std::fs::remove_dir_all(&sd).unwrap();
        restore(&cloud, "rpcs3", &exe, &g);
        assert!(
            cloud.join("Aurora/Saves/PlayStation 3/Outro/importante.bin").exists(),
            "a nuvem nunca perde arquivos"
        );
        assert!(sd.join("BLUS30769-AUTO/DATA.BIN").exists());
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn an_isolated_instance_never_touches_the_real_cloud() {
        std::env::set_var("AURORA_DATA", "x");
        assert!(detect_drive().is_none());
        std::env::remove_var("AURORA_DATA");
    }

    #[test]
    fn dropbox_folder_comes_from_its_info_json_personal_first() {
        let t = std::env::temp_dir().join(format!("aurora-dbx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (pessoal, trabalho) = (t.join("Dropbox"), t.join("Dropbox (Trabalho)"));
        std::fs::create_dir_all(&pessoal).unwrap();
        std::fs::create_dir_all(&trabalho).unwrap();
        let info = t.join("info.json");
        let json =
            |p: &Path, b: &Path| serde_json::json!({"personal": {"path": p}, "business": {"path": b}}).to_string();
        std::fs::write(&info, json(&pessoal, &trabalho)).unwrap();
        assert_eq!(dropbox_from_info(&[info.clone()]), Some(pessoal.clone()));
        // sem a pasta pessoal no disco, vale a de trabalho
        std::fs::write(&info, json(&t.join("sumiu"), &trabalho)).unwrap();
        assert_eq!(dropbox_from_info(&[info.clone()]), Some(trabalho));
        // arquivo ausente ou quebrado: nada (e nada de pânico)
        std::fs::write(&info, "{ quebrado").unwrap();
        assert_eq!(dropbox_from_info(&[info, t.join("nao-existe.json")]), None);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn the_cloud_service_is_named_from_its_folder() {
        assert_eq!(provider_name(Path::new("C:/Users/x/Dropbox")), "Dropbox");
        assert_eq!(provider_name(Path::new("C:/Users/x/OneDrive")), "OneDrive");
        assert_eq!(provider_name(Path::new("D:/Meus Saves")), "Pasta sincronizada");
    }

    #[test]
    fn an_installed_service_without_a_folder_asks_for_login() {
        let inst = [("OneDrive", true), ("Dropbox", true)];
        assert_eq!(login_needed_for(&inst, &["OneDrive"]), ["Dropbox"]);
        assert_eq!(login_needed_for(&inst, &[]), ["OneDrive", "Dropbox"]);
        assert!(login_needed_for(&inst, &["OneDrive", "Dropbox"]).is_empty());
        // não instalado não pede login: simplesmente não existe
        assert!(login_needed_for(&[("Dropbox", false)], &[]).is_empty());
    }
}
