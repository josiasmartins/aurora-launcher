//! Visual C++: o Aurora abre sem ele, e quando um emulador precisa, um botão baixa, instala e segue sozinho.
//! "Windows limpo" = AURORA_SYSTEM32 apontando para uma pasta vazia; a Microsoft = um servidor local que entrega o
//! emulador de mentira fazendo papel de instalador (nada é instalado no PC de quem roda o teste).
// o Visual C++ é só do Windows
#![cfg(windows)]
mod common;
use common::*;
use std::io::{Read, Write};
use std::path::PathBuf;

/// Servidor local com o "instalador"; devolve o endereço.
fn server() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let body = std::fs::read(env!("CARGO_BIN_EXE_fakeemu")).unwrap();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { break };
            let mut req = [0u8; 2048];
            let _ = s.read(&mut req);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
        }
    });
    format!("http://127.0.0.1:{port}/vc_redist.x64.exe")
}

/// Um PSP com o emulador instalado, num Windows sem o Visual C++. `extra` acrescenta variáveis de ambiente.
fn clean_pc(name: &str, script: &str, url: &str, extra: &[(&str, &str)]) -> Run {
    let exe = format!("{}_PPSSPPWindows64.exe", name.replace('-', "_"));
    let (url, extra) = (url.to_string(), extra.to_vec());
    start_env(name, script, move |data, roms| {
        let emu = data.join("emulators").join("ppsspp");
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(&exe)).unwrap();
        std::fs::create_dir_all(roms.join("PSP")).unwrap();
        std::fs::write(roms.join("PSP").join("Jogo.iso"), b"x").unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n\n[emu_manual]\nppsspp = {:?}\n",
            roms.to_string_lossy(),
            emu.join(&exe).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
        let system = data.join("system32-limpo");
        std::fs::create_dir_all(&system).unwrap();
        let mut env = vec![
            ("AURORA_SYSTEM32".to_string(), system.to_string_lossy().to_string()),
            ("AURORA_VCREDIST_URL".to_string(), url),
        ];
        env.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        env
    })
}

fn game_args(r: &Run) -> PathBuf {
    r.data.join("emulators").join("ppsspp").join("args.txt")
}

#[test]
fn e2e_runtime_is_installed_with_one_button_and_the_game_opens_by_itself() {
    if skip() {
        return;
    }
    let mut r = clean_pc("vc-install", "accept,accept", &server(), &[]);
    let log = wait_log(&mut r, "exited after", 60);
    assert!(log.contains("runtime missing for PPSSPP"), "{log}");
    assert!(log.contains("-> runtime"), "a tela do programa apareceu\n{log}");
    assert!(log.contains("runtime installed"), "{log}");
    // o jogo abriu sozinho, sem o usuário apertar mais nada
    let args = std::fs::read_to_string(game_args(&r)).unwrap();
    assert!(args.contains("Jogo.iso"), "{args}");
    assert!(
        !r.data.join("runtime/vc_redist.x64.exe").exists(),
        "o instalador baixado não fica ocupando espaço"
    );
}

#[test]
fn e2e_runtime_screen_never_opens_the_emulator_and_b_goes_back() {
    if skip() {
        return;
    }
    let mut r = clean_pc("vc-later", "accept,back", &server(), &[]);
    let log = wait_log(&mut r, "act Back -> home", 30);
    assert!(log.contains("runtime missing"), "{log}");
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(
        !game_args(&r).exists(),
        "sem o programa o emulador não é aberto (daria a caixa do Windows)"
    );
    assert!(!r.data.join("runtime").exists(), "nada é baixado sem o usuário pedir");
}

#[test]
fn e2e_runtime_cancelled_install_explains_and_lets_the_user_try_again() {
    if skip() {
        return;
    }
    // 1602 = o usuário recusou; a tela fica, com a explicação, e A tenta de novo
    let script = format!("accept,accept,{},accept", vec!["wait"; 60].join(","));
    let mut r = clean_pc("vc-cancel", &script, &server(), &[("FAKE_VCREDIST_EXIT", "1602")]);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut log = String::new();
    while log.matches("runtime error").count() < 2 && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(200));
        log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    }
    assert_eq!(
        log.matches("runtime error").count(),
        2,
        "falhou, ficou na tela e tentou de novo\n{log}"
    );
    assert!(log.contains("cancelada"), "{log}");
    assert!(!game_args(&r).exists());
    assert!(alive_for(&mut r, 1));
}

#[test]
fn e2e_runtime_without_internet_shows_the_reason_and_keeps_running() {
    if skip() {
        return;
    }
    let mut r = clean_pc("vc-offline", "accept,accept", "http://127.0.0.1:9/nada", &[]);
    let log = wait_log(&mut r, "runtime error", 60);
    assert!(log.contains("Sem conexão"), "{log}");
    assert!(!game_args(&r).exists());
    assert!(alive_for(&mut r, 1));
}

#[test]
fn e2e_runtime_is_asked_before_installing_an_emulator_from_the_store() {
    if skip() {
        return;
    }
    let mut r = clean_pc("vc-store", "settings,to:Loja,accept,accept", &server(), &[]);
    let log = wait_log(&mut r, "-> runtime", 40);
    assert!(log.contains("runtime missing for"), "{log}");
}

/// Nomes das DLLs que o executável pede ao Windows para abrir (tabela de importação do formato PE).
fn imported_dlls(exe: &str) -> Vec<String> {
    let d = std::fs::read(exe).unwrap();
    let u16_at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]) as usize;
    let u32_at = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize;
    let pe = u32_at(0x3C);
    let (sections, opt_size) = (u16_at(pe + 6), u16_at(pe + 20));
    let opt = pe + 24;
    let import_rva = u32_at(opt + 112 + 8); // diretório 1 (imports) de um PE32+
    let offset = |rva: usize| {
        (0..sections)
            .map(|i| opt + opt_size + i * 40)
            .find_map(|s| {
                let (size, va, raw) = (u32_at(s + 8), u32_at(s + 12), u32_at(s + 20));
                (rva >= va && rva < va + size).then(|| raw + rva - va)
            })
            .expect("endereço fora das seções")
    };
    let mut out = vec![];
    let mut entry = offset(import_rva);
    loop {
        let name = u32_at(entry + 12);
        if name == 0 {
            break;
        }
        let start = offset(name);
        let len = d[start..].iter().position(|&b| b == 0).unwrap();
        out.push(String::from_utf8_lossy(&d[start..start + len]).to_lowercase());
        entry += 20;
    }
    out
}

#[test]
fn aurora_itself_opens_on_a_pc_without_visual_cpp() {
    let dlls = imported_dlls(env!("CARGO_BIN_EXE_aurora"));
    assert!(
        dlls.iter().any(|d| d == "kernel32.dll"),
        "a leitura da tabela funcionou: {dlls:?}"
    );
    let needs: Vec<&String> = dlls
        .iter()
        .filter(|d| d.starts_with("vcruntime") || d.starts_with("msvcp") || d.starts_with("api-ms-win-crt"))
        .collect();
    assert!(
        needs.is_empty(),
        "o Aurora.exe voltou a depender do Visual C++: {needs:?}"
    );
}
