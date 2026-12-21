//! Download automático de capas (libretro-thumbnails) + decodificação de texturas.
use crate::library::Game;
use crate::paths;
use crossbeam_channel::{unbounded, Receiver, Sender};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct Job {
    pub id: String,
    pub title: String,
    pub stem: String,
    pub thumbs: &'static [&'static str],
    pub local: Option<PathBuf>,
    /// Jogo de PS3: a capa da caixa é achada pelo código gravado no próprio jogo.
    pub ps3: Option<Game>,
}

impl Job {
    pub fn from_game(g: &Game) -> Job {
        // (a capa de caixa vale para qualquer console; ver queue_covers)
        Job {
            id: g.id.clone(),
            title: g.title.clone(),
            stem: g.stem(),
            thumbs: g.sys().thumbs,
            local: g.local_cover.clone(),
            ps3: (g.system == "ps3").then(|| g.clone()),
        }
    }
}

pub struct CoverEvent {
    pub id: String,
    pub ok: bool,
}

pub(crate) struct Entry {
    pub(crate) name: String,
    norm: String,
    tokens: Vec<String>,
    region: i32,
}
pub(crate) type Index = Vec<Entry>;

/// Letra sem acento ("Resurrección" = "Resurreccion"), para comparar nomes escritos de jeitos diferentes.
fn fold_accent(c: char) -> char {
    match c {
        'à'..='å' | 'À'..='Å' => 'a',
        'ç' | 'Ç' => 'c',
        'è'..='ë' | 'È'..='Ë' => 'e',
        'ì'..='ï' | 'Ì'..='Ï' => 'i',
        'ñ' | 'Ñ' => 'n',
        'ò'..='ö' | 'Ò'..='Ö' | 'ø' | 'Ø' => 'o',
        'ù'..='ü' | 'Ù'..='Ü' => 'u',
        'ý' | 'ÿ' | 'Ý' => 'y',
        _ => c,
    }
}

fn normalize(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => {
                if c.is_alphanumeric() {
                    out.extend(fold_accent(c).to_lowercase());
                } else {
                    out.push(' ');
                }
            }
            _ => {}
        }
    }
    let words: Vec<&str> = out.split_whitespace().filter(|w| *w != "the").collect();
    words.join(" ")
}

fn region_score(name: &str) -> i32 {
    let l = name.to_lowercase();
    if l.contains("(usa") || l.contains("(world") {
        3
    } else if l.contains("(europe") {
        2
    } else if l.contains("(japan") {
        1
    } else {
        0
    }
}

pub(crate) fn build_index(names: Vec<String>) -> Index {
    names
        .into_iter()
        .map(|n| {
            let norm = normalize(&n);
            let mut tokens: Vec<String> = norm.split(' ').map(|s| s.to_string()).collect();
            tokens.sort();
            tokens.dedup();
            let region = region_score(&n);
            Entry {
                name: n,
                norm,
                tokens,
                region,
            }
        })
        .collect()
}

pub(crate) fn best_match<'a>(queries: &[&str], idx: &'a Index) -> Option<&'a Entry> {
    for q in queries {
        let nq = normalize(q);
        if nq.is_empty() {
            continue;
        }
        if let Some(e) = idx.iter().filter(|e| e.norm == nq).max_by_key(|e| e.region) {
            return Some(e);
        }
    }
    // mesmo nome escrito junto ou separado ("DragonBall Z" = "Dragon Ball Z")
    for q in queries {
        let sq = normalize(q).replace(' ', "");
        if sq.is_empty() {
            continue;
        }
        if let Some(e) = idx
            .iter()
            .filter(|e| e.norm.replace(' ', "") == sq)
            .max_by_key(|e| e.region)
        {
            return Some(e);
        }
    }
    let mut best: Option<(&Entry, f32)> = None;
    for q in queries {
        let nq = normalize(q);
        if nq.is_empty() {
            continue;
        }
        let mut qt: Vec<&str> = nq.split(' ').collect();
        qt.sort();
        qt.dedup();
        for e in idx {
            let inter = qt.iter().filter(|t| e.tokens.iter().any(|x| x == **t)).count() as f32;
            let uni = (qt.len() + e.tokens.len()) as f32 - inter;
            let mut score = if uni > 0.0 { inter / uni } else { 0.0 };
            if e.norm.starts_with(&nq) || nq.starts_with(&e.norm) {
                score = score.max(0.7);
            }
            score += e.region as f32 * 0.01;
            // números (e algarismos romanos) precisam coincidir: "III" não é "II"
            let nums = |ts: &[&str]| -> Vec<String> {
                let mut v: Vec<String> = ts
                    .iter()
                    .filter(|t| t.chars().all(|c| c.is_ascii_digit()) || is_roman(t))
                    .map(|t| t.to_string())
                    .collect();
                v.sort();
                v
            };
            let et: Vec<&str> = e.tokens.iter().map(|x| x.as_str()).collect();
            if nums(&qt) != nums(&et) {
                continue;
            }
            if score >= 0.72 && best.is_none_or(|(_, s)| score > s) {
                best = Some((e, score));
            }
        }
    }
    best.map(|(e, _)| e)
}

