//! Xbox 360: o jogo abre já entrando no perfil criado pelo Aurora.
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ---- Xbox 360: o jogo precisa abrir já ENTRANDO no perfil do jogador (nunca na tela "You are not signed in") ----

const XUID: &str = "E030000059B18391";

/// Os dois testes usam um `xenia_canary.exe`, e o Aurora fecha um emulador de mesmo nome que já esteja aberto:
/// juntos, um fecharia o jogo do outro. Rodam um de cada vez.
static ONE_XENIA: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn xenia_setup(data: &Path, roms: &Path, mapped: &str, profile_dirs: &[&str]) {
    let emu = data.join("emulators").join("xenia");
    std::fs::create_dir_all(&emu).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join("xenia_canary.exe")).unwrap();
    std::fs::write(emu.join("portable.txt"), "").unwrap();
    std::fs::write(
        emu.join("xenia-canary.config.toml"),
        "[Profiles]\nlogged_profile_slot_0_xuid = \"\"   # XUID do perfil do slot 0\nlogged_profile_slot_1_xuid = \"\"\nlogged_profile_slot_2_xuid = \"\"\nlogged_profile_slot_3_xuid = \"\"\n",
    )
    .unwrap();
    for p in profile_dirs {
        std::fs::create_dir_all(emu.join("content").join(p).join("FFFE07D1").join("00010000")).unwrap();
    }
    std::fs::create_dir_all(roms.join("XBOX360")).unwrap();
    std::fs::write(roms.join("XBOX360").join("Dantes Inferno.iso"), b"x").unwrap();
    let toml = format!(
        "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\nplayers = [\"Josias99\"]\nslot_player = [\"Josias99\", \"\", \"\", \"\"]\n\n[emu_manual]\nxenia = {:?}\n\n[xenia_profiles]\nJosias99 = \"{mapped}\"\n",
        roms.to_string_lossy(),
        emu.join("xenia_canary.exe").to_string_lossy()
    );
    std::fs::write(data.join("config.toml"), toml).unwrap();
}

fn slot0(data: &Path) -> String {
    let c = std::fs::read_to_string(data.join("emulators/xenia/xenia-canary.config.toml")).unwrap();
    c.lines()
        .find(|l| l.starts_with("logged_profile_slot_0_xuid"))
        .unwrap_or("")
        .to_string()
}

#[test]
fn e2e_xbox360_game_opens_signed_in_as_the_aurora_user() {
    if skip() {
        return;
    }
    let _one = ONE_XENIA.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = start_with("xbox-login", "accept", |d, r| xenia_setup(d, r, XUID, &[XUID]));
    let log = wait_log(&mut r, "exited after", 40);
    assert!(log.contains("launch Dantes Inferno"), "{log}");
    assert!(
        slot0(&r.data).contains(&format!("\"{XUID}\"")),
        "o jogo abriu sem entrar no perfil: {}",
        slot0(&r.data)
    );
}

#[test]
fn e2e_xbox360_never_opens_on_the_sign_in_screen_when_any_profile_exists() {
    if skip() {
        return;
    }
    let _one = ONE_XENIA.lock().unwrap_or_else(|e| e.into_inner());
    // o Aurora lembra de um perfil que sumiu da pasta; há outro lá: entra com ele em vez de abrir sem login
    let mut r = start_with("xbox-login-stale", "accept", |d, r| {
        xenia_setup(d, r, "E0300000DEADBEEF", &[XUID])
    });
    wait_log(&mut r, "exited after", 60);
    assert!(
        slot0(&r.data).contains(&format!("\"{XUID}\"")),
        "ficou sem login: {}",
        slot0(&r.data)
    );
}
