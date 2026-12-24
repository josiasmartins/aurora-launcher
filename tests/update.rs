//! A atualização do próprio Aurora acontece toda dentro do programa: notas da versão na tela, download,
//! conferência do hash e troca do executável. Um servidor local faz o papel do GitHub, e o teste roda uma
//! CÓPIA do aurora.exe, então o programa real nunca é trocado.
// a atualização automática ainda é só do Windows
#![cfg(windows)]
mod common;
use common::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;

const NEW_TAG: &str = "v99.0.0";

/// Servidor de mentira: /api (JSON da versão) e /exe (o programa novo). `digest` é o hash que ele anuncia.
fn fake_github(payload: Vec<u8>, digest: String) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let payload = Arc::new(payload);
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (payload, digest) = (payload.clone(), digest.clone());
            std::thread::spawn(move || {
                let mut s = s;
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body: Vec<u8> = if req.starts_with("GET /api") {
                    serde_json::json!({
                        "tag_name": NEW_TAG,
                        "body": "## What's new in 99.0.0\n\n- **Atualização** feita dentro do programa.\n- Segundo item",
                        "assets": [{
                            "name": "Aurora-portable.exe",
                            "browser_download_url": format!("http://127.0.0.1:{port}/exe"),
                            "digest": format!("sha256:{digest}"),
                            "size": payload.len()
                        }]
                    })
                    .to_string()
                    .into_bytes()
                } else {
                    payload.to_vec()
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            });
        }
    });
    format!("http://127.0.0.1:{port}/api")
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

struct Case {
    dir: PathBuf,
    exe: PathBuf,
    data: PathBuf,
}

fn case(name: &str) -> Case {
    let dir = std::env::temp_dir().join(format!("aurora-upd-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("config.toml"),
        "first_run_done = true\naccount_asked = true\n",
    )
    .unwrap();
    let exe = dir.join("Aurora.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_aurora"), &exe).unwrap();
    Case { dir, exe, data }
}

fn run(c: &Case, api: &str, script: &str) -> String {
    let _slot = Slot::take();
    let mut child = Command::new(&c.exe)
        .env("AURORA_DATA", &c.data)
        .env("AURORA_MUTE", "1")
        .env("AURORA_NOSPLASH", "1")
        .env("AURORA_LOG", "1")
        .env("AURORA_SCRIPT", script)
        .env("AURORA_SCRIPT_NOWAIT", "1")
        .env("AURORA_UPDATE_API", api)
        .env("AURORA_UPDATE_NORESTART", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(40);
    let log = c.data.join("debug.log");
    loop {
        let t = std::fs::read_to_string(&log).unwrap_or_default();
        if t.contains("script done") || std::time::Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return t;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

const OPEN: &str = "wait,wait,wait,settings,to:Nova versão,accept,wait,wait,wait";

#[test]
fn e2e_update_shows_what_changed_in_the_new_version() {
    if skip() {
        return;
    }
    let payload = b"MZ-new-aurora".to_vec();
    let api = fake_github(payload.clone(), sha(&payload));
    let c = case("notes");
    let log = run(&c, &api, &format!("{OPEN},back,back"));
    assert!(
        log.contains("screen update"),
        "A não abriu a tela de atualização\n{log}"
    );
    assert!(
        log.contains("update notes v99.0.0: 4 lines"),
        "as novidades não chegaram\n{log}"
    );
    // só olhar as novidades não troca nada
    assert_eq!(
        std::fs::read(&c.exe).unwrap().len(),
        std::fs::metadata(env!("CARGO_BIN_EXE_aurora")).unwrap().len() as usize
    );
    let _ = std::fs::remove_dir_all(&c.dir);
}

#[test]
fn e2e_update_opens_straight_from_the_home_screen_with_an_icon_button() {
    if skip() {
        return;
    }
    let payload = b"MZ-new-aurora".to_vec();
    let api = fake_github(payload.clone(), sha(&payload));
    let c = case("home");
    // sem passar pelas Configurações: ▲ ▲ chega no botão do topo e A abre a atualização
    let log = run(&c, &api, "wait,wait,wait,up,up,accept,wait,wait,wait,back");
    assert!(
        log.contains("update pill: Aurora v99.0.0 disponível"),
        "o botão não apareceu na tela inicial\n{log}"
    );
    assert!(
        log.contains("A = atualizar"),
        "o botão não recebeu o foco com ▲ ▲\n{log}"
    );
    assert!(
        log.contains("screen update"),
        "A no botão não abriu a atualização\n{log}"
    );
    assert!(log.contains("update notes v99.0.0"), "{log}");
    let _ = std::fs::remove_dir_all(&c.dir);
}

#[test]
fn e2e_update_downloads_checks_and_replaces_the_program_itself() {
    if skip() {
        return;
    }
    let mut payload = b"MZ".to_vec();
    payload.extend((0..300_000u32).map(|i| (i % 251) as u8));
    let api = fake_github(payload.clone(), sha(&payload));
    let c = case("apply");
    let log = run(&c, &api, &format!("{OPEN},accept,wait,wait,wait,wait,wait"));
    assert!(log.contains("update download v99.0.0"), "{log}");
    assert!(log.contains("update applied"), "{log}");
    assert_eq!(
        std::fs::read(&c.exe).unwrap(),
        payload,
        "o programa não foi trocado pelo novo"
    );
    let old = std::fs::read_dir(&c.dir)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("Aurora.old-"));
    assert!(old, "o programa antigo devia ficar ao lado até a próxima abertura");
    let _ = std::fs::remove_dir_all(&c.dir);
}

#[test]
fn e2e_update_with_a_wrong_hash_changes_nothing() {
    if skip() {
        return;
    }
    let payload = b"MZ-tampered".to_vec();
    let api = fake_github(payload, sha(b"outro conteudo"));
    let c = case("hash");
    let before = std::fs::read(&c.exe).unwrap();
    let log = run(&c, &api, &format!("{OPEN},accept,wait,wait,wait,wait,wait"));
    assert!(log.contains("update error"), "{log}");
    assert!(log.contains("não confere com o hash"), "{log}");
    assert!(!log.contains("update applied"), "{log}");
    assert_eq!(
        std::fs::read(&c.exe).unwrap(),
        before,
        "o programa foi trocado mesmo com hash errado"
    );
    let _ = std::fs::remove_dir_all(&c.dir);
}

#[test]
fn e2e_the_old_program_left_by_an_update_is_deleted_on_the_next_start() {
    if skip() {
        return;
    }
    let payload = b"MZ".to_vec();
    let api = fake_github(payload.clone(), sha(&payload));
    let c = case("cleanup");
    let leftover = c.dir.join("Aurora.old-1234.exe");
    std::fs::write(&leftover, b"x").unwrap();
    run(&c, &api, "wait,wait");
    assert!(!leftover.exists(), "o Aurora antigo não foi apagado");
    let _ = std::fs::remove_dir_all(&c.dir);
}