fn is_roman(t: &str) -> bool {
    !t.is_empty() && t.len() <= 5 && t.chars().all(|c| "ivxlc".contains(c)) && t != "i" && t != "mix"
}

pub(crate) fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .user_agent("Aurora-Launcher/1.0")
        .build()
}

fn repo_name(thumb: &str) -> String {
    thumb.replace(" - ", "_-_").replace([' ', '&'], "_")
}

fn fetch_index(ag: &ureq::Agent, thumb: &str) -> Option<Index> {
    let repo = repo_name(thumb);
    let cache = paths::index_dir().join(format!("{repo}.txt"));
    if let Ok(meta) = std::fs::metadata(&cache) {
        let fresh = meta
            .modified()
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|a| a < Duration::from_secs(30 * 86400));
        if fresh {
            if let Ok(s) = std::fs::read_to_string(&cache) {
                let names: Vec<String> = s.lines().map(|l| l.to_string()).collect();
                if !names.is_empty() {
                    return Some(build_index(names));
                }
            }
        }
    }
    // 1) a lista que o próprio Aurora publica (arquivo simples, sem o limite de 60 consultas/hora da API do GitHub)
    let own = format!("https://raw.githubusercontent.com/josiasmartins/aurora-launcher/main/covers-index/{repo}.txt");
    if let Ok(r) = ag.get(&own).call() {
        if let Ok(text) = r.into_string() {
            let names: Vec<String> = text
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            if names.len() > 20 {
                let _ = std::fs::write(&cache, names.join("\n"));
                return Some(build_index(names));
            }
        }
    }
    // 2) a API do GitHub (só se a lista acima não estiver disponível)
    for branch in ["master", "main"] {
        let url = format!("https://api.github.com/repos/libretro-thumbnails/{repo}/git/trees/{branch}?recursive=1");
        if let Ok(resp) = ag.get(&url).set("Accept", "application/vnd.github+json").call() {
            if let Ok(v) = resp.into_json::<serde_json::Value>() {
                let names: Vec<String> = v["tree"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|t| t["path"].as_str())
                            .filter_map(|p| p.strip_prefix("Named_Boxarts/"))
                            .filter_map(|p| p.strip_suffix(".png"))
                            .map(|s| s.to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                if !names.is_empty() {
                    let _ = std::fs::write(&cache, names.join("\n"));
                    return Some(build_index(names));
                }
            }
        }
    }
    None
}

/// No repositório, algumas capas são "atalhos": o arquivo tem só o nome de outra capa (ex.: "Jogo (v1.01).png" -> "Jogo.png").
fn symlink_target(b: &[u8]) -> Option<String> {
    let t = std::str::from_utf8(b).ok()?.trim();
    let name = t.strip_suffix(".png")?;
    (b.len() < 300 && !t.contains('\n') && !name.is_empty())
        .then(|| name.rsplit('/').next().unwrap_or(name).to_string())
}

fn download(ag: &ureq::Agent, thumb: &str, name: &str) -> Option<Vec<u8>> {
    download_depth(ag, thumb, name, 0)
}

