//! Capas em 3D prontas (caixa com lombada, PNG transparente), baixadas só quando "Capas em 3D" está ligado.
//! Fontes públicas, por console:
//! - PS1 e PS2: `xlenore/psx-covers` e `xlenore/ps2-covers` (GitHub), pelo serial do jogo (SLUS-21306);
//! - GameCube e Wii: GameTDB (`cover3D`), pelo ID de 6 letras gravado no próprio jogo (GALE01);
//! - NES, SNES, Mega Drive, GBA, DS e Dreamcast: `Justme488/3-D-Box-Art` (GitHub), pelo nome do jogo.
//! - PSP, PS3, Vita, PS4/PS5, Switch e 3DS (e como segunda chance para os outros): VGS Covers
//!   (`HarshitMaan/vgs-covers-*`, GitHub), pelo título do jogo, a partir do manifesto de cada console.
//! Sem capa 3D para o jogo, a capa plana continua valendo.
use crate::covers::CoverEvent;
use crate::library::Game;
use crate::paths;
use crossbeam_channel::{unbounded, Sender};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Consoles que têm capa 3D pronta nas fontes acima.
pub fn supported(system: &str) -> bool {
    matches!(
        system,
        "ps1" | "ps2" | "gc" | "wii" | "nes" | "snes" | "megadrive" | "gba" | "nds" | "dc"
    ) || vgs_source(system).is_some()
        || system == "x360"
}

const VGS_OWNER: &str = "HarshitMaan";

/// Repositório e console do VGS Covers para cada console do Aurora.
fn vgs_source(system: &str) -> Option<(&'static str, &'static str)> {
    Some(match system {
        "psp" => ("vgs-covers-playstation-other", "psp"),
        "ps3" => ("vgs-covers-playstation-other", "ps3"),
        "psvita" => ("vgs-covers-playstation-other", "vita"),
        "ps4" => ("vgs-covers-playstation-other", "ps4"),
        "ps5" => ("vgs-covers-playstation-other", "ps5"),
        "switch" => ("vgs-covers-nintendo", "switch"),
        "wii" => ("vgs-covers-nintendo", "wii"),
        "nes" => ("vgs-covers-nintendo", "nes"),
        "snes" => ("vgs-covers-nintendo", "snes"),
        "3ds" => ("vgs-covers-nintendo-handheld", "3ds"),
        "nds" => ("vgs-covers-nintendo-handheld", "nds"),
        "gba" => ("vgs-covers-nintendo-handheld", "gba"),
        "megadrive" => ("vgs-covers-other", "genesis"),
        "dc" => ("vgs-covers-other", "dc"),
        "ps2" => ("vgs-covers-ps2", "ps2"),
        "ps1" => ("vgs-covers-ps1", "ps1"),
        _ => return None,
    })
}

/// Ângulo (radianos) da caixa selecionada: ela chega virando (de lado até de frente) e depois balança devagar.
/// `settle` vai de 0 a 1 desde que o jogo foi selecionado; `time` em segundos.
pub fn yaw_for(settle: f32, time: f32) -> f32 {
    let e = 1.0 - (1.0 - settle.clamp(0.0, 1.0)).powi(3); // desacelera ao chegar
    let intro = (1.0 - e) * -1.1;
    let sway = (time * 1.3).sin() * 0.17 * e;
    intro + sway
}

/// Colunas de uma caixa girada em perspectiva em torno do eixo vertical do centro: para cada coluna,
/// (u da textura, ponto de cima, ponto de baixo). Com `yaw` 0 é o próprio retângulo.
pub fn turn_columns(rect: egui::Rect, yaw: f32, n: usize) -> Vec<(f32, egui::Pos2, egui::Pos2)> {
    let (c, w, h) = (rect.center(), rect.width(), rect.height());
    let dist = w * 2.6; // distância da "câmera": quanto menor, mais forte a perspectiva
    (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let x = (u - 0.5) * w;
            let z = x * yaw.sin(); // o lado que se afasta fica menor
            let f = dist / (dist + z);
            let sx = c.x + x * yaw.cos() * f;
            (
                u,
                egui::Pos2::new(sx, c.y - h * 0.5 * f),
                egui::Pos2::new(sx, c.y + h * 0.5 * f),
            )
        })
        .collect()
}

/// Chave da textura/fila da capa 3D de um jogo.
pub fn key(id: &str) -> String {
    format!("{id}.3d2")
}

pub fn file(id: &str) -> PathBuf {
    paths::covers_dir().join(format!("{id}.3d2.png"))
}

/// Marca de que o jogo não tem capa 3D online (não insiste a cada abertura; vale por duas semanas).
pub fn missing_marker(id: &str) -> PathBuf {
    paths::covers_dir().join(format!("{id}.no3d2"))
}

pub fn recently_missing(id: &str) -> bool {
    std::fs::metadata(missing_marker(id))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|a| a < Duration::from_secs(14 * 86400))
}

/// "cdrom0:\SLUS_213.06;1" -> "SLUS-21306".
pub fn serial_from_system_cnf(text: &str) -> Option<String> {
    for line in text.lines() {
        let l = line.trim();
        let Some((k, v)) = l.split_once('=') else { continue };
        if !matches!(k.trim().to_ascii_uppercase().as_str(), "BOOT" | "BOOT2") {
            continue;
        }
        let name = v.trim().rsplit(['\\', '/', ':']).next()?;
        let name = name.split(';').next()?;
        let (prefix, num) = name.split_once(['_', '-'])?;
        let digits: String = num.chars().filter(|c| c.is_ascii_digit()).collect();
        if prefix.len() == 4 && prefix.chars().all(|c| c.is_ascii_alphabetic()) && digits.len() >= 4 {
            return Some(format!("{}-{digits}", prefix.to_ascii_uppercase()));
        }
    }
    None
}

