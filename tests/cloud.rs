//! Nuvem pelos botões manuais e "Atualizar biblioteca".
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Ponta a ponta do SAVE com o exe real: abre o jogo (emulador de mentira grava um save ao lado da ROM),
/// confere que o save subiu sozinho para a pasta da nuvem; depois simula um PC novo (apaga o save local),
/// abre o Aurora de novo e confere que o save volta sozinho.
#[test]
fn a_game_save_goes_to_the_cloud_by_itself_and_comes_back_on_a_new_pc() {
    if skip() {
        return;
    }
    let script = "settings,back,settings,back,tabnext,tabprev,settings,back,accept";
    let mut cloud = PathBuf::new();
    let mut rom = PathBuf::new();
    let mut run = start_with("save", script, |data, roms| {
        cloud = data.parent().unwrap().join("OneDrive");
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        rom = roms.join("GBA").join("Jogo de Teste (USA).gba");
        std::fs::write(&rom, b"rom").unwrap();
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_dir = {:?}\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            cloud.to_string_lossy(), roms.to_string_lossy(), fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    let sav = rom.with_extension("sav");
    let in_cloud =
        |c: &PathBuf| walkdir_find(c, "Jogo de Teste (USA).sav").map(|p| std::fs::read(p).unwrap_or_default());
    // 1) o jogo roda, grava o save, e o Aurora o envia para a nuvem sem ninguém pedir
    wait_until(30, "o save chegar na pasta da nuvem", || {
        in_cloud(&cloud).as_deref() == Some(b"SAVE".as_slice())
    });
    assert!(sav.exists());
    // 2) PC novo: some o save local, o Aurora é reaberto (sem roteiro) e baixa da nuvem sozinho
    let _ = run.child.kill();
    let _ = run.child.wait();
    std::fs::remove_file(&sav).unwrap();
    run.child = spawn(&run.data, "");
    wait_until(30, "o save voltar da nuvem", || {
        std::fs::read(&sav).is_ok_and(|b| b == b"SAVE")
    });
    assert!(!run.data.join("crash.log").exists());
}

// ---- Nuvem pelos botões manuais, e "Atualizar biblioteca" ----

fn cloud_setup(auto: bool) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        let cloud = data.parent().unwrap().join("OneDrive");
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).gba"), b"rom").unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).sav"), b"LOCAL").unwrap();
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_auto = {auto}\ncloud_dir = {:?}\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            cloud.to_string_lossy(), roms.to_string_lossy(), fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    }
}

#[test]
fn e2e_cloud_buttons_send_and_get_the_saves_by_hand() {
    if skip() {
        return;
    }
    let mut r = start_with(
        "cloud-manual",
        "settings,to:Enviar saves,accept,wait,wait,wait,wait",
        cloud_setup(false),
    );
    let cloud = r.data.parent().unwrap().join("OneDrive");
    let sav = r.data.parent().unwrap().join("roms/GBA/Jogo (USA).sav");
    wait_until(20, "o save subir pelo botão 'Enviar saves'", || {
        walkdir_find(&cloud, "Jogo (USA).sav").is_some()
    });
    // some o save local; o outro botão traz de volta
    let _ = r.child.kill();
    let _ = r.child.wait();
    std::fs::remove_file(&sav).unwrap();
    r.child = spawn(&r.data, "settings,to:Baixar da nuvem,accept,wait,wait,wait,wait");
    wait_until(20, "o save voltar pelo botão 'Baixar da nuvem'", || {
        std::fs::read(&sav).is_ok_and(|b| b == b"LOCAL")
    });
}

#[test]
fn e2e_automatic_cloud_off_keeps_saves_local() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-off", "accept", cloud_setup(false));
    wait_log(&mut r, "exited after", 30);
    std::thread::sleep(Duration::from_millis(1500));
    let cloud = r.data.parent().unwrap().join("OneDrive");
    assert!(
        walkdir_find(&cloud, "Jogo (USA).sav").is_none(),
        "com a sincronização desligada nada deveria subir sozinho"
    );
}

