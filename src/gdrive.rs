//! Login com a conta Google (OAuth 2.0, fluxo de app de computador com PKCE) e sincronização via API do Google Drive.
//! Escopo `drive.file`: o Aurora só enxerga as pastas/arquivos que ele mesmo criou.
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file email";
const FOLDER: &str = "application/vnd.google-apps.folder";

// ---------- credenciais do aplicativo (uma vez, pelo desenvolvedor) ----------

/// ID/segredo do cliente OAuth do Aurora. Procura (1) embutido na compilação, (2) `google_client.json`
/// na pasta de dados ou ao lado do exe. Aceita o JSON baixado do Google Cloud ("installed") ou {client_id, client_secret}.
pub fn client() -> Option<(String, String)> {
    if let (Some(i), Some(s)) = (option_env!("AURORA_GOOGLE_CLIENT_ID"), option_env!("AURORA_GOOGLE_CLIENT_SECRET")) {
        return Some((i.to_string(), s.to_string()));
    }
    let mut paths = vec![crate::paths::data_dir().join("google_client.json")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            paths.push(d.join("google_client.json"));
        }
    }
    for p in paths {
        let Ok(t) = std::fs::read_to_string(&p) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
        let o = v.get("installed").or_else(|| v.get("web")).unwrap_or(&v);
        if let (Some(i), Some(s)) = (o["client_id"].as_str(), o["client_secret"].as_str()) {
            return Some((i.to_string(), s.to_string()));
        }
    }
    None
}

// ---------- conta salva ----------

fn token_file() -> PathBuf {
    crate::paths::data_dir().join("gdrive.json")
}

/// E-mail da conta conectada (se houver).
pub fn account() -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(token_file()).ok()?).ok()?;
    v["refresh_token"].as_str()?;
    Some(v["email"].as_str().unwrap_or("conta Google").to_string())
}

pub fn disconnect() {
    let _ = std::fs::remove_file(token_file());
    *ACCESS.lock().unwrap() = None;
}

static ACCESS: Mutex<Option<(String, Instant)>> = Mutex::new(None);

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(120)).build()
}

fn http_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(c, r) => format!("Google respondeu {c}: {}", r.into_string().unwrap_or_default().chars().take(200).collect::<String>()),
        o => format!("Sem conexão com o Google ({o})"),
    }
}

fn json_of(r: ureq::Response) -> Result<Value, String> {
    serde_json::from_str(&r.into_string().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

// ---------- codificação ----------

fn enc(s: &str) -> String {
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

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    o.push(v);
                    i += 3;
                    continue;
                }
                o.push(b'%');
            }
            b'+' => o.push(b' '),
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).to_string()
}

fn rand_b64(n: usize) -> String {
    let mut b = vec![0u8; n];
    let _ = getrandom::getrandom(&mut b);
    B64.encode(b)
}

// ---------- login ----------

/// Abre o navegador para o usuário entrar na conta e guarda o token. Bloqueia até terminar (use em thread).
pub fn connect() -> Result<String, String> {
    let (cid, secret) = client().ok_or("Falta o arquivo google_client.json (veja o README: Google Drive)")?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = rand_b64(64);
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let state = rand_b64(16);
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&access_type=offline&prompt=consent&state={}",
        enc(&cid), enc(&redirect), enc(SCOPE), challenge, enc(&state)
    );
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn();

    let start = Instant::now();
    let code = loop {
        if start.elapsed() > Duration::from_secs(240) {
            return Err("Tempo esgotado esperando o login no navegador".into());
        }
        match listener.accept() {
            Ok((mut s, _)) => {
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or("");
                let q = line.split_whitespace().nth(1).and_then(|p| p.split_once('?')).map(|x| x.1).unwrap_or("");
                let get = |k: &str| q.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| dec(v)));
                let page = |msg: &str| {
                    let body = format!("<html><head><meta charset=utf-8><title>Aurora</title></head><body style=\"font-family:Segoe UI,sans-serif;background:#0d0d18;color:#fff;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\"><div style=\"text-align:center\"><h1>Aurora</h1><p style=\"font-size:20px\">{msg}</p></div></body></html>");
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                };
                if let Some(e) = get("error") {
                    let _ = s.write_all(page("Login cancelado. Pode fechar esta janela.").as_bytes());
                    return Err(format!("Login cancelado ({e})"));
                }
                match (get("code"), get("state")) {
                    (Some(c), Some(st)) if st == state => {
                        let _ = s.write_all(page("Pronto! Conta conectada. Pode fechar esta janela e voltar ao Aurora.").as_bytes());
                        break c;
                    }
                    _ => {
                        let _ = s.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                    }
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(120)),
        }
    };

    let r = agent()
        .post("https://oauth2.googleapis.com/token")
        .send_form(&[("code", &code), ("client_id", &cid), ("client_secret", &secret), ("redirect_uri", &redirect), ("grant_type", "authorization_code"), ("code_verifier", &verifier)])
        .map_err(http_err)?;
    let v = json_of(r)?;
    let access = v["access_token"].as_str().ok_or("Resposta sem token de acesso")?.to_string();
    let refresh = v["refresh_token"].as_str().ok_or("Google não devolveu o token de renovação")?.to_string();
    let exp = v["expires_in"].as_u64().unwrap_or(3000);
    let email = agent()
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .set("Authorization", &format!("Bearer {access}"))
        .call()
        .ok()
        .and_then(|r| json_of(r).ok())
        .and_then(|u| u["email"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "conta Google".into());
    let saved = serde_json::json!({ "refresh_token": refresh, "email": email });
    std::fs::write(token_file(), saved.to_string()).map_err(|e| e.to_string())?;
    *ACCESS.lock().unwrap() = Some((access, Instant::now() + Duration::from_secs(exp.saturating_sub(60))));
    Ok(email)
}