/// Imagem de disco do PS1: o .cue aponta para o .bin (primeira linha FILE).
fn cue_bin(cue: &Path) -> Option<PathBuf> {
    let text = std::fs::read(cue).ok()?;
    let text = String::from_utf8_lossy(&text);
    let line = text
        .lines()
        .find(|l| l.trim_start().to_ascii_uppercase().starts_with("FILE"))?;
    let name = line.split('"').nth(1)?;
    Some(cue.parent().unwrap_or(Path::new(".")).join(name))
}

/// Lê um arquivo pequeno da raiz de uma imagem ISO 9660 em qualquer formato de setor:
/// 2048 bytes (ISO), 2352 modo 1 (dados a partir do byte 16) ou 2352 modo 2 (a partir do byte 24).
fn read_root_file(img: &Path, name: &str) -> Option<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(img).ok()?;
    for (sector, off) in [(2048u64, 0u64), (2352, 16), (2352, 24)] {
        let at = |lba: u64| lba * sector + off;
        let mut pvd = [0u8; 2048];
        if f.seek(SeekFrom::Start(at(16))).is_err() || f.read_exact(&mut pvd).is_err() || &pvd[1..6] != b"CD001" {
            continue;
        }
        let root = u32::from_le_bytes([pvd[158], pvd[159], pvd[160], pvd[161]]) as u64;
        let mut dir = [0u8; 2048];
        f.seek(SeekFrom::Start(at(root))).ok()?;
        f.read_exact(&mut dir).ok()?;
        let mut i = 0;
        while i + 34 <= dir.len() {
            let len = dir[i] as usize;
            if len == 0 {
                break;
            }
            let nl = dir[i + 32] as usize;
            if i + 33 + nl <= dir.len() {
                let raw = String::from_utf8_lossy(&dir[i + 33..i + 33 + nl]).to_string();
                if raw.split(';').next().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
                    let ext = u32::from_le_bytes([dir[i + 2], dir[i + 3], dir[i + 4], dir[i + 5]]) as u64;
                    let size = u32::from_le_bytes([dir[i + 10], dir[i + 11], dir[i + 12], dir[i + 13]]) as usize;
                    let mut out = vec![0u8; size.min(2048)];
                    f.seek(SeekFrom::Start(at(ext))).ok()?;
                    f.read_exact(&mut out).ok()?;
                    return Some(out);
                }
            }
            i += len;
        }
        return None;
    }
    None
}

/// Serial de um disco de PS1/PS2: .iso, .bin ou .cue (via SYSTEM.CNF). Formatos comprimidos (.chd) ficam sem serial.
pub fn disc_serial(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let img = if ext == "cue" {
        cue_bin(path)?
    } else {
        path.to_path_buf()
    };
    let cnf = read_root_file(&img, "SYSTEM.CNF")?;
    serial_from_system_cnf(&String::from_utf8_lossy(&cnf))
}

/// ID de 6 caracteres de um disco de GameCube/Wii (ISO/GCM direto, WBFS e WIA/RVZ).
pub fn gc_wii_id(path: &Path) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).ok()?;
    let offset = match &magic {
        b"WIA\x01" | b"RVZ\x01" => 0x58, // cópia do cabeçalho do disco dentro do arquivo (conferido em .rvz reais)
        b"WBFS" => 0x200,
        _ => 0,
    };
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut id = [0u8; 6];
    f.read_exact(&mut id).ok()?;
    valid_disc_id(&id)
}

fn valid_disc_id(b: &[u8; 6]) -> Option<String> {
    b.iter()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        .then(|| String::from_utf8_lossy(b).to_string())
}

/// Pastas de região do GameTDB, da mais provável para a menos (a 4ª letra do ID diz a região do disco).
pub fn gametdb_regions(id: &str) -> Vec<&'static str> {
    let own = match id.chars().nth(3) {
        Some('E') => "US",
        Some('J') => "JA",
        Some('K') => "KO",
        Some('D') => "DE",
        Some('F') => "FR",
        Some('S') => "ES",
        Some('I') => "IT",
        Some('H') => "NL",
        Some('U') => "AU",
        _ => "EN",
    };
    let mut v = vec![own];
    for r in ["US", "EN", "JA"] {
        if !v.contains(&r) {
            v.push(r);
        }
    }
    v
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .user_agent("Aurora-Launcher/1.0")
        .build()
}

enum Fetch {
    Got(Vec<u8>),
    Missing, // o servidor respondeu: não tem
    Offline, // sem rede / servidor fora do ar: tenta de novo depois
}

fn fetch_png(ag: &ureq::Agent, url: &str) -> Fetch {
    match ag.get(url).call() {
        Ok(r) => {
            let mut buf = vec![];
            if r.into_reader().take(12_000_000).read_to_end(&mut buf).is_err() {
                return Fetch::Offline;
            }
            if buf.len() > 800 && buf.starts_with(&[0x89, b'P', b'N', b'G']) {
                Fetch::Got(buf)
            } else {
                Fetch::Missing
            }
        }
        Err(ureq::Error::Status(404, _)) | Err(ureq::Error::Status(410, _)) => Fetch::Missing,
        Err(_) => Fetch::Offline,
    }
}