#[test]
fn e2e_update_library_finds_games_added_while_open() {
    if skip() {
        return;
    }
    let mut r = start_with(
        "rescan",
        "settings,to:Atualizar biblioteca,wait,wait,wait,wait,accept,wait,wait,wait,wait,wait,wait,back",
        library_setup,
    );
    let roms = r.data.parent().unwrap().join("roms");
    wait_log(&mut r, "screen settings", 20);
    std::fs::write(roms.join("GBA/Delta (USA).gba"), b"rom").unwrap(); // chegou um jogo novo enquanto o Aurora está aberto
    wait_log(&mut r, "script done", 30);
    wait_until(10, "o jogo novo entrar na biblioteca", || {
        std::fs::read_to_string(r.data.join("library.json")).is_ok_and(|l| l.contains("Delta"))
    });
}

// ---- Dropbox como segundo serviço de nuvem ----

/// Duas nuvens de mentira (OneDrive e Dropbox) e um jogo com save; `start` é o serviço em uso ao abrir.
fn two_clouds_setup(start: &'static str) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        let base = data.parent().unwrap();
        for n in ["OneDrive", "Dropbox"] {
            std::fs::create_dir_all(base.join(n)).unwrap();
        }
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).gba"), b"rom").unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).sav"), b"LOCAL").unwrap();
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_auto = false\ncloud_dir = {:?}\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            base.join(start).to_string_lossy(), roms.to_string_lossy(), fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    }
}

/// Abre o Aurora com as duas nuvens de mentira visíveis para ele.
fn respawn_with_clouds(r: &mut Run, script: &str) {
    let _ = r.child.kill();
    let _ = r.child.wait();
    let base = r.data.parent().unwrap().to_path_buf();
    let (one, dbx) = (base.join("OneDrive"), base.join("Dropbox"));
    r.child = spawn_env(
        &r.data,
        script,
        &[
            ("AURORA_ONEDRIVE_DIR", one.to_str().unwrap()),
            ("AURORA_DROPBOX_DIR", dbx.to_str().unwrap()),
            ("AURORA_SCRIPT_NOWAIT", "1"),
        ],
    );
}

#[test]
fn e2e_cloud_dropbox_can_be_chosen_and_the_saves_go_there() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-dropbox", "", two_clouds_setup("OneDrive"));
    respawn_with_clouds(
        &mut r,
        "settings,to:Serviço de nuvem,right,wait,to:Enviar saves,accept,wait,wait,wait,wait",
    );
    let base = r.data.parent().unwrap().to_path_buf();
    wait_until(25, "o save subir para o Dropbox", || {
        walkdir_find(&base.join("Dropbox"), "Jogo (USA).sav").is_some()
    });
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(log.contains("cloud provider: Dropbox"), "{log}");
    assert!(
        walkdir_find(&base.join("OneDrive"), "Jogo (USA).sav").is_none(),
        "com o Dropbox escolhido nada devia ir para o OneDrive"
    );
    let cfg = std::fs::read_to_string(r.data.join("config.toml")).unwrap();
    assert!(cfg.contains("Dropbox"), "a escolha não foi gravada\n{cfg}");
}

#[test]
fn e2e_cloud_service_switches_back_and_forth_without_deleting_anything() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-switch", "", two_clouds_setup("Dropbox"));
    let base = r.data.parent().unwrap().to_path_buf();
    // um save que já estava no OneDrive não pode sumir ao trocar de serviço
    let antigo = base.join("OneDrive/Aurora/Saves/Game Boy Advance/Jogo/antigo.sav");
    std::fs::create_dir_all(antigo.parent().unwrap()).unwrap();
    std::fs::write(&antigo, b"OLD").unwrap();
    respawn_with_clouds(&mut r, "settings,to:Serviço de nuvem,left,wait,right,wait,back");
    let log = wait_log(&mut r, "script done", 30);
    let i = log.find("cloud provider: OneDrive").expect(&log);
    assert!(log[i..].contains("cloud provider: Dropbox"), "{log}");
    assert_eq!(
        std::fs::read(&antigo).unwrap(),
        b"OLD",
        "trocar de serviço apagou um save da nuvem"
    );
}

// ---- Serviço instalado mas sem login: o Aurora avisa ----

fn respawn_env(r: &mut Run, script: &str, env: &[(&str, &str)]) {
    let _ = r.child.kill();
    let _ = r.child.wait();
    let mut all = vec![("AURORA_SCRIPT_NOWAIT", "1")];
    all.extend_from_slice(env);
    r.child = spawn_env(&r.data, script, &all);
}