fn download_depth(ag: &ureq::Agent, thumb: &str, name: &str, depth: u8) -> Option<Vec<u8>> {
    let repo = repo_name(thumb);
    let urls = [
        format!(
            "https://raw.githubusercontent.com/libretro-thumbnails/{repo}/master/Named_Boxarts/{}.png",
            pct(name)
        ),
        format!(
            "https://thumbnails.libretro.com/{}/Named_Boxarts/{}.png",
            pct(thumb),
            pct(name)
        ),
    ];
    for u in urls {
        if let Ok(r) = ag.get(&u).call() {
            let mut buf = vec![];
            use std::io::Read;
            if r.into_reader().take(20_000_000).read_to_end(&mut buf).is_ok() {
                if buf.len() > 500 {
                    return Some(buf);
                }
                if depth < 2 {
                    if let Some(t) = symlink_target(&buf) {
                        if let Some(b) = download_depth(ag, thumb, &t, depth + 1) {
                            return Some(b);
                        }
                    }
                }
            }
        }
    }
    None
}

fn save_resized(bytes: &[u8], id: &str) -> bool {
    let Ok(img) = image::load_from_memory(bytes) else {
        return false;
    };
    let img = img.thumbnail(400, 440);
    let mut rgba = img.to_rgba8();
    for p in rgba.pixels_mut() {
        let a = p[3] as u32;
        for c in 0..3 {
            p[c] = ((p[c] as u32 * a + 20 * (255 - a)) / 255) as u8;
        }
    }
    let rgb = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
    let Ok(file) = std::fs::File::create(paths::cover_file(id)) else {
        return false;
    };
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 90);
    enc.encode_image(&rgb).is_ok()
}

const LB_BASE: &str = "https://raw.githubusercontent.com/xenia-manager/database/main/data/metadata/launchbox";

/// Xbox 360: o libretro quase não tem capas. Usa a base do projeto Xenia Manager (capas do LaunchBox).
fn x360_cover(ag: &ureq::Agent, job: &Job) -> Option<Vec<u8>> {
    let cache = paths::index_dir().join("launchbox_x360.json");
    let fresh = std::fs::metadata(&cache)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|a| a < Duration::from_secs(30 * 86400));
    let text = match fresh.then(|| std::fs::read_to_string(&cache).ok()).flatten() {
        Some(t) => t,
        None => {
            let t = ag
                .get(&format!("{LB_BASE}/search.json"))
                .call()
                .ok()?
                .into_string()
                .ok()?;
            let _ = std::fs::write(&cache, &t);
            t
        }
    };
    let list: serde_json::Value = serde_json::from_str(&text).ok()?;
    let ids: HashMap<String, String> = list
        .as_array()?
        .iter()
        .filter_map(|e| Some((e["Name"].as_str()?.to_string(), e["DatabaseID"].as_str()?.to_string())))
        .collect();
    let idx = build_index(ids.keys().cloned().collect());
    let name = &best_match(&[&job.title, &job.stem], &idx)?.name;
    let id = ids.get(name)?;
    if !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let info: serde_json::Value = ag
        .get(&format!("{LB_BASE}/titles/{id}/info.json"))
        .call()
        .ok()?
        .into_json()
        .ok()?;
    let mut fronts: Vec<(&str, &str)> = info["Artwork"]["Box"]["Front"]
        .as_array()?
        .iter()
        .filter_map(|a| Some((a["Region"].as_str().unwrap_or(""), a["URL"].as_str()?)))
        .collect();
    fronts.sort_by_key(|(r, _)| match *r {
        "North America" | "United States" => 0,
        "World" | "" => 1,
        "Europe" => 2,
        _ => 3,
    });
    for (_, url) in fronts.into_iter().take(3) {
        let Some(path) = url
            .strip_prefix("http://images.launchbox-app.com/")
            .or_else(|| url.strip_prefix("https://images.launchbox-app.com/"))
        else {
            continue;
        };
        if let Ok(r) = ag.get(&format!("https://images.launchbox-app.com/{path}")).call() {
            let mut buf = vec![];
            use std::io::Read;
            if r.into_reader().take(20_000_000).read_to_end(&mut buf).is_ok() && buf.len() > 500 {
                return Some(buf);
            }
        }
    }
    None
}