/// Guarda o PNG (com transparência) em tamanho de cartão. Escreve num arquivo temporário e renomeia.
/// Caixa 3D de verdade tem fundo transparente em volta; imagem toda opaca é capa plana com nome de "box3d"
/// (acontece em algumas fontes, ex.: God of War: Chains of Olympus no VGS) e não serve.
fn looks_3d(img: &image::DynamicImage) -> bool {
    let rgba = img.to_rgba8();
    let clear = rgba.pixels().filter(|p| p[3] < 16).count();
    clear * 100 >= rgba.pixels().len()
}

fn save_png(bytes: &[u8], id: &str) -> bool {
    let Ok(mut img) = image::load_from_memory(bytes) else {
        return false;
    };
    if !looks_3d(&img) {
        return false;
    }
    if img.width() > 560 || img.height() > 560 {
        img = img.thumbnail(560, 560);
    }
    let dest = file(id);
    let tmp = dest.with_extension("tmp");
    if img.save_with_format(&tmp, image::ImageFormat::Png).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    std::fs::rename(&tmp, &dest).is_ok()
}

const THUMBS_3D_REPO: &str = "Justme488/3-D-Box-Art";

fn thumb_cache(thumb: &str) -> PathBuf {
    paths::index_dir().join(format!("3d_{}.txt", thumb.replace([' ', '&'], "_")))
}

fn read_fresh_cache(p: &Path) -> Option<Vec<String>> {
    let fresh = std::fs::metadata(p)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()
        .is_some_and(|a| a < Duration::from_secs(30 * 86400));
    if !fresh {
        return None;
    }
    let names: Vec<String> = std::fs::read_to_string(p)
        .ok()?
        .lines()
        .map(|l| l.to_string())
        .collect();
    (!names.is_empty()).then_some(names)
}

/// Lista dos jogos que têm capa 3D no repositório, por console (uma consulta só traz todos; fica em cache por 30 dias).
fn name_list(ag: &ureq::Agent, thumb: &str) -> Option<Vec<String>> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = read_fresh_cache(&thumb_cache(thumb)) {
        return Some(n);
    }
    let url = format!("https://api.github.com/repos/{THUMBS_3D_REPO}/git/trees/master?recursive=1");
    let v = ag
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()?
        .into_json::<serde_json::Value>()
        .ok()?;
    let mut by_thumb: HashMap<String, Vec<String>> = HashMap::new();
    for t in v["tree"].as_array()? {
        let Some(p) = t["path"].as_str() else { continue };
        let mut parts = p.split('/');
        let (Some(folder), Some("Named_Boxarts"), Some(file), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if let Some(name) = file.strip_suffix(".png") {
            by_thumb.entry(folder.to_string()).or_default().push(name.to_string());
        }
    }
    for (folder, names) in &by_thumb {
        let _ = std::fs::write(thumb_cache(folder), names.join("\n"));
    }
    by_thumb.remove(thumb)
}

fn name_url(thumb: &str, name: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/{THUMBS_3D_REPO}/master/{}/Named_Boxarts/{}.png",
        crate::covers::pct(thumb),
        crate::covers::pct(name)
    )
}

/// Um jogo do manifesto do VGS: títulos (o principal e os alternativos) e as caixas 3D por região.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct VgsGame {
    pub t: Vec<String>,
    pub a: Vec<(String, String)>,
}

/// Lê o manifesto v2 do VGS e guarda só o que interessa (títulos e caminho da imagem 3D de cada região).
pub fn parse_vgs_manifest(text: &str) -> Vec<VgsGame> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return vec![];
    };
    let mut out = vec![];
    for g in v["games"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let mut titles: Vec<String> = vec![];
        if let Some(t) = g["title"].as_str() {
            titles.push(t.to_string());
        }
        for t in g["alt_titles"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            if let Some(t) = t.as_str() {
                titles.push(t.to_string());
            }
        }
        let mut arts = vec![];
        for r in g["releases"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let region = r["region"].as_str().unwrap_or("").to_string();
            for a in r["assets"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                if a["category"].as_str() == Some("box3d") {
                    if let Some(p) = a["renditions"]["web1000"]["path"].as_str() {
                        arts.push((region.clone(), p.to_string()));
                    }
                }
            }
        }
        if !titles.is_empty() && !arts.is_empty() {
            out.push(VgsGame { t: titles, a: arts });
        }
    }
    out
}

/// Região preferida primeiro: EUA, mundo, Europa e o resto.
fn vgs_region_rank(region: &str) -> u8 {
    match region {
        "ntsc-u" => 0,
        "world" => 1,
        "pal" => 2,
        _ => 3,
    }
}

type VgsList = Arc<Vec<VgsGame>>;

fn vgs_games(ag: &ureq::Agent, repo: &str, platform: &str) -> Option<VgsList> {
    static MEM: Mutex<Option<HashMap<String, VgsList>>> = Mutex::new(None);
    let mut mem = MEM.lock().unwrap_or_else(|e| e.into_inner());
    let mem = mem.get_or_insert_with(HashMap::new);
    let k = format!("{repo}/{platform}");
    if let Some(v) = mem.get(&k) {
        return Some(v.clone());
    }
    let cache = paths::index_dir().join(format!("vgs_{repo}_{platform}.json"));
    let fresh = std::fs::metadata(&cache)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|a| a < Duration::from_secs(30 * 86400));
    if fresh {
        if let Some(list) = std::fs::read_to_string(&cache)
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<VgsGame>>(&t).ok())
            .filter(|l| !l.is_empty())
        {
            let list = Arc::new(list);
            mem.insert(k, list.clone());
            return Some(list);
        }
    }
    let base = format!("https://raw.githubusercontent.com/{VGS_OWNER}/{repo}/main");
    let source: serde_json::Value = ag
        .get(&format!("{base}/vgs-source.json"))
        .call()
        .ok()?
        .into_json()
        .ok()?;
    let shard = source["shards"]
        .as_array()?
        .iter()
        .find(|s| s["platform"].as_str() == Some(platform))?["path"]
        .as_str()?
        .to_string();
    let text = ag.get(&format!("{base}/{shard}")).call().ok()?.into_string().ok()?;
    let list = parse_vgs_manifest(&text);
    if list.is_empty() {
        return None;
    }
    let _ = std::fs::write(&cache, serde_json::to_string(&list).unwrap_or_default());
    let list = Arc::new(list);
    mem.insert(k, list.clone());
    Some(list)
}

