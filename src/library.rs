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
    /// Exceção: o usuário desligou a sincronização de saves deste jogo (o padrão é sincronizar tudo).
    #[serde(default)]
    pub cloud_off: bool,
}

impl Game {
    pub fn cloud_on(&self) -> bool {
        !self.cloud_off
    }
    pub fn sys(&self) -> &'static System {
        systems::by_id(&self.system).unwrap_or(&systems::SYSTEMS[0])
    }
    /// Arquivo passado ao emulador.
    pub fn launch_path(&self) -> PathBuf {
        // o KytyPS5 recebe a pasta do jogo; o shadPS4, o eboot.bin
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
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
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
    if s.is_empty() {
        stem.to_string()
    } else {
        s
    }
}

/// Lê o TITLE de um arquivo PARAM.SFO (PS3/PS4/PSP).
pub fn read_sfo_title(path: &Path) -> Option<String> {
    sfo_title_bytes(&std::fs::read(path).ok()?)
}

fn sfo_title_bytes(d: &[u8]) -> Option<String> {
    sfo_get(d, "TITLE")
}

pub(crate) fn sfo_get(d: &[u8], key: &str) -> Option<String> {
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
        if &d[koff..kend] == key.as_bytes() && doff + len <= d.len() {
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
    if matches!(ext, "md" | "gen" | "smd") && !is_megadrive_rom(path) {
        return None;
    }
    if ext == "wad" && !is_wii_wad(path) {
        return None;
    }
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

pub(crate) const SKIP_DIRS: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "dev_hdd0",
    "dev_flash",
    "dev_flash2",
    "dev_hdd1",
    "shaders",
    "cache",
    "savestates",
    "saves",
    "screenshots",
    "sdmc",
    "nand",
    "textures",
    "memcards",
    "covers",
    "node_modules",
    ".git",
    "windows",
    "appdata",
    "steamapps",
    "steamlibrary",
    "steam",
    "epic games",
    "gog games",
    "windowsapps",
    "program files",
    "program files (x86)",
    "bios",
    "emulador",
    "emuladores",
    "emulator",
    "emulators",
    "update",
    "updates",
    "dlc",
    "mods",
    "mod",
    "romfs",
    "exefs",
    "rpcs3",
    "vita3k",
    "patch",
    "addcont",
    "eden",
    "yuzu",
    "ryujinx",
    "ppsspp",
    "pcsx2",
    "xenia",
    "shadps4",
    "extracted",
    "dump",
    "dumps",
];

fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
            .unwrap_or(false)
    })
}