/// Marca que a capa salva já é a da caixa (e não o ícone de dentro do jogo).
pub fn box_marker(id: &str) -> PathBuf {
    paths::covers_dir().join(format!("{id}.box"))
}

/// Imagem inteira? O servidor é lento e uma resposta cortada ainda "abre" com a parte de baixo cinza.
fn complete_jpeg(b: &[u8]) -> bool {
    let end = b.iter().rposition(|c| *c != 0).unwrap_or(0);
    b.len() > 2000 && b.starts_with(&[0xFF, 0xD8]) && end > 0 && b[end - 1..=end] == [0xFF, 0xD9]
}

/// PS3: capa da caixa (com a faixa do PS3) na base pública GameTDB, pelo código do jogo (ex.: BLUS30769).
fn ps3_cover(code: &str) -> Option<Vec<u8>> {
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let own = match code.chars().nth(2) {
        Some('E') => "EN",
        Some('J') => "JA",
        _ => "US",
    };
    let mut regions = vec![own];
    regions.extend(["US", "EN", "PT"].iter().filter(|r| **r != own));
    let ag = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .user_agent("Aurora-Launcher/1.0")
        .build();
    for region in regions {
        for kind in ["coverM", "cover"] {
            let r = match ag
                .get(&format!("https://art.gametdb.com/ps3/{kind}/{region}/{code}.jpg"))
                .call()
            {
                Ok(r) => r,
                Err(ureq::Error::Status(..)) => continue, // não tem nessa região
                Err(_) => return None,                    // servidor fora do ar: não insiste
            };
            let mut buf = vec![];
            use std::io::Read;
            if r.into_reader().take(5_000_000).read_to_end(&mut buf).is_ok() && complete_jpeg(&buf) {
                return Some(buf);
            }
        }
    }
    None
}

type Indexes = Arc<Mutex<HashMap<String, Option<Arc<Index>>>>>;

/// PS3 tem fila própria (um pedido por vez, num servidor que às vezes é lento) para não atrasar os outros consoles.
fn process_ps3(ag: &ureq::Agent, indexes: &Indexes, job: &Job) -> bool {
    if let Some(code) = job.ps3.as_ref().and_then(crate::library::game_code) {
        if let Some(bytes) = ps3_cover(&code) {
            if save_resized(&bytes, &job.id) {
                let _ = std::fs::write(box_marker(&job.id), code);
                return true;
            }
        }
    }
    // sem resposta agora: mantém a capa atual e tenta de novo na próxima abertura
    paths::cover_file(&job.id).is_file() || process(ag, indexes, job)
}

/// Marca de que esta capa já tentou ser a da caixa e não existe online (não tenta de novo a cada abertura).
pub fn nobox_marker(id: &str) -> PathBuf {
    paths::covers_dir().join(format!("{id}.nobox"))
}

