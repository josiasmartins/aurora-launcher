//! Loja de emuladores: lista os emuladores compatíveis e, com um botão, baixa a versão
//! mais recente do repositório oficial, confere o hash e instala numa pasta do Aurora.
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

pub struct Pkg {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub icon: &'static [u8],
    /// "dono/repositório" no GitHub (releases oficiais).
    pub repo: &'static str,
    /// O arquivo escolhido contém todos estes trechos (minúsculos)...
    pub want: &'static [&'static str],
    /// ...e nenhum destes.
    pub deny: &'static [&'static str],
}

pub static PKGS: &[Pkg] = &[
    Pkg {
        id: "kytyps5",
        name: "KytyPS5",
        desc: "PlayStation 5 (experimental)",
        icon: include_bytes!("../assets/emu/kytyps5.png"),
        repo: "KytyPS5/KytyPS5",
        want: &["windows-x64"],
        deny: &[],
    },
    Pkg {
        id: "eden",
        name: "Eden",
        desc: "Nintendo Switch",
        icon: include_bytes!("../assets/emu/eden.png"),
        repo: "eden-emu/eden",
        want: &["windows", "amd64-clang-pgo"],
        deny: &[],
    },
    Pkg {
        id: "dolphin",
        name: "Dolphin",
        desc: "GameCube / Wii",
        icon: include_bytes!("../assets/emu/dolphin.png"),
        repo: "",
        want: &[],
        deny: &[],
    },
    Pkg {
        id: "rpcs3",
        name: "RPCS3",
        desc: "PlayStation 3",
        icon: include_bytes!("../assets/emu/rpcs3.png"),
        repo: "RPCS3/rpcs3-binaries-win",
        want: &["win64_msvc"],
        deny: &[],
    },
    Pkg {
        id: "pcsx2",
        name: "PCSX2",
        desc: "PlayStation 2",
        icon: include_bytes!("../assets/emu/pcsx2.png"),
        repo: "PCSX2/pcsx2",
        want: &["windows-x64-qt"],
        deny: &["symbols"],
    },
    Pkg {
        id: "duckstation",
        name: "DuckStation",
        desc: "PlayStation 1",
        icon: include_bytes!("../assets/emu/duckstation.png"),
        repo: "stenzek/duckstation",
        want: &["windows-x64-release"],
        deny: &["symbols"],
    },
    Pkg {
        id: "ppsspp",
        name: "PPSSPP",
        desc: "PSP",
        icon: include_bytes!("../assets/emu/ppsspp.png"),
        repo: "hrydgard/ppsspp",
        want: &["windows-x64"],
        deny: &[],
    },
    Pkg {
        id: "vita3k",
        name: "Vita3K",
        desc: "PlayStation Vita",
        icon: include_bytes!("../assets/emu/vita3k.png"),
        repo: "Vita3K/Vita3K",
        want: &["windows-latest.zip"],
        deny: &["arm64"],
    },
    Pkg {
        id: "shadps4",
        name: "shadPS4",
        desc: "PlayStation 4",
        icon: include_bytes!("../assets/emu/shadps4.png"),
        repo: "shadps4-emu/shadPS4",
        want: &["win64-sdl"],
        deny: &[],
    },
    Pkg {
        id: "xenia",
        name: "Xenia Canary",
        desc: "Xbox 360",
        icon: include_bytes!("../assets/emu/xenia.png"),
        repo: "xenia-canary/xenia-canary-releases",
        want: &["xenia_canary_windows"],
        deny: &[],
    },
    Pkg {
        id: "azahar",
        name: "Azahar",
        desc: "Nintendo 3DS",
        icon: include_bytes!("../assets/emu/azahar.png"),
        repo: "azahar-emu/azahar",
        want: &["azahar-windows-msvc"],
        deny: &["installer", "libretro"],
    },
    Pkg {
        id: "melonds",
        name: "melonDS",
        desc: "Nintendo DS",
        icon: include_bytes!("../assets/emu/melonds.png"),
        repo: "melonDS-emu/melonDS",
        want: &["windows-x86_64"],
        deny: &[],
    },
    Pkg {
        id: "mgba",
        name: "mGBA",
        desc: "Game Boy / Color / Advance",
        icon: include_bytes!("../assets/emu/mgba.png"),
        repo: "mgba-emu/mgba",
        want: &["win64"],
        deny: &["installer"],
    },
    Pkg {
        id: "mesen",
        name: "Mesen",
        desc: "Nintendinho (NES / Famicom)",
        icon: include_bytes!("../assets/emu/mesen.png"),
        repo: "SourMesen/Mesen2",
        want: &["windows"],
        deny: &[],
    },
    Pkg {
        id: "bsnes",
        name: "bsnes",
        desc: "Super Nintendo (SNES)",
        icon: include_bytes!("../assets/emu/bsnes.png"),
        repo: "bsnes-emu/bsnes",
        want: &["windows"],
        deny: &[],
    },
    Pkg {
        id: "project64",
        name: "Project64",
        desc: "Nintendo 64",
        icon: include_bytes!("../assets/emu/project64.png"),
        // o site oficial publica a versão 4.0 (o campo só marca a origem)
        repo: "pj64-emu.com",
        want: &["win32"],
        deny: &[],
    },
    Pkg {
        id: "blastem",
        name: "BlastEm",
        desc: "Mega Drive / Genesis",
        icon: include_bytes!("../assets/emu/blastem.png"),
        // não fica no GitHub: o site oficial publica o zip (o campo só marca a origem)
        repo: "retrodev.com/blastem",
        want: &["win64"],
        deny: &[],
    },
    Pkg {
        id: "flycast",
        name: "Flycast",
        desc: "Dreamcast / Naomi",
        icon: include_bytes!("../assets/emu/flycast.png"),
        repo: "flyinghead/flycast",
        want: &["win64"],
        deny: &[],
    },
];

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// Progresso compartilhado entre a thread de instalação e a interface.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    /// 0 = baixando, 1 = verificando, 2 = extraindo
    pub phase: AtomicU8,
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("Aurora-Launcher")
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(60))
        .build()
}