/// Detecta jogo de PS3/PS4 em formato de pasta.
fn folder_game(dir: &Path) -> Option<(&'static str, String, Option<PathBuf>)> {
    // PS Vita extraído: mesma estrutura do PS4, mas o código do jogo é PCSxnnnnn (ou está numa pasta do Vita)
    if find_ci(dir, "eboot.bin").is_some() && find_ci(dir, "sce_sys").is_some() {
        if let Some(m) = crate::vita::read(dir) {
            let in_vita = systems::hint_from_path(&dir.join("eboot.bin")).is_some_and(|s| s.id == "psvita");
            if m.title_id.starts_with("PCS") || in_vita {
                return Some((
                    "psvita",
                    m.title.unwrap_or_default(),
                    find_ci(&dir.join("sce_sys"), "icon0.png"),
                ));
            }
        }
    }
    if let Some(ps3) = find_ci(dir, "PS3_GAME") {
        let title = find_ci(&ps3, "PARAM.SFO").and_then(|p| read_sfo_title(&p));
        return Some(("ps3", title.unwrap_or_default(), find_ci(&ps3, "ICON0.PNG")));
    }
    if find_ci(dir, "eboot.bin").is_some() {
        if let Some(sce) = find_ci(dir, "sce_sys") {
            let title = find_ci(&sce, "param.sfo").and_then(|p| read_sfo_title(&p));
            // PS5 e PS4 têm a mesma estrutura; o código do jogo (PPSAnnnnn x CUSAnnnnn) ou a pasta decide
            let ps5 = crate::vita::read(dir).is_some_and(|m| m.title_id.starts_with("PPSA"))
                || systems::hint_from_path(&dir.join("eboot.bin")).is_some_and(|s| s.id == "ps5");
            return Some((
                if ps5 { "ps5" } else { "ps4" },
                title.unwrap_or_default(),
                find_ci(&sce, "icon0.png"),
            ));
        }
    }
    if find_ci(dir, "USRDIR").is_some() {
        if let Some(sfo) = find_ci(dir, "PARAM.SFO") {
            return Some((
                "ps3",
                read_sfo_title(&sfo).unwrap_or_default(),
                find_ci(dir, "ICON0.PNG"),
            ));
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
        let mut g = Game {
            id: id.clone(),
            path,
            title,
            system: sys.to_string(),
            local_cover: cover,
            favorite: false,
            last_played: 0,
            play_secs: 0,
            gfx: None,
            sys_locked: false,
            hidden: false,
            cloud_off: false,
        };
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
    crate::archives::extract_all(dirs);
    for root in dirs {
        let mut it = WalkDir::new(root).max_depth(7).follow_links(false).into_iter();
        while let Some(Ok(e)) = it.next() {
            let path = e.path().to_path_buf();
            if e.file_type().is_dir() {
                if e.depth() > 0 {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    if SKIP_DIRS.contains(&n.as_str()) || n.ends_with(".aurora-tmp") {
                        it.skip_current_dir();
                        continue;
                    }
                    if let Some((sys, title, cover)) = folder_game(&path) {
                        let title = if title.is_empty() {
                            clean_title(&e.file_name().to_string_lossy())
                        } else {
                            title
                        };
                        push(path, sys, title, cover);
                        it.skip_current_dir();
                    }
                }
                continue;
            }
            let ext = path
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            // PS Vita: .vpk em qualquer lugar; .zip só dentro de uma pasta do Vita
            if ext == "vpk" || (ext == "zip" && systems::hint_from_path(&path).is_some_and(|s| s.id == "psvita")) {
                if let Some(m) = crate::vita::read(&path) {
                    let stem = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let cover = m.icon.as_ref().and_then(|b| save_icon(&game_id(&path), b));
                    push(path, "psvita", m.title.unwrap_or_else(|| clean_title(&stem)), cover);
                }
                continue;
            }
            if let Some(sys) = pick_system(&path, &ext) {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                if sys.id == "switch" && is_switch_extra(&stem) {
                    continue;
                }
                let title = clean_title(&stem);
                // nomes aleatórios (sem espaços e muito longos) não são jogos
                if !title.contains(' ') && title.chars().count() >= 24 {
                    continue;
                }
                let (mut title, mut cover) = (title, None);
                if ext == "iso" && (sys.id == "ps3" || sys.id == "psp") {
                    let (t, c) = iso_meta(&path, sys.id, &game_id(&path));
                    if let Some(t) = t {
                        title = t;
                    }
                    cover = c;
                }
                push(path, sys.id, title, cover);
            }
        }
    }
    let mut v: Vec<Game> = out.into_values().collect();
    dedupe_vita(&mut v);
    v.sort_by_key(|a| a.title.to_lowercase());
    v
}

/// O mesmo jogo do Vita em mais de um arquivo (pasta + .vpk + .zip) aparece uma vez só:
/// vale a pasta extraída, depois o .vpk, depois o .zip. Favorito, histórico e horas passam para o que ficou.
pub(crate) fn dedupe_vita(games: &mut Vec<Game>) {
    let rank = |g: &Game| -> u8 {
        if g.path.is_dir() {
            0
        } else if g.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
            1
        } else {
            2
        }
    };
    let mut best: HashMap<String, usize> = HashMap::new();
    for (i, g) in games.iter().enumerate() {
        if g.system != "psvita" {
            continue;
        }
        let key = g.title.trim().to_lowercase();
        match best.get(&key) {
            Some(&b) if (rank(&games[b]), games[b].path.as_os_str()) <= (rank(g), g.path.as_os_str()) => {}
            _ => {
                best.insert(key, i);
            }
        }
    }
    let mut drop = vec![];
    let mut merged: Vec<(usize, bool, u64, u64, bool)> = vec![];
    for (i, g) in games.iter().enumerate() {
        if g.system != "psvita" {
            continue;
        }
        let w = best[&g.title.trim().to_lowercase()];
        if w != i {
            drop.push(i);
            merged.push((w, g.favorite, g.last_played, g.play_secs, g.hidden));
        }
    }
    for (w, fav, last, secs, hidden) in merged {
        let g = &mut games[w];
        g.favorite |= fav;
        g.last_played = g.last_played.max(last);
        g.play_secs = g.play_secs.max(secs);
        g.hidden &= hidden; // só fica escondido se todas as cópias estavam
    }
    let mut i = 0;
    games.retain(|_| {
        i += 1;
        !drop.contains(&(i - 1))
    });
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
    #[cfg(not(windows))]
    bases.extend(mounted_drives());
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

/// ROMs de Mega Drive têm "SEGA" no cabeçalho (0x100). Evita confundir README.md com jogo.
fn is_megadrive_rom(p: &Path) -> bool {
    let Ok(mut f) = File::open(p) else { return false };
    let Ok(m) = f.metadata() else { return false };
    if m.len() < 0x200 || m.len() > 64 * 1024 * 1024 {
        return false;
    }
    let mut b = [0u8; 4];
    // formato .smd tem 512 bytes de cabeçalho extra e embaralha os dados: aceitamos só se achar "SEGA".
    for off in [0x100u64, 0x100 + 512] {
        if f.seek(SeekFrom::Start(off)).is_ok() && f.read_exact(&mut b).is_ok() && &b == b"SEGA" {
            return true;
        }
    }
    false
}

fn iso_dir_find(f: &mut File, extent: u64, size: usize, name: &str) -> Option<(u64, usize, bool)> {
    let mut buf = vec![0u8; size.clamp(2048, 262_144)];
    f.seek(SeekFrom::Start(extent * 2048)).ok()?;
    let n = f.read(&mut buf).ok()?;
    let d = &buf[..n];
    let mut i = 0;
    while i < d.len() {
        let len = d[i] as usize;
        if len == 0 {
            i = (i / 2048 + 1) * 2048; // registros não cruzam setores
            continue;
        }
        if i + 34 > d.len() {
            break;
        }
        let ext = u32::from_le_bytes([d[i + 2], d[i + 3], d[i + 4], d[i + 5]]) as u64;
        let sz = u32::from_le_bytes([d[i + 10], d[i + 11], d[i + 12], d[i + 13]]) as usize;
        let is_dir = d[i + 25] & 2 != 0;
        let nl = d[i + 32] as usize;
        if i + 33 + nl <= d.len() {
            let raw = String::from_utf8_lossy(&d[i + 33..i + 33 + nl]).to_string();
            let nm = raw.split(';').next().unwrap_or("").to_string();
            if nm.eq_ignore_ascii_case(name) {
                return Some((ext, sz, is_dir));
            }
        }
        i += len;
    }
    None
}

/// Lê um arquivo de dentro de uma ISO 9660 (ex.: "PS3_GAME/ICON0.PNG").
pub fn iso_read(path: &Path, inner: &str, max: usize) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let mut pvd = [0u8; 2048];
    f.seek(SeekFrom::Start(0x8000)).ok()?;
    f.read_exact(&mut pvd).ok()?;
    if &pvd[1..6] != b"CD001" {
        return None;
    }
    let mut ext = u32::from_le_bytes([pvd[158], pvd[159], pvd[160], pvd[161]]) as u64;
    let mut size = u32::from_le_bytes([pvd[166], pvd[167], pvd[168], pvd[169]]) as usize;
    let parts: Vec<&str> = inner.split('/').collect();
    for (k, part) in parts.iter().enumerate() {
        let (e, sz, is_dir) = iso_dir_find(&mut f, ext, size, part)?;
        if k + 1 == parts.len() {
            if is_dir || sz > max {
                return None;
            }
            let mut out = vec![0u8; sz];
            f.seek(SeekFrom::Start(e * 2048)).ok()?;
            f.read_exact(&mut out).ok()?;
            return Some(out);
        }
        if !is_dir {
            return None;
        }
        ext = e;
        size = sz;
    }
    None
}

/// Título (PARAM.SFO) e ícone (ICON0.PNG) de uma ISO de PS3/PSP.
pub fn iso_meta(path: &Path, sys: &str, id: &str) -> (Option<String>, Option<PathBuf>) {
    let dir = if sys == "ps3" { "PS3_GAME" } else { "PSP_GAME" };
    let title = iso_read(path, &format!("{dir}/PARAM.SFO"), 1 << 20)
        .and_then(|b| sfo_title_bytes(&b))
        .map(|t| t.replace(['®', '™'], ""));
    let icon = iso_read(path, &format!("{dir}/ICON0.PNG"), 8 << 20).and_then(|b| save_icon(id, &b));
    (title, icon)
}

fn save_icon(id: &str, bytes: &[u8]) -> Option<PathBuf> {
    let d = crate::paths::data_dir().join("icons");
    std::fs::create_dir_all(&d).ok()?;
    let out = d.join(format!("{id}.png"));
    std::fs::write(&out, bytes).ok()?;
    Some(out)
}

/// WAD de Wii (canal/WiiWare) começa com tamanho 0x20 e tipo "Is", "ib" ou "Bk".
fn is_wii_wad(p: &Path) -> bool {
    let Ok(mut f) = File::open(p) else { return false };
    let mut b = [0u8; 8];
    f.read_exact(&mut b).is_ok() && b[0..4] == [0, 0, 0, 0x20] && matches!(&b[4..6], b"Is" | b"ib" | b"Bk")
}

/// Código do jogo (TITLE_ID do PS3, DISC_ID do PSP), usado para separar os saves de cada jogo.
pub fn game_code(g: &Game) -> Option<String> {
    if g.system == "psvita" {
        // jogo extraído: o código (PCSA00011) está no param.sfo da própria pasta
        let bytes = std::fs::read(g.path.join("sce_sys").join("param.sfo")).ok()?;
        return sfo_get(&bytes, "TITLE_ID")
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty());
    }
    let (dir, key) = match g.system.as_str() {
        "ps3" => ("PS3_GAME", "TITLE_ID"),
        "psp" => ("PSP_GAME", "DISC_ID"),
        _ => return None,
    };
    let bytes = if g.path.is_dir() {
        std::fs::read(g.path.join(dir).join("PARAM.SFO"))
            .or_else(|_| std::fs::read(g.path.join("PARAM.SFO")))
            .ok()
    } else {
        iso_read(&g.path, &format!("{dir}/PARAM.SFO"), 1 << 20)
    }?;
    sfo_get(&bytes, key)
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
}