fn process(ag: &ureq::Agent, indexes: &Indexes, job: &Job) -> bool {
    let mut had_index = false;
    for thumb in job.thumbs {
        let idx = {
            let mut g = indexes.lock().unwrap();
            // lista que falhou (limite da API do GitHub, sem rede...): tenta de novo depois de 2 minutos
            static FAILED_AT: Mutex<Option<HashMap<String, std::time::Instant>>> = Mutex::new(None);
            let mut fails = FAILED_AT.lock().unwrap();
            let fails = fails.get_or_insert_with(HashMap::new);
            if g.get(*thumb).is_some_and(|v| v.is_none())
                && fails.get(*thumb).is_none_or(|t| t.elapsed() > Duration::from_secs(120))
            {
                g.remove(*thumb);
            }
            let entry = g
                .entry(thumb.to_string())
                .or_insert_with(|| fetch_index(ag, thumb).map(Arc::new))
                .clone();
            if entry.is_none() {
                fails.entry(thumb.to_string()).or_insert_with(std::time::Instant::now);
            } else {
                fails.remove(*thumb);
            }
            entry
        };
        had_index |= idx.is_some();
        let mut names: Vec<String> = vec![];
        if let Some(idx) = &idx {
            if let Some(e) = best_match(&[&job.stem, &job.title], idx) {
                names.push(e.name.clone());
            }
        } else {
            names.push(job.stem.clone());
            // sem o índice (a API do GitHub limita 60 pedidos por hora): tenta as regiões mais comuns
            for r in [
                "USA",
                "USA, Europe",
                "USA, Australia",
                "World",
                "Europe",
                "Japan",
                "Japan, USA",
                "Europe, Australia",
            ] {
                names.push(format!("{} ({r})", job.title));
            }
        }
        for n in names {
            if let Some(bytes) = download(ag, thumb, &n) {
                if save_resized(&bytes, &job.id) {
                    let _ = std::fs::write(box_marker(&job.id), n);
                    return true;
                }
            }
        }
    }
    // com a lista em mãos e sem capa de caixa online: não insiste a cada abertura
    if had_index && !job.thumbs.contains(&"Microsoft - Xbox 360") {
        let _ = std::fs::write(nobox_marker(&job.id), "");
    }
    if job.thumbs.contains(&"Microsoft - Xbox 360") {
        if let Some(bytes) = x360_cover(ag, job) {
            if save_resized(&bytes, &job.id) {
                let _ = std::fs::write(box_marker(&job.id), "x360");
                return true;
            }
        }
    }
    if let Some(local) = &job.local {
        if let Ok(b) = std::fs::read(local) {
            return save_resized(&b, &job.id);
        }
    }
    false
}

pub struct Downloader {
    tx: Sender<Job>,
    ps3: Sender<Job>,
    events: Sender<CoverEvent>,
}

impl Downloader {
    pub fn start(events: Sender<CoverEvent>, ctx: egui::Context) -> Downloader {
        let (tx, rx): (Sender<Job>, Receiver<Job>) = unbounded();
        let indexes: Indexes = Arc::new(Mutex::new(HashMap::new()));
        for _ in 0..4 {
            let (rx, ev, ctx, indexes) = (rx.clone(), events.clone(), ctx.clone(), indexes.clone());
            std::thread::spawn(move || {
                let ag = agent();
                while let Ok(job) = rx.recv() {
                    let ok = process(&ag, &indexes, &job);
                    let _ = ev.send(CoverEvent { id: job.id, ok });
                    ctx.request_repaint();
                }
            });
        }
        let (ps3, ps3_rx) = unbounded::<Job>();
        let now = events.clone();
        // o servidor do PS3 leva ~20 s por pedido: vários ao mesmo tempo
        for _ in 0..6 {
            let (ps3_rx, indexes, events, ctx) = (ps3_rx.clone(), indexes.clone(), events.clone(), ctx.clone());
            std::thread::spawn(move || {
                let ag = agent();
                while let Ok(job) = ps3_rx.recv() {
                    let ok = process_ps3(&ag, &indexes, &job);
                    let _ = events.send(CoverEvent { id: job.id, ok });
                    ctx.request_repaint();
                }
            });
        }
        Downloader { tx, ps3, events: now }
    }
    pub fn enqueue(&self, job: Job) {
        // PS3 sem capa nenhuma: o ícone de dentro do jogo aparece na hora, sem esperar o servidor
        if job.ps3.is_some()
            && !paths::cover_file(&job.id).is_file()
            && job
                .local
                .as_ref()
                .and_then(|l| std::fs::read(l).ok())
                .is_some_and(|b| save_resized(&b, &job.id))
        {
            let _ = self.events.send(CoverEvent {
                id: job.id.clone(),
                ok: true,
            });
        }
        let queue = if job.ps3.is_some() { &self.ps3 } else { &self.tx };
        let _ = queue.send(job);
    }
}

/// Decodifica JPEGs do cache em threads e entrega ColorImage prontos.
pub struct Loader {
    tx: Sender<String>,
    pub rx: Receiver<(String, egui::ColorImage)>,
}

