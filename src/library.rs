use crate::systems::{self, System};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub system: String,
    #[serde(default)]
    pub local_cover: Option<PathBuf>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub last_played: u64,
    #[serde(default)]
    pub play_secs: u64,
    /// Perfil gráfico próprio do jogo (None = usa o global).
    #[serde(default)]
    pub gfx: Option<crate::gfx::Gfx>,
    /// Sistema corrigido manualmente.
    #[serde(default)]
    pub sys_locked: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl Game {
    pub fn sys(&self) -> &'static System {
        systems::by_id(&self.system).unwrap_or(&systems::SYSTEMS[0])
    }
    /// Arquivo passado ao emulador.
    pub fn launch_path(&self) -> PathBuf {
        if self.system == "ps4" {
            let e = self.path.join("eboot.bin");
            if e.exists() {
                return e;
            }
        }
        self.path.clone()
    }
    /// Nome do arquivo/pasta sem extensão (usado no casamento de capas).
    pub fn stem(&self) -> String {
        self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }
}

pub fn game_id(path: &Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn load() -> Vec<Game> {
    std::fs::read_to_string(crate::paths::library_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(games: &[Game]) {
    if let Ok(s) = serde_json::to_string(games) {
        let _ = std::fs::write(crate::paths::library_file(), s);
    }
}

pub fn clean_title(stem: &str) -> String {
    let mut s = stem.replace('_', " ");
    for sep in [" (", " [", "(", "["] {
        if let Some(i) = s.find(sep) {
            if i > 0 {
                s.truncate(i);
            }
        }
    }
    let s = s.trim().trim_end_matches(['-', '.', ' ']).to_string();
    if s.is_empty() { stem.to_string() } else { s }
}

/// Lê o TITLE de um arquivo PARAM.SFO (PS3/PS4/PSP).
pub fn read_sfo_title(path: &Path) -> Option<String> {
    let d = std::fs::read(path).ok()?;
    if d.len() < 20 || &d[0..4] != b"\0PSF" {
        return None;
    }
    let u32le = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
    let u16le = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]) as usize;
    let (kt, dt, n) = (u32le(8), u32le(12), u32le(16));
    for i in 0..n {
        let e = 20 + i * 16;
        if e + 16 > d.len() {
            break;
        }
        let koff = kt + u16le(e);
        let len = u32le(e + 4);
        let doff = dt + u32le(e + 12);
        let kend = d[koff.min(d.len())..].iter().position(|&b| b == 0)? + koff;
        if &d[koff..kend] == b"TITLE" && doff + len <= d.len() {
            let raw = &d[doff..doff + len];
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let t = String::from_utf8_lossy(&raw[..end]).replace('\n', " ");
            let t = t.trim().to_string();
            return if t.is_empty() { None } else { Some(t) };
        }
    }
    None
}

/// Identifica a plataforma de uma imagem de disco lendo seu conteúdo.
fn sniff_iso(p: &Path) -> Option<&'static str> {
    let mut f = File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    let mut hdr = [0u8; 0x20];
    f.read_exact(&mut hdr).ok()?;
    if hdr[0x1c..0x20] == [0xC2, 0x33, 0x9F, 0x3D] {
        return Some("gc");
    }
    if hdr[0x18..0x1c] == [0x5D, 0x1C, 0x9E, 0xA3] {
        return Some("wii");
    }
    for off in [0x10000u64, 0xFD90000, 0x2090000, 0x18300000] {
        if off + 20 <= len {
            let mut m = [0u8; 20];
            if f.seek(SeekFrom::Start(off)).is_ok() && f.read_exact(&mut m).is_ok() && &m == b"MICROSOFT*XBOX*MEDIA" {
                return Some("x360");
            }
        }
    }
    let mut pvd = [0u8; 2048];
    f.seek(SeekFrom::Start(0x8000)).ok()?;
    f.read_exact(&mut pvd).ok()?;
    if &pvd[1..6] != b"CD001" {
        return None;
    }
    let lba = u32::from_le_bytes([pvd[158], pvd[159], pvd[160], pvd[161]]) as u64;
    let size = u32::from_le_bytes([pvd[166], pvd[167], pvd[168], pvd[169]]) as usize;
    let mut dir = vec![0u8; size.clamp(2048, 32768)];
    f.seek(SeekFrom::Start(lba * 2048)).ok()?;
    let n = f.read(&mut dir).ok()?;
    let dir = &dir[..n];
    let has = |needle: &[u8]| dir.windows(needle.len()).any(|w| w == needle);
    if has(b"PSP_GAME") {
        Some("psp")
    } else if has(b"PS3_GAME") || has(b"PS3_DISC.SFB") {
        Some("ps3")
    } else if has(b"SYSTEM.CNF") {
        Some(if len > 800 * 1024 * 1024 { "ps2" } else { "ps1" })
    } else {
        None
    }
}

fn pick_system(path: &Path, ext: &str) -> Option<&'static System> {
    let cands = systems::candidates(ext);
    match cands.len() {
        0 => return None,
        1 => return Some(cands[0]),
        _ => {}
    }
    if ext == "iso" {
        if let Some(id) = sniff_iso(path) {
            if cands.iter().any(|c| c.id == id) {
                return systems::by_id(id);
            }
        }
    }
    if let Some(h) = systems::hint_from_path(path) {
        if cands.iter().any(|c| c.id == h.id) {
            return Some(h);
        }
    }
    if ext == "wbfs" || ext == "wad" {
        return systems::by_id("wii");
    }
    cands.first().copied()
}