/// Xbox 360: a base do LaunchBox espelhada pelo xenia-manager (nome -> caixa 3D), pelo título do jogo.
fn by_launchbox(ag: &ureq::Agent, job: &Job) -> Result<bool, ()> {
    const BASE: &str = "https://raw.githubusercontent.com/xenia-manager/database/main/data/metadata/launchbox";
    let cache = paths::index_dir().join("lb_x360_search.json");
    let fresh = std::fs::metadata(&cache)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|a| a < Duration::from_secs(30 * 86400));
    let text = match std::fs::read_to_string(&cache).ok().filter(|_| fresh) {
        Some(t) => t,
        None => {
            let t = ag
                .get(&format!("{BASE}/search.json"))
                .call()
                .ok()
                .and_then(|r| r.into_string().ok())
                .ok_or(())?;
            let _ = std::fs::write(&cache, &t);
            t
        }
    };
    let list: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_default();
    let mut owner: HashMap<String, String> = HashMap::new();
    for e in &list {
        if let (Some(n), Some(id)) = (e["Name"].as_str(), e["DatabaseID"].as_str()) {
            owner.entry(n.to_string()).or_insert_with(|| id.to_string());
        }
    }
    let idx = crate::covers::build_index(owner.keys().cloned().collect());
    let Some(hit) = crate::covers::best_match(&[&job.title, &job.stem], &idx) else {
        return Ok(false);
    };
    let Some(id) = owner.get(&hit.name) else {
        return Ok(false);
    };
    let info: serde_json::Value = match ag.get(&format!("{BASE}/titles/{id}/info.json")).call() {
        Ok(r) => r.into_json().map_err(|_| ())?,
        Err(ureq::Error::Status(..)) => return Ok(false),
        Err(_) => return Err(()),
    };
    let mut arts: Vec<(u8, String)> = info["Artwork"]["Box"]["3D"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|a| {
            let url = a["URL"].as_str()?.replacen("http://", "https://", 1);
            let rank = match a["Region"].as_str().unwrap_or("") {
                "North America" => 0,
                "World" => 1,
                "Europe" => 2,
                _ => 3,
            };
            Some((rank, url))
        })
        .collect();
    arts.sort();
    let mut offline = false;
    for (_, url) in arts.into_iter().take(3) {
        match fetch_png(ag, &url) {
            Fetch::Got(b) => {
                if save_png(&b, &job.id) {
                    return Ok(true);
                }
            }
            Fetch::Missing => {}
            Fetch::Offline => offline = true,
        }
    }
    if offline {
        Err(())
    } else {
        Ok(false)
    }
}

/// Caminho com cada trecho escapado (as barras ficam).
fn escape_path(p: &str) -> String {
    p.split('/').map(crate::covers::pct).collect::<Vec<_>>().join("/")
}

/// Procura o jogo pelo título no manifesto do VGS e baixa a caixa 3D. `Err(())` = sem rede.
fn by_vgs(ag: &ureq::Agent, job: &Job) -> Result<bool, ()> {
    let Some((repo, platform)) = vgs_source(&job.system) else {
        return Ok(false);
    };
    let Some(list) = vgs_games(ag, repo, platform) else {
        return Err(());
    };
    let mut owner: HashMap<String, usize> = HashMap::new();
    for (i, g) in list.iter().enumerate() {
        for t in &g.t {
            owner.entry(t.clone()).or_insert(i);
        }
    }
    let idx = crate::covers::build_index(owner.keys().cloned().collect());
    let Some(hit) = crate::covers::best_match(&[&job.title, &job.stem], &idx) else {
        return Ok(false);
    };
    let Some(&gi) = owner.get(&hit.name) else {
        return Ok(false);
    };
    let mut arts = list[gi].a.clone();
    arts.sort_by_key(|(r, _)| vgs_region_rank(r));
    let mut offline = false;
    for (_, path) in arts.into_iter().take(3) {
        let url = format!(
            "https://raw.githubusercontent.com/{VGS_OWNER}/{repo}/main/{}",
            escape_path(&path)
        );
        match fetch_png(ag, &url) {
            Fetch::Got(b) => {
                if save_png(&b, &job.id) {
                    return Ok(true);
                }
            }
            Fetch::Missing => {}
            Fetch::Offline => offline = true,
        }
    }
    if offline {
        Err(())
    } else {
        Ok(false)
    }
}

#[derive(Clone)]
pub struct Job {
    pub id: String,
    pub title: String,
    pub stem: String,
    pub system: String,
    pub thumb: Option<&'static str>,
    pub path: PathBuf,
}

impl Job {
    pub fn from_game(g: &Game) -> Job {
        Job {
            id: g.id.clone(),
            title: g.title.clone(),
            stem: g.stem(),
            system: g.system.clone(),
            thumb: g.sys().thumbs.first().copied(),
            path: g.path.clone(),
        }
    }
}