/// Última versão publicada (não pré-lançamento) de um repositório do GitHub.
pub fn github_latest_tag(repo: &str) -> Option<String> {
    // a página pública de versões não tem o limite de 60 consultas por hora da API
    web_latest_tag(repo).or_else(|| {
        let v: serde_json::Value = agent()
            .get(&format!("https://api.github.com/repos/{repo}/releases/latest"))
            .call()
            .ok()?
            .into_json()
            .ok()?;
        v["tag_name"].as_str().map(str::to_string)
    })
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Última versão pela página pública "releases/latest" (ela redireciona para ".../releases/tag/<versão>").
pub(crate) fn web_latest_tag(repo: &str) -> Option<String> {
    let r = agent()
        .get(&format!("https://github.com/{repo}/releases/latest"))
        .call()
        .ok()?;
    let url = r.get_url().to_string();
    let tag = url.split("/releases/tag/").nth(1)?.split(['?', '#']).next()?;
    Some(pct_decode(tag))
}

/// Arquivos de uma versão, lidos da página pública (sem API): (nome, endereço de download).
fn web_assets(repo: &str, tag: &str) -> Result<Vec<(String, String)>, String> {
    let url = format!("https://github.com/{repo}/releases/expanded_assets/{tag}");
    let html = agent()
        .get(&url)
        .call()
        .map_err(|_| "sem conexão com o GitHub".to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    Ok(parse_assets(&html, repo))
}

/// Página (HTML) com os arquivos de uma versão, sem API.
pub(crate) fn web_assets_html(repo: &str, tag: &str) -> Result<String, String> {
    agent()
        .get(&format!("https://github.com/{repo}/releases/expanded_assets/{tag}"))
        .call()
        .map_err(|_| "sem conexão com o GitHub".to_string())?
        .into_string()
        .map_err(|e| e.to_string())
}

pub(crate) fn parse_assets(html: &str, repo: &str) -> Vec<(String, String)> {
    let key = format!("/{repo}/releases/download/");
    let mut out: Vec<(String, String)> = vec![];
    for part in html.split("href=\"").skip(1) {
        let Some(href) = part.split('"').next() else { continue };
        let Some(i) = href.find(&key) else { continue };
        let rest = &href[i + key.len()..];
        let Some((_, file)) = rest.split_once('/') else {
            continue;
        };
        let name = pct_decode(file.split('?').next().unwrap_or(file));
        let url = format!("https://github.com{}", &href[i..]).replace("&amp;", "&");
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, url));
        }
    }
    out
}