/// Pen drives e HDs montados no Linux (o equivalente às letras de unidade do Windows).
#[cfg(not(windows))]
pub(crate) fn mounted_drives() -> Vec<PathBuf> {
    let children = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let mut out: Vec<PathBuf> = children("/mnt".into()).collect();
    for base in ["/media", "/run/media"] {
        // /media/<usuário>/<disco>
        out.extend(children(base.into()).flat_map(children));
    }
    out.retain(|p| p.is_dir());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_ps3_isos() {
        let Ok(rd) = std::fs::read_dir("D:\\PS3\\games") else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "iso") {
                let sniff = sniff_iso(&p);
                let icon = iso_read(&p, "PS3_GAME/ICON0.PNG", 8 << 20).map(|b| b.len());
                let title = iso_read(&p, "PS3_GAME/PARAM.SFO", 1 << 20).and_then(|b| sfo_title_bytes(&b));
                let code = iso_read(&p, "PS3_GAME/PARAM.SFO", 1 << 20).and_then(|b| sfo_get(&b, "TITLE_ID"));
                println!(
                    "{:?} sniff={:?} icon={:?} title={:?} code={:?}",
                    p.file_name().unwrap(),
                    sniff,
                    icon,
                    title,
                    code
                );
            }
        }
    }
}