pub enum Outcome {
    Got,
    Missing,
    Offline,
}

/// Procura e guarda a capa 3D de um jogo.
pub fn process(ag: &ureq::Agent, job: &Job) -> Outcome {
    let mut offline = false;
    let mut try_url = |url: &str| -> bool {
        match fetch_png(ag, url) {
            Fetch::Got(b) => save_png(&b, &job.id),
            Fetch::Missing => false,
            Fetch::Offline => {
                offline = true;
                false
            }
        }
    };
    let mut got = match job.system.as_str() {
        "ps1" | "ps2" => {
            let repo = if job.system == "ps1" {
                "psx-covers"
            } else {
                "ps2-covers"
            };
            let by_serial = disc_serial(&job.path).is_some_and(|s| {
                try_url(&format!(
                    "https://raw.githubusercontent.com/xlenore/{repo}/main/covers/3d/{s}.png"
                ))
            });
            by_serial || (job.system == "ps1" && by_name(ag, job, &mut try_url))
        }
        "gc" | "wii" => gc_wii_id(&job.path).is_some_and(|id| {
            gametdb_regions(&id)
                .into_iter()
                .any(|r| try_url(&format!("https://art.gametdb.com/wii/cover3D/{r}/{id}.png")))
        }),
        "nes" | "snes" | "megadrive" | "gba" | "nds" | "dc" => by_name(ag, job, &mut try_url),
        _ => false,
    };
    if !got {
        // segunda chance (e fonte principal de PSP, PS3, Vita, PS4/PS5, Switch e 3DS): VGS Covers, pelo título
        let r = if job.system == "x360" {
            by_launchbox(ag, job)
        } else {
            by_vgs(ag, job)
        };
        match r {
            Ok(g) => got = g,
            Err(()) => offline = true,
        }
    }
    if got {
        let _ = std::fs::remove_file(missing_marker(&job.id));
        Outcome::Got
    } else if offline {
        Outcome::Offline
    } else {
        Outcome::Missing
    }
}

fn by_name(ag: &ureq::Agent, job: &Job, try_url: &mut dyn FnMut(&str) -> bool) -> bool {
    let Some(thumb) = job.thumb else { return false };
    let names: Vec<String> = match name_list(ag, thumb) {
        Some(list) => {
            let idx = crate::covers::build_index(list);
            crate::covers::best_match(&[&job.stem, &job.title], &idx)
                .map(|e| vec![e.name.clone()])
                .unwrap_or_default()
        }
        // sem a lista (limite da API do GitHub, sem rede): tenta o nome do arquivo e as regiões mais comuns
        None => {
            let mut v = vec![job.stem.clone()];
            for r in ["USA", "USA, Europe", "World", "Europe", "Japan"] {
                v.push(format!("{} ({r})", job.title));
            }
            v
        }
    };
    names.iter().any(|n| try_url(&name_url(thumb, n)))
}

pub struct Downloader3d {
    tx: Sender<Job>,
}

impl Downloader3d {
    pub fn start(events: Sender<CoverEvent>, ctx: egui::Context) -> Downloader3d {
        let (tx, rx) = unbounded::<Job>();
        let inflight = Arc::new(Mutex::new(()));
        let _ = inflight;
        for _ in 0..4 {
            let (rx, ev, ctx) = (rx.clone(), events.clone(), ctx.clone());
            std::thread::spawn(move || {
                let ag = agent();
                while let Ok(job) = rx.recv() {
                    let outcome = process(&ag, &job);
                    let ok = matches!(outcome, Outcome::Got);
                    if matches!(outcome, Outcome::Missing) {
                        let _ = std::fs::write(missing_marker(&job.id), "");
                    }
                    let _ = ev.send(CoverEvent { id: key(&job.id), ok });
                    ctx.request_repaint();
                }
            });
        }
        Downloader3d { tx }
    }