fn access_token(force: bool) -> Result<String, String> {
    if !force {
        if let Some((t, until)) = ACCESS.lock().unwrap().as_ref() {
            if Instant::now() < *until {
                return Ok(t.clone());
            }
        }
    }
    let (cid, secret) = client().ok_or("Falta o arquivo google_client.json")?;
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(token_file()).map_err(|_| "Conta Google não conectada")?).map_err(|e| e.to_string())?;
    let refresh = saved["refresh_token"].as_str().ok_or("Conta Google não conectada")?.to_string();
    let r = agent()
        .post("https://oauth2.googleapis.com/token")
        .send_form(&[("client_id", &cid), ("client_secret", &secret), ("refresh_token", &refresh), ("grant_type", "refresh_token")])
        .map_err(|e| match e {
            ureq::Error::Status(400, _) | ureq::Error::Status(401, _) => "Acesso à conta expirou: conecte de novo em Configurações".to_string(),
            o => http_err(o),
        })?;
    let v = json_of(r)?;
    let t = v["access_token"].as_str().ok_or("Resposta sem token")?.to_string();
    let exp = v["expires_in"].as_u64().unwrap_or(3000);
    *ACCESS.lock().unwrap() = Some((t.clone(), Instant::now() + Duration::from_secs(exp.saturating_sub(60))));
    Ok(t)
}

// ---------- API do Drive ----------

fn call(method: &str, url: &str, ctype: Option<&str>, body: Option<&[u8]>) -> Result<ureq::Response, String> {
    for attempt in 0..2 {
        let tok = access_token(attempt == 1)?;
        let mut rq = agent().request(method, url).set("Authorization", &format!("Bearer {tok}"));
        if let Some(c) = ctype {
            rq = rq.set("Content-Type", c);
        }
        let res = match body {
            Some(b) => rq.send_bytes(b),
            None => rq.call(),
        };
        match res {
            Ok(r) => return Ok(r),
            Err(ureq::Error::Status(401, _)) if attempt == 0 => continue,
            Err(e) => return Err(http_err(e)),
        }
    }
    Err("Falha de autenticação".into())
}

#[derive(Clone, Debug)]
struct Remote {
    id: String,
    name: String,
    is_dir: bool,
    modified: SystemTime,
}

