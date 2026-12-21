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