    pub fn enqueue(&self, job: Job) {
        let _ = self.tx.send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps2_and_ps1_serials_come_out_of_system_cnf() {
        assert_eq!(
            serial_from_system_cnf("BOOT2 = cdrom0:\\SLUS_213.06;1\r\nVER = 1.00\r\nVMODE = NTSC\r\n").as_deref(),
            Some("SLUS-21306")
        );
        assert_eq!(
            serial_from_system_cnf("BOOT = cdrom:\\SCES_003.44;1\nTCB = 4\n").as_deref(),
            Some("SCES-00344")
        );
        assert_eq!(
            serial_from_system_cnf("BOOT = cdrom:\\SLUS_005.94;1").as_deref(),
            Some("SLUS-00594")
        );
        assert_eq!(serial_from_system_cnf("VER = 1.00"), None);
        assert_eq!(serial_from_system_cnf(""), None);
    }

    #[test]
    fn the_gametdb_region_follows_the_fourth_letter_of_the_id() {
        assert_eq!(gametdb_regions("GALE01"), ["US", "EN", "JA"]);
        assert_eq!(gametdb_regions("RSBP01"), ["EN", "US", "JA"]);
        assert_eq!(gametdb_regions("GZLJ01"), ["JA", "US", "EN"]);
        assert_eq!(gametdb_regions("GALD01")[0], "DE");
    }

    #[test]
    fn disc_ids_are_read_from_plain_wbfs_and_rvz_files() {
        let dir = std::env::temp_dir().join(format!("aurora-3d-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut plain = b"GALE01".to_vec();
        plain.resize(0x100, 0);
        std::fs::write(dir.join("a.iso"), &plain).unwrap();
        let mut wbfs = b"WBFS".to_vec();
        wbfs.resize(0x200, 0);
        wbfs.extend_from_slice(b"RSBE01");
        std::fs::write(dir.join("b.wbfs"), &wbfs).unwrap();
        let mut rvz = b"RVZ\x01".to_vec();
        rvz.resize(0x58, 0); // no .rvz real o ID do disco começa em 0x58 (conferido em arquivos reais)
        rvz.extend_from_slice(b"SMNE01");
        std::fs::write(dir.join("c.rvz"), &rvz).unwrap();
        std::fs::write(dir.join("d.iso"), b"not a disc at all, lower case").unwrap();
        assert_eq!(gc_wii_id(&dir.join("a.iso")).as_deref(), Some("GALE01"));
        assert_eq!(gc_wii_id(&dir.join("b.wbfs")).as_deref(), Some("RSBE01"));
        assert_eq!(gc_wii_id(&dir.join("c.rvz")).as_deref(), Some("SMNE01"));
        assert_eq!(gc_wii_id(&dir.join("d.iso")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_consoles_with_a_3d_source_are_supported() {
        for s in [
            "ps1",
            "ps2",
            "gc",
            "wii",
            "nes",
            "snes",
            "megadrive",
            "gba",
            "nds",
            "dc",
        ] {
            assert!(supported(s), "{s}");
        }
        for s in ["psp", "ps3", "switch", "3ds", "psvita", "ps4", "ps5"] {
            assert!(supported(s), "{s} vem do VGS Covers");
        }
        assert!(supported("x360"), "Xbox 360 vem do LaunchBox (xenia-manager)");
        assert!(!supported("unknown"));
    }

    #[test]
    fn the_vgs_manifest_keeps_titles_and_only_the_3d_boxes() {
        let manifest = r#"{"schema":"vgs-manifest/2","platform":"psp","games":[
          {"title":"God of War: Chains of Olympus","alt_titles":["GoW CoO"],"releases":[
            {"region":"pal","assets":[{"category":"box3d","renditions":{"web1000":{"path":"art/psp/g/god/box3d.pal.png"}}}]},
            {"region":"ntsc-u","assets":[
              {"category":"front","renditions":{"web1000":{"path":"art/psp/g/god/front.jpg"}}},
              {"category":"box3d","renditions":{"web1000":{"path":"art/psp/g/god/box3d.ntsc-u.png"}}}]}]},
          {"title":"Sem 3D","alt_titles":[],"releases":[{"region":"ntsc-u","assets":[{"category":"front","renditions":{"web1000":{"path":"x.jpg"}}}]}]},
          {"title":"Sem Caminho","alt_titles":[],"releases":[{"region":"ntsc-u","assets":[{"category":"box3d","renditions":{"master":{"w":1}}}]}]}
        ]}"#;
        let l = parse_vgs_manifest(manifest);
        assert_eq!(l.len(), 1, "só o jogo com caixa 3D e caminho entra");
        assert_eq!(l[0].t, ["God of War: Chains of Olympus", "GoW CoO"]);
        assert_eq!(l[0].a.len(), 2);
        assert!(l[0]
            .a
            .iter()
            .any(|(r, p)| r == "ntsc-u" && p.ends_with("box3d.ntsc-u.png")));
        assert!(parse_vgs_manifest("isto não é json").is_empty());
    }

    #[test]
    fn vgs_prefers_the_us_box_then_world_then_europe() {
        assert!(vgs_region_rank("ntsc-u") < vgs_region_rank("world"));
        assert!(vgs_region_rank("world") < vgs_region_rank("pal"));
        assert!(vgs_region_rank("pal") < vgs_region_rank("ntsc-j"));
    }

    #[test]
    fn accents_do_not_stop_a_title_from_matching() {
        let idx = crate::covers::build_index(vec!["Bleach: Soul Resurrección".to_string()]);
        let hit = crate::covers::best_match(&["BLEACH: Soul Resurreccion", "x"], &idx);
        assert!(hit.is_some(), "Resurreccion = Resurrección");
    }

    #[test]
    fn vgs_paths_are_escaped_piece_by_piece() {
        assert_eq!(escape_path("art/psp/2/a b-c/box3d.png"), "art/psp/2/a%20b-c/box3d.png");
    }

    #[test]
    fn every_vgs_console_points_at_a_repository_and_a_shard() {
        for s in [
            "psp",
            "ps3",
            "psvita",
            "ps4",
            "ps5",
            "switch",
            "3ds",
            "nds",
            "gba",
            "wii",
            "nes",
            "snes",
            "megadrive",
            "dc",
            "ps1",
            "ps2",
        ] {
            assert!(vgs_source(s).is_some(), "{s}");
        }
        assert!(vgs_source("x360").is_none(), "o Xbox 360 usa o LaunchBox, não o VGS");
    }

    #[test]
    fn urls_escape_the_repository_names() {
        assert_eq!(
            name_url("Nintendo - Game Boy Advance", "Advance Wars (USA)"),
            "https://raw.githubusercontent.com/Justme488/3-D-Box-Art/master/Nintendo%20-%20Game%20Boy%20Advance/Named_Boxarts/Advance%20Wars%20%28USA%29.png"
        );
    }

    #[test]
    fn the_box_turns_in_from_the_side_then_sways_gently() {
        assert!(yaw_for(0.0, 0.0) < -1.0, "começa de lado");
        let end = yaw_for(1.0, 0.0);
        assert!(end.abs() < 0.001, "termina de frente: {end}");
        // parada, balança pouco (menos de 12 graus) e para os dois lados
        let sways: Vec<f32> = (0..200).map(|i| yaw_for(1.0, i as f32 * 0.05)).collect();
        assert!(sways.iter().all(|a| a.abs() < 0.2));
        assert!(sways.iter().any(|a| *a > 0.1) && sways.iter().any(|a| *a < -0.1));
        // a chegada nunca volta para trás
        let mut last = yaw_for(0.0, 0.0);
        for k in 1..=20 {
            let a = yaw_for(k as f32 / 20.0, 0.0);
            assert!(a >= last - 1e-6);
            last = a;
        }
    }

    #[test]
    fn a_turned_box_is_narrower_and_the_far_side_is_shorter() {
        let r = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(200.0, 300.0));
        let flat = turn_columns(r, 0.0, 8);
        assert_eq!(flat.first().unwrap().1, r.left_top());
        assert_eq!(flat.last().unwrap().2, r.right_bottom());
        let t = turn_columns(r, 0.8, 8);
        let (a, b) = (t.first().unwrap(), t.last().unwrap());
        assert!(b.1.x - a.1.x < r.width() * 0.8, "mais estreita de lado");
        let (ha, hb) = (a.2.y - a.1.y, b.2.y - b.1.y);
        assert!(ha > hb, "o lado que se afasta fica menor ({ha} x {hb})");
        assert!((a.1.y + a.2.y) / 2.0 - r.center().y < 0.01, "centro vertical fixo");
    }

    #[test]
    fn a_fully_opaque_picture_is_not_a_3d_box() {
        let flat = image::RgbaImage::from_pixel(40, 60, image::Rgba([200, 30, 30, 255]));
        let mut png = vec![];
        image::DynamicImage::ImageRgba8(flat)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let id = format!("teste-plana-{}", std::process::id());
        assert!(!save_png(&png, &id), "capa plana não vira capa 3D");
        assert!(!file(&id).exists());
    }

    #[test]
    fn a_png_with_transparency_keeps_it_when_saved() {
        let mut img = image::RgbaImage::new(40, 60);
        for p in img.pixels_mut() {
            *p = image::Rgba([200, 30, 30, 0]);
        }
        img.put_pixel(20, 30, image::Rgba([200, 30, 30, 255]));
        let mut png = vec![];
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let id = format!("teste-3d-{}", std::process::id());
        assert!(save_png(&png, &id));
        let back = image::open(file(&id)).unwrap().to_rgba8();
        assert_eq!(back.get_pixel(0, 0)[3], 0, "o fundo continua transparente");
        assert_eq!(back.get_pixel(20, 30)[3], 255);
        let _ = std::fs::remove_file(file(&id));
    }

    /// Monta um ISO 9660 mínimo, com só o SYSTEM.CNF, para exercitar a leitura do serial de ponta a ponta.
    pub(crate) fn tiny_iso(path: &Path, cnf: &str) {
        let mut iso = vec![0u8; 20 * 2048];
        let pvd = 16 * 2048;
        iso[pvd] = 1;
        iso[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
        // registro da raiz (34 bytes): extensão 18, tamanho 2048
        iso[pvd + 156] = 34;
        iso[pvd + 158..pvd + 162].copy_from_slice(&18u32.to_le_bytes());
        iso[pvd + 166..pvd + 170].copy_from_slice(&2048u32.to_le_bytes());
        let name = b"SYSTEM.CNF;1";
        let rec = 18 * 2048;
        iso[rec] = (33 + name.len()) as u8;
        iso[rec + 2..rec + 6].copy_from_slice(&19u32.to_le_bytes());
        iso[rec + 10..rec + 14].copy_from_slice(&(cnf.len() as u32).to_le_bytes());
        iso[rec + 25] = 0;
        iso[rec + 32] = name.len() as u8;
        iso[rec + 33..rec + 33 + name.len()].copy_from_slice(name);
        iso[19 * 2048..19 * 2048 + cnf.len()].copy_from_slice(cnf.as_bytes());
        std::fs::write(path, iso).unwrap();
    }

    /// O mesmo ISO mínimo em setores brutos de 2352 bytes (modo 2, como os .bin de PS1) com um .cue apontando para ele.
    #[test]
    fn the_serial_is_read_from_a_bin_cue_with_raw_sectors() {
        let dir = std::env::temp_dir().join(format!("aurora-3dcue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        tiny_iso(&dir.join("plain.iso"), "BOOT = cdrom:\\SCES_003.44;1\r\n");
        let plain = std::fs::read(dir.join("plain.iso")).unwrap();
        let mut raw = vec![];
        for sector in plain.chunks(2048) {
            let mut s = vec![0u8; 24];
            s.extend_from_slice(sector);
            s.resize(2352, 0);
            raw.extend(s);
        }
        std::fs::write(dir.join("Jogo (Track 1).bin"), raw).unwrap();
        std::fs::write(
            dir.join("Jogo.cue"),
            "FILE \"Jogo (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\n",
        )
        .unwrap();
        assert_eq!(disc_serial(&dir.join("Jogo.cue")).as_deref(), Some("SCES-00344"));
        assert_eq!(
            disc_serial(&dir.join("Jogo (Track 1).bin")).as_deref(),
            Some("SCES-00344")
        );
        assert_eq!(disc_serial(&dir.join("plain.iso")).as_deref(), Some("SCES-00344"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_serial_is_read_from_a_real_iso_file() {
        let dir = std::env::temp_dir().join(format!("aurora-3diso-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        tiny_iso(&dir.join("ps2.iso"), "BOOT2 = cdrom0:\\SLUS_213.06;1\r\nVER = 1.00\r\n");
        tiny_iso(&dir.join("ps1.iso"), "BOOT = cdrom:\\SLUS_005.94;1\r\nTCB = 4\r\n");
        assert_eq!(disc_serial(&dir.join("ps2.iso")).as_deref(), Some("SLUS-21306"));
        assert_eq!(disc_serial(&dir.join("ps1.iso")).as_deref(), Some("SLUS-00594"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Rede real: Xbox 360 (LaunchBox) e PS3 com acento no nome.
    #[test]
    #[ignore]
    fn real_x360_and_accented_ps3_titles() {
        let ag = agent();
        for (sys, title) in [
            ("x360", "Forza Horizon 2"),
            ("x360", "Dante's Inferno (USA) (En,Fr,Es)"),
            ("ps3", "BLEACH: Soul Resurreccion"),
        ] {
            let id = format!("netx-{}-{sys}", std::process::id());
            let job = Job {
                id: id.clone(),
                title: title.to_string(),
                stem: title.to_string(),
                system: sys.to_string(),
                thumb: None,
                path: PathBuf::new(),
            };
            let ok = matches!(process(&ag, &job), Outcome::Got);
            let size = image::open(file(&id)).map(|i| (i.width(), i.height(), i.color().has_alpha()));
            println!("{sys:5} {title:40} -> {ok} {size:?}");
            let _ = std::fs::remove_file(file(&id));
            assert!(ok, "{sys}: {title}");
        }
    }

    /// Rede real: para cada console do VGS pega títulos reais do manifesto e confere que a busca por título acha e baixa.
    #[test]
    #[ignore]
    fn real_vgs_sources_find_games_by_title() {
        let ag = agent();
        let mut miss = vec![];
        for sys in ["psp", "ps3", "psvita", "switch", "3ds", "ps4"] {
            let (repo, platform) = vgs_source(sys).unwrap();
            let list = vgs_games(&ag, repo, platform).unwrap_or_else(|| panic!("manifesto de {sys}"));
            // três títulos reais do manifesto, de pontos diferentes da lista
            for k in [list.len() / 5, list.len() / 2, list.len() * 4 / 5] {
                let title = list[k].t[0].clone();
                let id = format!("netvgs-{}-{sys}-{k}", std::process::id());
                let job = Job {
                    id: id.clone(),
                    title: title.clone(),
                    stem: title.clone(),
                    system: sys.to_string(),
                    thumb: None,
                    path: PathBuf::new(),
                };
                let ok = matches!(process(&ag, &job), Outcome::Got);
                let size = image::open(file(&id)).map(|i| (i.width(), i.height(), i.color().has_alpha()));
                println!("{sys:7} {title:50} -> {ok} {size:?}");
                if !ok || size.is_err() {
                    miss.push(format!("{sys}: {title}"));
                }
                let _ = std::fs::remove_file(file(&id));
            }
        }
        assert!(miss.is_empty(), "sem capa 3D: {miss:?}");
    }

    /// Rede real: cada fonte entrega uma capa 3D de verdade (PNG com transparência) para um jogo conhecido.
    #[test]
    #[ignore]
    fn real_3d_sources_for_every_supported_console() {
        let dir = std::env::temp_dir().join(format!("aurora-3dnet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        tiny_iso(&dir.join("ps2.iso"), "BOOT2 = cdrom0:\\SLUS_213.06;1\r\n");
        tiny_iso(&dir.join("ps1.iso"), "BOOT = cdrom:\\SLUS_005.94;1\r\n");
        std::fs::write(dir.join("gc.iso"), b"GALE01\0\0\0\0").unwrap();
        std::fs::write(dir.join("wii.iso"), b"RSBE01\0\0\0\0").unwrap();
        let cases: [(&str, &str, &str); 10] = [
            ("ps1", "ps1.iso", "Metal Gear Solid"),
            ("ps2", "ps2.iso", "Ghost Rider"),
            ("gc", "gc.iso", "Super Smash Bros. Melee"),
            ("wii", "wii.iso", "Wii Sports"),
            ("gba", "Advance Wars.gba", "Advance Wars"),
            ("nes", "Super Mario Bros.nes", "Super Mario Bros."),
            ("snes", "Super Mario World.sfc", "Super Mario World"),
            ("megadrive", "Sonic The Hedgehog.md", "Sonic The Hedgehog"),
            ("nds", "Mario Kart DS.nds", "Mario Kart DS"),
            ("dc", "Sonic Adventure.cdi", "Sonic Adventure"),
        ];
        let ag = agent();
        let mut miss = vec![];
        for (n, (sys, file_name, title)) in cases.iter().enumerate() {
            let id = format!("net3d-{}-{n}", std::process::id());
            let job = Job {
                id: id.clone(),
                title: title.to_string(),
                stem: file_name
                    .rsplit_once('.')
                    .map_or(file_name.to_string(), |(a, _)| a.to_string()),
                system: sys.to_string(),
                thumb: crate::systems::by_id(sys).and_then(|s| s.thumbs.first().copied()),
                path: dir.join(file_name),
            };
            let ok = matches!(process(&ag, &job), Outcome::Got);
            let size = image::open(file(&id)).map(|i| (i.width(), i.height(), i.color().has_alpha()));
            println!("{sys:10} {title:28} -> {ok} {size:?}");
            if !ok || size.is_err() {
                miss.push(*sys);
            }
            let _ = std::fs::remove_file(file(&id));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(miss.is_empty(), "sem capa 3D: {miss:?}");
    }
}