fn parse_time(s: &str) -> SystemTime {
    chrono::DateTime::parse_from_rfc3339(s).map(|d| d.into()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn fmt_time(t: SystemTime) -> String {
    let d: chrono::DateTime<chrono::Utc> = t.into();
    d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn list(parent: &str) -> Result<Vec<Remote>, String> {
    let mut out = vec![];
    let mut page = String::new();
    loop {
        let q = format!("'{parent}' in parents and trashed=false");
        let url = format!(
            "https://www.googleapis.com/drive/v3/files?q={}&fields={}&pageSize=1000{}",
            enc(&q),
            enc("nextPageToken,files(id,name,mimeType,modifiedTime)"),
            page
        );
        let v = json_of(call("GET", &url, None, None)?)?;
        for f in v["files"].as_array().cloned().unwrap_or_default() {
            out.push(Remote {
                id: f["id"].as_str().unwrap_or("").into(),
                name: f["name"].as_str().unwrap_or("").into(),
                is_dir: f["mimeType"].as_str() == Some(FOLDER),
                modified: parse_time(f["modifiedTime"].as_str().unwrap_or("")),
            });
        }
        match v["nextPageToken"].as_str() {
            Some(t) => page = format!("&pageToken={}", enc(t)),
            None => return Ok(out),
        }
    }
}

fn make_folder(parent: &str, name: &str) -> Result<String, String> {
    let body = serde_json::json!({ "name": name, "mimeType": FOLDER, "parents": [parent] }).to_string();
    let v = json_of(call("POST", "https://www.googleapis.com/drive/v3/files?fields=id", Some("application/json"), Some(body.as_bytes()))?)?;
    v["id"].as_str().map(|s| s.to_string()).ok_or_else(|| "Não consegui criar a pasta no Drive".into())
}

fn upload(parent: &str, name: &str, path: &Path, existing: Option<&str>, mtime: SystemTime) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut meta = serde_json::json!({ "modifiedTime": fmt_time(mtime) });
    if existing.is_none() {
        meta["name"] = name.into();
        meta["parents"] = serde_json::json!([parent]);
    }
    let boundary = format!("aurora{}", rand_b64(9).replace(['-', '_'], "x"));
    let mut body = Vec::with_capacity(data.len() + 512);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend_from_slice(&data);
    body.extend_from_slice(format!("\r\n--{boundary}--").as_bytes());
    let ct = format!("multipart/related; boundary={boundary}");
    match existing {
        Some(id) => call("PATCH", &format!("https://www.googleapis.com/upload/drive/v3/files/{id}?uploadType=multipart"), Some(&ct), Some(&body))?,
        None => call("POST", "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart", Some(&ct), Some(&body))?,
    };
    Ok(())
}

fn download(id: &str, to: &Path, mtime: SystemTime) -> Result<(), String> {
    let r = call("GET", &format!("https://www.googleapis.com/drive/v3/files/{id}?alt=media"), None, None)?;
    let mut data = Vec::new();
    r.into_reader().read_to_end(&mut data).map_err(|e| e.to_string())?;
    if let Some(p) = to.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(to, data).map_err(|e| e.to_string())?;
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(to) {
        let _ = f.set_modified(mtime);
    }
    Ok(())
}

fn mtime_of(p: &Path) -> SystemTime {
    std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn newer(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).map_or(false, |d| d > Duration::from_secs(2))
}

fn find_or_make(parent: &str, name: &str, create: bool) -> Result<Option<String>, String> {
    if let Some(f) = list(parent)?.into_iter().find(|f| f.is_dir && f.name == name) {
        return Ok(Some(f.id));
    }
    if create { make_folder(parent, name).map(Some) } else { Ok(None) }
}

fn walk_to(path: &[String], create: bool) -> Result<Option<String>, String> {
    let mut id = "root".to_string();
    for p in path {
        match find_or_make(&id, p, create)? {
            Some(n) => id = n,
            None => return Ok(None),
        }
    }
    Ok(Some(id))
}

fn push_dir(local: &Path, parent: &str) -> Result<usize, String> {
    let remote = list(parent)?;
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(local) else { return Ok(0) };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let same = remote.iter().find(|r| r.name == name);
        if p.is_dir() {
            let id = match same.filter(|r| r.is_dir) {
                Some(r) => r.id.clone(),
                None => make_folder(parent, &name)?,
            };
            n += push_dir(&p, &id)?;
        } else {
            let lm = mtime_of(&p);
            match same.filter(|r| !r.is_dir) {
                Some(r) if !newer(lm, r.modified) => {}
                Some(r) => {
                    upload(parent, &name, &p, Some(&r.id), lm)?;
                    n += 1;
                }
                None => {
                    upload(parent, &name, &p, None, lm)?;
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

fn pull_dir(parent: &str, local: &Path) -> Result<usize, String> {
    let mut n = 0;
    for r in list(parent)? {
        let p = local.join(&r.name);
        if r.is_dir {
            n += pull_dir(&r.id, &p)?;
        } else if !p.exists() || newer(r.modified, mtime_of(&p)) {
            download(&r.id, &p, r.modified)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Envia a pasta local para Drive/<caminho>, criando as pastas que faltarem. Devolve quantos arquivos subiram.
pub fn push(path: &[String], local: &Path) -> Result<usize, String> {
    let id = walk_to(path, true)?.ok_or("Pasta não criada")?;
    push_dir(local, &id)
}

/// Baixa Drive/<caminho> para a pasta local (só o que for mais novo). 0 se a pasta não existir na nuvem.
pub fn pull(path: &[String], local: &Path) -> Result<usize, String> {
    match walk_to(path, false)? {
        Some(id) => pull_dir(&id, local),
        None => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_coding_and_pkce() {
        assert_eq!(enc("a b&c/ü"), "a%20b%26c%2F%C3%BC");
        assert_eq!(dec("4%2F0Abc%2Bd+e"), "4/0Abc+d e");
        assert_eq!(dec(&enc("https://x.y/?a=1&b=2 ü")), "https://x.y/?a=1&b=2 ü");
        // vetor do RFC 7636
        let ch = B64.encode(Sha256::digest(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"));
        assert_eq!(ch, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(rand_b64(64).len() >= 80);
    }

    #[test]
    fn time_roundtrip() {
        let t = parse_time("2026-12-20T05:36:49.123Z");
        assert_eq!(fmt_time(t), "2026-12-20T05:36:49.123Z");
    }
}