/// De onde vem o pacote deste emulador neste sistema.
fn source(p: &Pkg) -> (&'static str, &'static [&'static str], &'static [&'static str]) {
    #[cfg(not(windows))]
    if let Some(s) = crate::linux_store::source(p.id) {
        return s;
    }
    (p.repo, p.want, p.deny)
}

fn is_package(name: &str) -> bool {
    #[cfg(not(windows))]
    return crate::linux_store::is_package(name);
    #[cfg(windows)]
    {
        let l = name.to_lowercase();
        l.ends_with(".zip") || l.ends_with(".7z")
    }
}

fn pick_asset(p: &Pkg, assets: &[(String, String)]) -> Option<(String, String)> {
    let (_, want, deny) = source(p);
    assets
        .iter()
        .find(|(name, _)| {
            let l = name.to_lowercase();
            is_package(&l) && want.iter().all(|w| l.contains(w)) && !deny.iter().any(|d| l.contains(d))
        })
        .cloned()
}

/// Versão e arquivo pela página pública do projeto (nunca usa a API, que limita 60 consultas por hora).
fn fetch_release_web(p: &Pkg) -> Result<Release, String> {
    let repo = source(p).0;
    let tag = web_latest_tag(repo).ok_or("sem conexão com o GitHub")?;
    let assets = web_assets(repo, &tag)?;
    let (_, url) = pick_asset(p, &assets).ok_or("nenhum pacote para Windows")?;
    let size = agent()
        .head(&url)
        .call()
        .ok()
        .and_then(|r| r.header("Content-Length").and_then(|s| s.parse().ok()))
        .unwrap_or(0);
    Ok(Release {
        tag,
        url,
        size,
        sha256: None,
    })
}

fn fetch_dolphin() -> Result<Release, String> {
    // o Dolphin não usa o GitHub: o site oficial publica um JSON com a versão estável
    let v: serde_json::Value = agent()
        .get("https://dolphin-emu.org/update/latest/beta")
        .call()
        .map_err(|_| "sem conexão com o site do Dolphin".to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    for a in v["artifacts"].as_array().ok_or("sem arquivos")? {
        let sys = a["system"].as_str().unwrap_or("");
        let url = a["url"].as_str().unwrap_or("");
        if sys.contains("Windows")
            && sys.contains("x64")
            && url.ends_with(".7z")
            && url.starts_with("https://dl.dolphin-emu.org/")
        {
            let size = agent()
                .head(url)
                .call()
                .ok()
                .and_then(|r| r.header("Content-Length").and_then(|s| s.parse().ok()))
                .unwrap_or(0);
            return Ok(Release {
                tag: v["shortrev"].as_str().unwrap_or("").to_string(),
                url: url.to_string(),
                size,
                sha256: None,
            });
        }
    }
    Err("nenhum pacote para Windows".into())
}

const BLASTEM_SITE: &str = "https://www.retrodev.com/blastem/";

/// Acha na página de downloads o zip estável do Windows 64 bits: ("1.0.0", "blastem-win64-1.0.0.zip").
fn parse_blastem(html: &str) -> Option<(String, String)> {
    #[cfg(windows)]
    return parse_blastem_as(html, "blastem-win64-", ".zip");
    #[cfg(not(windows))]
    parse_blastem_as(html, "blastem64-", ".tar.gz")
}

fn parse_blastem_as(html: &str, prefix: &str, suffix: &str) -> Option<(String, String)> {
    let mut best: Option<(Vec<u64>, String, String)> = None;
    for part in html.split("href=\"").skip(1) {
        let file = part.split('"').next()?;
        let Some(ver) = file.strip_prefix(prefix).and_then(|r| r.strip_suffix(suffix)) else {
            continue;
        };
        if file.contains('/') || ver.is_empty() || !ver.chars().all(|c| c.is_ascii_digit() || c == '.') {
            continue;
        }
        let key: Vec<u64> = ver.split('.').filter_map(|n| n.parse().ok()).collect();
        if best.as_ref().is_none_or(|(k, _, _)| key > *k) {
            best = Some((key, ver.to_string(), file.to_string()));
        }
    }
    best.map(|(_, v, f)| (v, f))
}

fn fetch_blastem() -> Result<Release, String> {
    // o BlastEm não usa o GitHub: o site oficial lista o zip estável (sem hash publicado; o endereço é fixo e HTTPS)
    let html = agent()
        .get(&format!("{BLASTEM_SITE}downloads.html"))
        .call()
        .map_err(|_| "sem conexão com o site do BlastEm".to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let (tag, file) = parse_blastem(&html).ok_or("nenhum pacote para Windows")?;
    let url = format!("{BLASTEM_SITE}{file}");
    let size = agent()
        .head(&url)
        .call()
        .ok()
        .and_then(|r| r.header("Content-Length").and_then(|s| s.parse().ok()))
        .unwrap_or(0);
    Ok(Release {
        tag,
        url,
        size,
        sha256: None,
    })
}

const PJ64_SITE: &str = "https://www.pj64-emu.com";

/// Acha na página das versões de desenvolvimento o zip mais novo: ("4.0.0-6807", "/file/project64-win32-dev-…/").
fn parse_project64(html: &str) -> Option<(String, String)> {
    let mut best: Option<(Vec<u64>, String, String)> = None;
    for part in html.split("href=\"").skip(1) {
        let path = part.split('"').next()?;
        let Some(rest) = path.strip_prefix("/file/project64-win32-dev-") else {
            continue;
        };
        // 4-0-0-6807-777fbdf/
        let n: Vec<u64> = rest.split('-').take(4).filter_map(|x| x.parse().ok()).collect();
        if n.len() != 4 || !rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/') {
            continue;
        }
        if best.as_ref().is_none_or(|(k, _, _)| n > *k) {
            let tag = format!("{}.{}.{}-{}", n[0], n[1], n[2], n[3]);
            best = Some((n, tag, path.to_string()));
        }
    }
    best.map(|(_, tag, path)| (tag, path))
}

fn fetch_project64() -> Result<Release, String> {
    let html = agent()
        .get(&format!("{PJ64_SITE}/nightly-builds"))
        .call()
        .map_err(|_| "sem conexão com o site do Project64".to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let (tag, path) = parse_project64(&html).ok_or("nenhum pacote para Windows")?;
    let url = format!("{PJ64_SITE}{path}");
    let size = agent()
        .head(&url)
        .call()
        .ok()
        .and_then(|r| r.header("Content-Length").and_then(|s| s.parse().ok()))
        .unwrap_or(0);
    Ok(Release {
        tag,
        url,
        size,
        sha256: None,
    })
}

pub fn fetch_release(p: &Pkg) -> Result<Release, String> {
    if p.id == "project64" {
        return fetch_project64();
    }
    if p.id == "dolphin" {
        return fetch_dolphin();
    }
    if p.id == "blastem" {
        return fetch_blastem();
    }
    let (repo, want, deny) = source(p);
    // GitHub: primeiro a página pública do projeto (sem limite); a API só se a página falhar
    if p.id != "eden" {
        if let Ok(r) = fetch_release_web(p) {
            return Ok(r);
        }
    }
    // o Eden hospeda o código e as versões no próprio servidor (mesmo formato de API do GitHub)
    let host = if p.id == "eden" {
        "https://git.eden-emu.dev/api/v1"
    } else {
        "https://api.github.com"
    };
    let url = format!("{host}/repos/{repo}/releases/latest");
    let v: serde_json::Value = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(403 | 429, _) => "limite de consultas do GitHub — tente em alguns minutos".to_string(),
            _ => "sem conexão com o GitHub".to_string(),
        })?
        .into_json()
        .map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or("").to_string();
    for a in v["assets"].as_array().ok_or("sem arquivos")? {
        let name = a["name"].as_str().unwrap_or("");
        let l = name.to_lowercase();
        if !is_package(&l) {
            continue;
        }
        if want.iter().all(|w| l.contains(w)) && !deny.iter().any(|d| l.contains(d)) {
            let url = a["browser_download_url"].as_str().unwrap_or("").to_string();
            if p.id == "eden" && !url.starts_with("https://stable.eden-emu.dev/") {
                return Err("endereço de download inesperado".into());
            }
            let mut size = a["size"].as_u64().unwrap_or(0);
            if size == 0 {
                size = agent()
                    .head(&url)
                    .call()
                    .ok()
                    .and_then(|r| r.header("Content-Length").and_then(|s| s.parse().ok()))
                    .unwrap_or(0);
            }
            return Ok(Release {
                tag: tag.clone(),
                url,
                size,
                sha256: a["digest"]
                    .as_str()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(|s| s.to_lowercase()),
            });
        }
    }
    Err("nenhum pacote para Windows".into())
}

fn cache_file() -> PathBuf {
    crate::paths::data_dir().join("store_cache.json")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Versões consultadas nas últimas 6 horas (o GitHub limita consultas sem login a 60 por hora).
pub fn load_cache() -> std::collections::HashMap<String, Release> {
    let m: std::collections::HashMap<String, (u64, Release)> = std::fs::read_to_string(cache_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    m.into_iter()
        .filter(|(_, (t, _))| now_secs().saturating_sub(*t) < 6 * 3600)
        .map(|(k, (_, r))| (k, r))
        .collect()
}

pub fn save_cache(id: &str, r: &Release) {
    let mut m: std::collections::HashMap<String, (u64, Release)> = std::fs::read_to_string(cache_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    m.insert(id.to_string(), (now_secs(), r.clone()));
    if let Ok(s) = serde_json::to_string(&m) {
        let _ = std::fs::write(cache_file(), s);
    }
}

pub fn emus_dir() -> PathBuf {
    crate::paths::data_dir().join("emulators")
}

/// Pasta do emulador dentro da Loja (a única que o Aurora pode apagar).
pub fn managed_root(exe: &Path) -> Option<PathBuf> {
    let first = exe.strip_prefix(emus_dir()).ok()?.components().next()?;
    Some(emus_dir().join(first.as_os_str()))
}

pub fn is_managed(exe: &Path) -> bool {
    exe.starts_with(emus_dir())
}

fn find_exe(id: &str, root: &Path) -> Option<PathBuf> {
    let emu = crate::emulators::by_id(id)?;
    let mut best: Option<((usize, bool), PathBuf)> = None;
    // o pacote Linux do Xenia guarda o programa em build/bin/Linux/Release
    let depth = if cfg!(windows) { 4 } else { 6 };
    for e in walkdir::WalkDir::new(root).max_depth(depth).into_iter().flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let n = e.file_name().to_string_lossy().to_string();
        if crate::emulators::exe_matches(emu, &n) && !n.to_lowercase().contains("room") {
            let low = n.to_lowercase();
            let d = (e.depth(), low.contains("sdl") || low.contains("cli"));
            if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, e.path().to_path_buf()));
            }
        }
    }
    best.map(|b| b.1)
}

/// Baixa, confere e extrai. Nunca apaga a pasta existente: atualizar sobrescreve só os arquivos do emulador,
/// então configurações e dados que o emulador guarda ali dentro continuam no lugar.
pub fn install(p: &Pkg, rel: &Release, prog: &Progress, on_tick: &dyn Fn()) -> Result<PathBuf, String> {
    let dir = emus_dir().join(p.id);
    let dl = emus_dir().join("_download");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
    let low = rel.url.to_lowercase();
    let ext = ["7z", "appimage", "tar.gz", "tar.xz", "tar_.xz"]
        .into_iter()
        .find(|e| low.ends_with(&format!(".{e}")))
        .unwrap_or("zip");
    let file = dl.join(format!("{}.{ext}", p.id));
    let r = (|| -> Result<PathBuf, String> {
        // sem versão Linux: o Wine vem junto, antes do emulador
        #[cfg(not(windows))]
        if crate::emulators::WINE_ONLY.contains(&p.id) {
            crate::wine::ensure(prog, on_tick)?;
        }
        prog.phase.store(0, Ordering::Relaxed);
        prog.done.store(0, Ordering::Relaxed);
        let resp = agent()
            .get(&rel.url)
            .call()
            .map_err(|e| format!("falha no download ({e})"))?;
        let total = resp
            .header("Content-Length")
            .and_then(|s| s.parse().ok())
            .unwrap_or(rel.size);
        prog.total.store(total, Ordering::Relaxed);
        let mut rd = resp.into_reader();
        let mut out = std::io::BufWriter::new(std::fs::File::create(&file).map_err(|e| e.to_string())?);
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut last = std::time::Instant::now();
        loop {
            let n = rd.read(&mut buf).map_err(|e| format!("download interrompido ({e})"))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            prog.done.fetch_add(n as u64, Ordering::Relaxed);
            if last.elapsed().as_millis() > 120 {
                last = std::time::Instant::now();
                on_tick();
            }
        }
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        prog.phase.store(1, Ordering::Relaxed);
        on_tick();
        if let Some(want) = &rel.sha256 {
            let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if &got != want {
                return Err("arquivo corrompido (hash não confere)".into());
            }
        }
        prog.phase.store(2, Ordering::Relaxed);
        on_tick();
        #[cfg(not(windows))]
        if ext == "appimage" {
            crate::linux_store::place_appimage(&file, &rel.url, &dir)?;
        } else {
            crate::archives::unpack(&file, &dir).map_err(|e| format!("falha ao extrair: {e}"))?;
        }
        #[cfg(windows)]
        crate::archives::unpack(&file, &dir).map_err(|e| format!("falha ao extrair: {e}"))?;
        let exe = find_exe(p.id, &dir).ok_or_else(|| "executável não encontrado no pacote".to_string())?;
        #[cfg(not(windows))]
        crate::linux_store::make_executable(&exe)?;
        Ok(exe)
    })();
    let _ = std::fs::remove_file(&file);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Teste de rede: baixa de verdade (zip com hash e 7z sem hash) numa pasta temporária.
    #[test]
    #[ignore]
    fn real_install() {
        let tmp = std::env::temp_dir().join("aurora-store-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::env::set_var("AURORA_DATA", &tmp);
        {
            let id = std::env::var("AURORA_TEST_PKG").unwrap_or_else(|_| "eden".into());
            let id = id.as_str();
            let p = PKGS.iter().find(|p| p.id == id).unwrap();
            let rel = fetch_release(p).unwrap();
            println!("{id}: {} {} bytes sha={:?}", rel.tag, rel.size, rel.sha256.is_some());
            let pr = Progress::default();
            let exe = install(p, &rel, &pr, &|| {}).unwrap();
            println!("  exe = {}", exe.display());
            assert!(exe.exists() && is_managed(&exe));
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    #[ignore]
    fn all_packages_resolve() {
        for p in PKGS {
            let r = fetch_release(p);
            println!(
                "{:12} {:?}",
                p.id,
                r.as_ref()
                    .map(|r| (r.tag.clone(), r.size / 1048576, r.sha256.is_some()))
            );
            assert!(r.is_ok(), "{}", p.id);
        }
    }
}

#[cfg(test)]
mod uninstall_tests {
    use super::*;

    #[test]
    fn only_the_emulator_folder_inside_the_store_is_deletable() {
        let e = emus_dir();
        assert_eq!(
            managed_root(&e.join("mgba").join("mGBA-0.10.5").join("mGBA.exe")),
            Some(e.join("mgba"))
        );
        assert_eq!(managed_root(&e), None);
        assert_eq!(managed_root(Path::new("C:\\Program Files\\PCSX2\\pcsx2-qt.exe")), None);
        assert_eq!(managed_root(Path::new("D:\\PS3\\RPCS3\\rpcs3.exe")), None);
    }
}

#[cfg(test)]
mod web_tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn reads_assets_from_the_public_release_page() {
        let html = r#"<li><a href="/azahar-emu/azahar/releases/download/2124.3/azahar-windows-msvc-2124.3.zip" rel="nofollow">azahar-windows-msvc-2124.3.zip</a></li>
        <li><a href="/azahar-emu/azahar/releases/download/2124.3/azahar-installer-2124.3-windows-msvc.exe">x</a></li>
        <li><a href="/azahar-emu/azahar/releases/download/2124.3/azahar-2124.3-windows-msvc-libretro.zip">y</a></li>
        <a href="/azahar-emu/azahar/archive/refs/tags/2124.3.zip">source</a>"#;
        let a = parse_assets(html, "azahar-emu/azahar");
        assert_eq!(a.len(), 3, "{a:?}");
        let pkg = PKGS.iter().find(|p| p.id == "azahar").unwrap();
        let (name, url) = pick_asset(pkg, &a).unwrap();
        assert_eq!(name, "azahar-windows-msvc-2124.3.zip");
        assert!(url.starts_with("https://github.com/azahar-emu/azahar/releases/download/2124.3/"));
    }

    #[test]
    fn percent_encoded_names_are_decoded() {
        assert_eq!(pct_decode("Vita3K%20x%2Bb.zip"), "Vita3K x+b.zip");
        assert_eq!(pct_decode("100%"), "100%");
        assert_eq!(pct_decode("a%2"), "a%2");
    }

    /// Rede real: cada emulador da Loja precisa resolver pela página pública, sem a API.
    #[test]
    #[ignore]
    fn every_store_emulator_resolves_without_the_api() {
        for p in PKGS
            .iter()
            .filter(|p| p.id != "eden" && p.id != "dolphin" && p.id != "blastem" && p.id != "project64")
        {
            let r = fetch_release_web(p).unwrap_or_else(|e| panic!("{}: {e}", p.id));
            println!("{:10} {} {} MB {}", p.id, r.tag, r.size / 1_000_000, r.url);
            assert!(r.url.starts_with("https://github.com/"));
            assert!(r.size > 100_000, "{}: tamanho {}", p.id, r.size);
        }
    }
}

#[cfg(test)]
mod blastem_tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn the_blastem_page_gives_the_newest_linux_tarball() {
        let html = r#"<a href="blastem-win64-9.9.zip">w</a><a href="blastem64-0.6.2.tar.gz">a</a><a href="blastem64-1.0.0.tar.gz">b</a>"#;
        assert_eq!(
            super::parse_blastem(html),
            Some(("1.0.0".into(), "blastem64-1.0.0.tar.gz".into()))
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_blastem_page_gives_the_newest_stable_windows_zip() {
        let html = r#"<a href="blastem32-1.0.0.tar.gz">x</a><a href="blastem-win32-1.0.0.zip">x</a>
            <a href="blastem-win64-0.6.2.zip">old</a><a href="blastem-win64-1.0.0.zip">64</a>
            <a href="./nightlies/">n</a><a href="blastem-win64-1.10.zip">newer</a>"#;
        assert_eq!(
            parse_blastem(html),
            Some(("1.10".to_string(), "blastem-win64-1.10.zip".to_string()))
        );
        // sem pacote do Windows 64 bits: nada
        assert_eq!(parse_blastem(r#"<a href="blastem-win32-1.0.0.zip">x</a>"#), None);
        // endereço de outro lugar nunca é aceito
        assert_eq!(
            parse_blastem(r#"<a href="https://x.com/blastem-win64-9.9.zip">x</a>"#),
            None
        );
    }
}

#[cfg(test)]
mod project64_tests {
    use super::*;

    #[test]
    fn the_project64_page_gives_the_newest_development_zip() {
        let html = r#"<a href="/file/setup-project64-dev-4-0-0-6900-aaaaaaa/">i</a>
            <a href="/file/project64-win32-dev-4-0-0-6609-b32e6ee/">z</a>
            <a href="/file/project64-win32-dev-4-0-0-6807-777fbdf/">z</a>"#;
        assert_eq!(
            parse_project64(html),
            Some((
                "4.0.0-6807".to_string(),
                "/file/project64-win32-dev-4-0-0-6807-777fbdf/".to_string()
            ))
        );
        assert_eq!(
            parse_project64(r#"<a href="https://x.com/project64-win32-dev-9-9-9-9/">"#),
            None
        );
    }

    /// Rede real: baixa, extrai e acha o executável, como a Loja faz. Rode com AURORA_DATA numa pasta temporária.
    #[test]
    #[ignore]
    fn the_real_package_installs() {
        std::env::var("AURORA_DATA").expect("defina AURORA_DATA para não instalar nos dados de verdade");
        let p = PKGS.iter().find(|p| p.id == "project64").unwrap();
        let rel = fetch_project64().unwrap();
        let exe = install(p, &rel, &Progress::default(), &|| {}).unwrap();
        println!("{}", exe.display());
        assert!(exe.ends_with("Project64.exe"));
        assert!(exe.parent().unwrap().join("Plugin/Input/PJ64_NRage.dll").is_file());
    }

    /// Rede real: o site oficial precisa responder um zip.
    #[test]
    #[ignore]
    fn the_real_site_has_a_zip() {
        let r = fetch_project64().unwrap();
        println!("{} {} bytes {}", r.tag, r.size, r.url);
        let head = agent().head(&r.url).call().unwrap();
        assert_eq!(head.header("Content-Type"), Some("application/zip"));
    }
}
