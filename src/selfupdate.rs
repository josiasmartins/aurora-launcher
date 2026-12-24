//! Atualização do próprio Aurora, toda dentro do programa: busca a versão nova (com as notas), baixa o
//! `Aurora-portable.exe`, confere o SHA-256 que o GitHub publica e troca o executável em uso.
use crate::store::{agent, Progress};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

const ASSET: &str = "Aurora-portable.exe";

#[derive(Clone, Debug, PartialEq)]
pub struct AppRelease {
    pub tag: String,
    /// Notas da versão, já limpas do markdown, uma linha por item.
    pub notes: Vec<String>,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// Endereço da API de versões. `AURORA_UPDATE_API` troca o GitHub por um servidor de teste.
fn api_url() -> String {
    std::env::var("AURORA_UPDATE_API").unwrap_or_else(|_| {
        format!(
            "https://api.github.com/repos/{}/releases/latest",
            crate::updates::APP_REPO
        )
    })
}

/// Markdown das notas -> linhas simples para mostrar na tela.
pub fn clean_notes(md: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for raw in md.lines() {
        let l = raw.trim();
        if l.is_empty() {
            if out.last().is_some_and(|x| !x.is_empty()) {
                out.push(String::new());
            }
            continue;
        }
        let l = l.replace("**", "").replace('`', "");
        let line = if let Some(h) = l
            .trim_start_matches('#')
            .strip_prefix(' ')
            .filter(|_| l.starts_with('#'))
        {
            h.trim().to_string()
        } else if let Some(i) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            format!("• {}", i.trim())
        } else {
            l
        };
        out.push(line.replace('*', ""));
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

pub fn parse_release(v: &serde_json::Value) -> Result<AppRelease, String> {
    let tag = v["tag_name"].as_str().ok_or("resposta sem versão")?.to_string();
    let a = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"].as_str() == Some(ASSET)))
        .ok_or("a versão não tem o arquivo do Aurora")?;
    let sha256 = a["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or("a versão não publica o hash do arquivo")?
        .to_lowercase();
    Ok(AppRelease {
        tag,
        notes: clean_notes(v["body"].as_str().unwrap_or("")),
        url: a["browser_download_url"]
            .as_str()
            .ok_or("arquivo sem endereço")?
            .to_string(),
        sha256,
        size: a["size"].as_u64().unwrap_or(0),
    })
}

/// Hash (sha256) que a página pública da versão mostra logo depois do link do arquivo `name`.
pub fn web_digest(html: &str, repo: &str, tag: &str, name: &str) -> Option<String> {
    let key = format!("/{repo}/releases/download/{tag}/{name}");
    let rest = &html[html.find(&key)? + key.len()..];
    let end = rest.find("/releases/download/").unwrap_or(rest.len());
    let rest = &rest[..end];
    let h = &rest[rest.find("sha256:")? + 7..];
    let h: String = h.chars().take(64).collect();
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_lowercase())
}

/// Plano B quando a API do GitHub recusa (limite de 60 consultas por hora): a página pública da versão.
fn fetch_latest_web() -> Result<AppRelease, String> {
    let repo = crate::updates::APP_REPO;
    let tag = crate::store::web_latest_tag(repo).ok_or("sem conexão com o GitHub")?;
    let html = crate::store::web_assets_html(repo, &tag)?;
    let url = crate::store::parse_assets(&html, repo)
        .into_iter()
        .find(|(n, _)| n == ASSET)
        .map(|(_, u)| u)
        .ok_or("a versão não tem o arquivo do Aurora")?;
    let sha256 = web_digest(&html, repo, &tag, ASSET).ok_or("a versão não publica o hash do arquivo")?;
    Ok(AppRelease {
        notes: vec![format!("Nova versão {tag}.")],
        tag,
        url,
        sha256,
        size: 0,
    })
}

/// A versão mais recente publicada. Bloqueia (usar em thread).
pub fn fetch_latest() -> Result<AppRelease, String> {
    // os arquivos publicados são .exe: nunca trocar o programa do Linux por um deles
    if cfg!(not(windows)) {
        return Err("a versão Linux ainda não se atualiza sozinha".into());
    }
    let api = agent().get(&api_url()).call();
    match api {
        Ok(r) => parse_release(&r.into_json::<serde_json::Value>().map_err(|e| e.to_string())?),
        // GitHub recusou (403/429: limite por hora): a página pública não tem esse limite. Servidor de teste: sem plano B.
        Err(ureq::Error::Status(403 | 429, _)) if std::env::var_os("AURORA_UPDATE_API").is_none() => fetch_latest_web(),
        Err(e) => Err(format!("não consegui consultar a versão nova ({e})")),
    }
}

/// Pasta temporária do download.
fn work_dir() -> PathBuf {
    crate::paths::data_dir().join("update")
}

/// Baixa e confere o hash. Devolve o arquivo baixado. Bloqueia (usar em thread).
pub fn download(rel: &AppRelease, prog: &Progress, tick: &dyn Fn()) -> Result<PathBuf, String> {
    let dir = work_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("Aurora-new.exe");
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
    let (mut h, mut buf) = (Sha256::new(), vec![0u8; 256 * 1024]);
    let mut last = std::time::Instant::now();
    loop {
        let n = rd.read(&mut buf).map_err(|e| format!("download interrompido ({e})"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        prog.done.fetch_add(n as u64, Ordering::Relaxed);
        if last.elapsed().as_millis() > 100 {
            last = std::time::Instant::now();
            tick();
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    prog.phase.store(1, Ordering::Relaxed);
    tick();
    let got = h.finalize().iter().fold(String::new(), |s, b| s + &format!("{b:02x}"));
    if got != rel.sha256 {
        let _ = std::fs::remove_file(&file);
        return Err("o arquivo baixado não confere com o hash publicado; nada foi trocado".into());
    }
    Ok(file)
}

/// Troca o executável em uso pelo novo. O Windows deixa renomear um .exe em execução; o antigo fica ao lado
/// como `*.old-*.exe` e é apagado na próxima abertura. Se algo falhar, o Aurora antigo volta ao lugar.
pub fn replace_current(new_exe: &Path) -> Result<PathBuf, String> {
    let cur = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut head = [0u8; 2];
    std::fs::File::open(new_exe)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|e| e.to_string())?;
    if &head != b"MZ" {
        return Err("o arquivo baixado não é um programa do Windows".into());
    }
    let stem = cur
        .file_stem()
        .map_or("Aurora".into(), |s| s.to_string_lossy().to_string());
    let old = cur.with_file_name(format!("{stem}.old-{}.exe", std::process::id()));
    std::fs::rename(&cur, &old).map_err(|e| format!("não consegui trocar o programa ({e})"))?;
    if let Err(e) = std::fs::copy(new_exe, &cur) {
        let _ = std::fs::remove_file(&cur);
        let _ = std::fs::rename(&old, &cur);
        return Err(format!("não consegui gravar o programa novo ({e})"));
    }
    let _ = std::fs::remove_file(new_exe);
    Ok(cur)
}

/// Apaga o Aurora antigo deixado por uma atualização (o que ainda está em uso fica para a próxima vez).
pub fn cleanup_old() {
    let Ok(cur) = std::env::current_exe() else { return };
    let (Some(dir), Some(stem)) = (
        cur.parent(),
        cur.file_stem().map(|s| s.to_string_lossy().to_lowercase()),
    ) else {
        return;
    };
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.starts_with(&format!("{stem}.old-")) && n.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Se o Aurora foi instalado (Programs\Aurora), a versão mostrada em "Aplicativos" acompanha a atualização.
pub fn update_installed_version(tag: &str) {
    #[cfg(not(windows))]
    let _ = tag;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Aurora";
        let run = |args: &[&str]| {
            std::process::Command::new("reg")
                .args(args)
                .creation_flags(0x0800_0000)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if run(&["query", key]) {
            let v = tag.trim_start_matches('v');
            run(&["add", key, "/v", "DisplayVersion", "/d", v, "/f"]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_lose_the_markdown_but_keep_the_content() {
        let md = "## What's new in 1.4.31\n\n- **One** emulator per `console`.\n- Second item\n\nPlain line";
        assert_eq!(
            clean_notes(md),
            [
                "What's new in 1.4.31",
                "",
                "• One emulator per console.",
                "• Second item",
                "",
                "Plain line"
            ]
        );
    }

    #[test]
    fn a_release_needs_the_exe_and_its_hash() {
        let ok = serde_json::json!({"tag_name":"v9.9.9","body":"- x","assets":[
            {"name":"Aurora-Setup.exe","browser_download_url":"u0","digest":"sha256:aa","size":1},
            {"name":"Aurora-portable.exe","browser_download_url":"u1","digest":"sha256:BB","size":5}]});
        let r = parse_release(&ok).unwrap();
        assert_eq!(
            (r.tag.as_str(), r.url.as_str(), r.sha256.as_str(), r.size),
            ("v9.9.9", "u1", "bb", 5)
        );
        assert_eq!(r.notes, ["• x"]);
        let no_hash =
            serde_json::json!({"tag_name":"v9","assets":[{"name":"Aurora-portable.exe","browser_download_url":"u"}]});
        assert!(parse_release(&no_hash).is_err(), "sem hash não atualiza");
        assert!(parse_release(&serde_json::json!({"tag_name":"v9","assets":[]})).is_err());
    }
}

#[cfg(test)]
mod web_tests {
    use super::*;

    const PAGE: &str = r#"<a href="/o/r/releases/download/v1.4.39/Aurora-portable.exe"><span>Aurora-portable.exe</span></a>
      <span class="Truncate-text">sha256:b80e18683bf9f8485c19f6ffb7db7c71a5926e9954ec331e0b851e087bf09877</span>
      <a href="/o/r/releases/download/v1.4.39/Aurora-Setup.exe">x</a>
      <span class="Truncate-text">sha256:50d8a17c55d59e5d74071d763fec6c543a0ccdceb92a7b2f66a03cdc53000495</span>"#;

    #[test]
    fn the_public_page_gives_the_hash_of_the_right_file() {
        assert_eq!(
            web_digest(PAGE, "o/r", "v1.4.39", "Aurora-portable.exe").as_deref(),
            Some("b80e18683bf9f8485c19f6ffb7db7c71a5926e9954ec331e0b851e087bf09877")
        );
        assert_eq!(
            web_digest(PAGE, "o/r", "v1.4.39", "Aurora-Setup.exe").as_deref(),
            Some("50d8a17c55d59e5d74071d763fec6c543a0ccdceb92a7b2f66a03cdc53000495")
        );
        assert_eq!(web_digest(PAGE, "o/r", "v1.4.39", "Outro.exe"), None);
        assert_eq!(
            web_digest(
                "<a href=\"/o/r/releases/download/v1/Aurora-portable.exe\">",
                "o/r",
                "v1",
                ASSET
            ),
            None
        );
    }

    /// Fala com o GitHub de verdade: `cargo test -- --ignored real_web_update`.
    #[test]
    #[ignore]
    fn real_web_update_fallback_finds_the_latest_release() {
        let r = fetch_latest_web().unwrap();
        assert!(r.url.ends_with("/Aurora-portable.exe"), "{}", r.url);
        assert_eq!(r.sha256.len(), 64);
        assert!(r.tag.starts_with('v'));
    }
}