#[test]
fn e2e_cloud_dropbox_installed_but_not_signed_in_tells_what_to_do() {
    if skip() {
        return;
    }
    // Dropbox instalado, mas sem pasta sincronizada (a conta não foi conectada); nenhum outro serviço
    let mut r = start_with("cloud-login", "", |data, _| {
        std::fs::write(
            data.join("config.toml"),
            "first_run_done = true\naccount_asked = true\n",
        )
        .unwrap();
    });
    respawn_env(
        &mut r,
        "wait,wait,wait,wait,wait,wait,settings,to:Serviço de nuvem,right,wait,back",
        &[("AURORA_DROPBOX_INSTALLED", "1")],
    );
    let log = wait_log(&mut r, "script done", 30);
    assert!(
        log.contains("cloud row: Dropbox: abra o app e entre na sua conta"),
        "a linha não avisou\n{log}"
    );
    assert!(
        log.contains("cloud login needed: Dropbox"),
        "nenhum aviso na tela\n{log}"
    );
}

#[test]
fn e2e_cloud_a_working_service_still_warns_about_the_other_one() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-login2", "", two_clouds_setup("OneDrive"));
    let base = r.data.parent().unwrap().to_path_buf();
    // o Dropbox está instalado mas sem pasta: só o OneDrive funciona
    std::fs::remove_dir_all(base.join("Dropbox")).unwrap();
    respawn_env(
        &mut r,
        "wait,wait,settings,to:Serviço de nuvem,wait,back",
        &[
            ("AURORA_ONEDRIVE_DIR", base.join("OneDrive").to_str().unwrap()),
            ("AURORA_DROPBOX_INSTALLED", "1"),
        ],
    );
    let log = wait_log(&mut r, "script done", 30);
    assert!(log.contains("[OneDrive]"), "{log}");
    assert!(log.contains("Dropbox: abra o app e entre na sua conta"), "{log}");
}

#[test]
fn e2e_cloud_nothing_installed_says_so_without_asking_for_login() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-none", "", |data, _| {
        std::fs::write(
            data.join("config.toml"),
            "first_run_done = true\naccount_asked = true\n",
        )
        .unwrap();
    });
    respawn_env(&mut r, "wait,wait,settings,to:Serviço de nuvem,wait,back", &[]);
    let log = wait_log(&mut r, "script done", 30);
    assert!(log.contains("cloud row: Nenhum encontrado"), "{log}");
    assert!(!log.contains("cloud login needed"), "{log}");
}

/// O save chega na pasta da nuvem ENQUANTO o jogo ainda está aberto (não só quando ele fecha),
/// para o OneDrive/Dropbox já enxergar o arquivo na hora.
#[test]
fn e2e_cloud_save_reaches_the_folder_while_the_game_is_still_open() {
    if skip() {
        return;
    }
    let mut cloud = PathBuf::new();
    let mut r = start_with("cloud-live", "accept", |data, roms| {
        cloud = data.parent().unwrap().join("OneDrive");
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).gba"), b"rom").unwrap();
        // o Aurora fecha emuladores pelo nome do .exe: este teste usa um nome só dele
        let fake = data.join("cloud_live_fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        // o "jogo" fica aberto 25 s
        std::fs::write(data.join("sleep_ms.txt"), "25000").unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_dir = {:?}\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            cloud.to_string_lossy(), roms.to_string_lossy(), fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    wait_until(15, "o save chegar na nuvem com o jogo aberto", || {
        walkdir_find(&cloud, "Jogo (USA).sav").is_some()
    });
    // o arquivo aparece antes da linha no log: espera a linha em vez de ler o log uma vez só
    wait_until(10, "o registro do envio durante o jogo", || {
        std::fs::read_to_string(r.data.join("debug.log")).is_ok_and(|l| l.contains("cloud live:"))
    });
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(
        !log.contains("exited after"),
        "o jogo já tinha fechado: não prova nada\n{log}"
    );
    assert!(
        log.contains("cloud live:"),
        "o envio não veio do envio durante o jogo\n{log}"
    );
    let _ = r.child.kill();
}