impl Loader {
    pub fn start(ctx: egui::Context) -> Loader {
        let (tx, rx) = unbounded::<String>();
        let (otx, orx) = unbounded();
        for _ in 0..2 {
            let (rx, otx, ctx) = (rx.clone(), otx.clone(), ctx.clone());
            std::thread::spawn(move || {
                while let Ok(id) = rx.recv() {
                    // "<id>.3d" é a capa em 3D (PNG com transparência); o resto é a capa plana
                    let path = match id.strip_suffix(".3d2") {
                        Some(game) => crate::covers3d::file(game),
                        None => paths::cover_file(&id),
                    };
                    if let Ok(img) = image::open(path) {
                        let rgba = img.to_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                        let _ = otx.send((id, ci));
                        ctx.request_repaint();
                    }
                }
            });
        }
        Loader { tx, rx: orx }
    }
    pub fn request(&self, id: &str) {
        let _ = self.tx.send(id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joined_words_match() {
        let idx = build_index(vec![
            "Dragon Ball Z - Budokai Tenkaichi 3 (USA) (En,Ja)".into(),
            "Dragon Ball Z - Budokai Tenkaichi 2 (USA)".into(),
        ]);
        let m = best_match(&["DragonBall Z - Budokai Tenkaichi 3"], &idx).unwrap();
        assert!(m.name.contains("Tenkaichi 3"));
    }

    #[test]
    fn follows_shortcut_covers() {
        let t = b"Naruto Shippuden - Ultimate Ninja Impact (Europe) (En,Fr,De,Es,It).png";
        assert_eq!(
            symlink_target(t).unwrap(),
            "Naruto Shippuden - Ultimate Ninja Impact (Europe) (En,Fr,De,Es,It)"
        );
        assert!(symlink_target(&[0x89, b'P', b'N', b'G', 0, 1, 2]).is_none());
        assert!(symlink_target(b"").is_none());
    }

    #[test]
    fn rejects_cut_jpeg() {
        let mut ok = vec![0xFF, 0xD8];
        ok.resize(4000, 7);
        assert!(!complete_jpeg(&ok));
        ok.extend([0xFF, 0xD9]);
        assert!(complete_jpeg(&ok));
    }

    #[test]
    #[ignore]
    fn real_ps3_covers() {
        for c in ["BLUS30769", "BLUS31527", "BCUS98111", "BLUS31141"] {
            let img = image::load_from_memory(&ps3_cover(c).expect(c)).unwrap();
            println!("{c}: {}x{}", img.width(), img.height());
        }
    }

    /// Teste de rede com os títulos reais que ficavam sem capa.
    #[test]
    #[ignore]
    fn real_x360_covers() {
        for t in ["Forza Horizon 2", "Dante's Inferno"] {
            let job = Job {
                id: "teste".into(),
                title: t.into(),
                stem: format!("{t} (USA) (En,Fr,Es)"),
                thumbs: &["Microsoft - Xbox 360"],
                local: None,
                ps3: None,
            };
            let b = x360_cover(&agent(), &job).expect(t);
            let img = image::load_from_memory(&b).unwrap();
            println!("{t}: {}x{}", img.width(), img.height());
        }
    }

    /// Rede real: títulos do usuário que ficaram sem capa. Mostra o que o índice achou e se o download funciona.
    #[test]
    #[ignore]
    fn real_missing_covers() {
        let ag = agent();
        for (thumb, title) in [
            (
                "Nintendo - Game Boy Advance",
                "Super Mario Advance 2 - Super Mario World",
            ),
            ("Nintendo - GameCube", "Battle Stadium D.O.N"),
            ("Sony - PlayStation Vita", "Gravity Rush"),
            ("Sony - PlayStation Portable", "NARUTO: Ultimate Ninja Impact"),
        ] {
            let idx = fetch_index(&ag, thumb);
            let m = idx
                .as_ref()
                .and_then(|i| best_match(&[title], i))
                .map(|e| e.name.clone());
            let got = m.as_ref().and_then(|n| download(&ag, thumb, n)).map(|b| b.len());
            println!(
                "{thumb} | {title} | indice: {} | achou: {:?} | bytes: {:?}",
                idx.as_ref().map_or(0, |i| i.len()),
                m,
                got
            );
        }
    }
}
