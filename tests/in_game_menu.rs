//! Menu dentro do jogo (SELECT+START).
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ---- Menu em jogo (SELECT+START com o jogo aberto) ----

fn running_game_setup(tag: &'static str) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        library_setup(data, roms);
        let emu = data.join("emulators").join("mgba");
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(format!("{tag}_mGBA.exe"))).unwrap();
        std::fs::write(emu.join("sleep_ms.txt"), "60000").unwrap(); // o "jogo" fica aberto até o Aurora fechar
        let mut t = std::fs::read_to_string(data.join("config.toml")).unwrap();
        t += &format!(
            "[emu_manual]\nmgba = {:?}\n",
            emu.join(format!("{tag}_mGBA.exe")).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), t).unwrap();
    }
}

#[test]
fn e2e_in_game_menu_opens_and_closes_the_game() {
    if skip() {
        return;
    }
    // abre o jogo, aperta SELECT+START, escolhe "Fechar o jogo e voltar ao Aurora"
    let mut r = start_with(
        "pause-kill",
        "accept,hotkey,wait,wait,wait,down,accept",
        running_game_setup("pk"),
    );
    let log = wait_log(&mut r, "exited after", 40);
    assert!(log.contains("screen pause"), "o menu em jogo não abriu\n{log}");
}

/// Emuladores em tela cheia como o bsnes ficam "sempre por cima": o menu do Aurora tem que abrir acima deles, e
/// voltar a ser uma janela comum quando o jogo retoma.
#[test]
fn e2e_in_game_menu_opens_on_top_of_always_on_top_emulators_and_lets_go_after() {
    if skip() {
        return;
    }
    let mut r = start_with(
        "pause-top",
        "accept,hotkey,wait,wait,wait,back",
        running_game_setup("pt"),
    );
    let log = wait_log(&mut r, "script done", 30);
    assert!(log.contains("screen pause"), "{log}");
    assert!(
        log.contains("janela por cima de tudo = true"),
        "o menu abriu escondido atrás do jogo\n{log}"
    );
}

#[test]
fn e2e_in_game_menu_back_returns_to_the_game_without_closing_it() {
    if skip() {
        return;
    }
    let mut r = start_with(
        "pause-back",
        "accept,hotkey,wait,wait,wait,back",
        running_game_setup("pb"),
    );
    let log = wait_log(&mut r, "script done", 30);
    assert!(log.contains("screen pause"), "{log}");
    assert!(
        log.contains("act Back -> home"),
        "B no menu em jogo deveria voltar ao jogo\n{log}"
    );
    std::thread::sleep(Duration::from_millis(1500));
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(!log.contains("exited after"), "B só volta ao jogo, não fecha: {log}");
}