const SKIP_DIRS: &[&str] = &[
    "$recycle.bin", "system volume information", "dev_hdd0", "dev_flash", "dev_flash2", "dev_hdd1", "shaders", "cache",
    "savestates", "saves", "screenshots", "sdmc", "nand", "textures", "memcards", "covers", "node_modules", ".git",
    "windows", "appdata", "program files", "program files (x86)", "bios", "emulador", "emuladores", "emulator",
    "emulators", "update", "updates", "dlc", "mods", "mod", "romfs", "exefs", "rpcs3", "eden", "yuzu", "ryujinx", "ppsspp",
    "pcsx2", "xenia", "shadps4", "extracted", "dump", "dumps",
];

fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(name)).unwrap_or(false)
    })
}

/// Detecta jogo de PS3/PS4 em formato de pasta.
fn folder_game(dir: &Path) -> Option<(&'static str, String, Option<PathBuf>)> {
    if let Some(ps3) = find_ci(dir, "PS3_GAME") {
        let title = find_ci(&ps3, "PARAM.SFO").and_then(|p| read_sfo_title(&p));
        return Some(("ps3", title.unwrap_or_default(), find_ci(&ps3, "ICON0.PNG")));
    }
    if find_ci(dir, "eboot.bin").is_some() {
        if let Some(sce) = find_ci(dir, "sce_sys") {
            let title = find_ci(&sce, "param.sfo").and_then(|p| read_sfo_title(&p));
            return Some(("ps4", title.unwrap_or_default(), find_ci(&sce, "icon0.png")));
        }
    }
    if find_ci(dir, "USRDIR").is_some() {
        if let Some(sfo) = find_ci(dir, "PARAM.SFO") {
            return Some(("ps3", read_sfo_title(&sfo).unwrap_or_default(), find_ci(dir, "ICON0.PNG")));
        }
    }
    None
}

/// Varre as pastas de ROMs e devolve a biblioteca, preservando favoritos/histórico.
pub fn scan(dirs: &[PathBuf], previous: &[Game]) -> Vec<Game> {
    let prev: HashMap<&str, &Game> = previous.iter().map(|g| (g.id.as_str(), g)).collect();
    let mut out: HashMap<String, Game> = HashMap::new();
    let mut push = |path: PathBuf, sys: &str, title: String, cover: Option<PathBuf>| {
        let id = game_id(&path);
        let mut g = Game { id: id.clone(), path, title, system: sys.to_string(), local_cover: cover, favorite: false, last_played: 0, play_secs: 0, gfx: None, sys_locked: false, hidden: false };
        if let Some(p) = prev.get(id.as_str()) {
            g.favorite = p.favorite;
            g.last_played = p.last_played;
            g.play_secs = p.play_secs;
            g.gfx = p.gfx;
            g.hidden = p.hidden;
            if p.sys_locked {
                g.sys_locked = true;
                g.system = p.system.clone();
            }
        }
        out.insert(id, g);
    };
    for root in dirs {
        let mut it = WalkDir::new(root).max_depth(7).follow_links(false).into_iter();
        while let Some(Ok(e)) = it.next() {
            let path = e.path().to_path_buf();
            if e.file_type().is_dir() {
                if e.depth() > 0 {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    if SKIP_DIRS.contains(&n.as_str()) {
                        it.skip_current_dir();
                        continue;
                    }
                    if let Some((sys, title, cover)) = folder_game(&path) {
                        let title = if title.is_empty() { clean_title(&e.file_name().to_string_lossy()) } else { title };
                        push(path, sys, title, cover);
                        it.skip_current_dir();
                    }
                }
                continue;
            }
            let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if let Some(sys) = pick_system(&path, &ext) {
                let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if sys.id == "switch" && is_switch_extra(&stem) {
                    continue;
                }
                let title = clean_title(&stem);
                // nomes aleatórios (sem espaços e muito longos) não são jogos
                if !title.contains(' ') && title.chars().count() >= 24 {
                    continue;
                }
                push(path, sys.id, title, None);
            }
        }
    }
    let mut v: Vec<Game> = out.into_values().collect();
    v.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    v
}

/// Procura pastas de jogos comuns para a primeira execução.
pub fn guess_rom_dirs() -> Vec<PathBuf> {
    let names = ["roms", "rom", "games", "jogos", "isos", "iso", "emulation", "emulacao"];
    let mut bases: Vec<PathBuf> = vec![];
    if let Some(u) = directories::UserDirs::new() {
        let h = u.home_dir().to_path_buf();
        for s in ["", "Documents", "Desktop", "Downloads"] {
            bases.push(if s.is_empty() { h.clone() } else { h.join(s) });
        }
    }
    for l in b'C'..=b'Z' {
        let r = PathBuf::from(format!("{}:\\", l as char));
        if r.exists() {
            bases.push(r);
        }
    }
    let mut found = vec![];
    for b in bases {
        if let Ok(rd) = std::fs::read_dir(&b) {
            for e in rd.flatten() {
                if e.path().is_dir() && names.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()) {
                    found.push(e.path());
                }
            }
        }
    }
    found
}

/// Atualizações e DLCs de Switch (ID do título não termina em 000).
fn is_switch_extra(stem: &str) -> bool {
    let l = stem.to_lowercase();
    if l.contains("[upd]") || l.contains("[dlc]") || l.contains("(update)") || l.contains("(dlc)") {
        return true;
    }
    let b = l.as_bytes();
    let mut i = 0;
    while i + 18 <= b.len() {
        if b[i] == b'[' && b[i + 17] == b']' && b[i + 1..i + 17].iter().all(|c| c.is_ascii_hexdigit()) {
            return &l[i + 14..i + 17] != "000";
        }
        i += 1;
    }
    false
}
