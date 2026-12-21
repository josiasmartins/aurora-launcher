//! Cada emulador abre com a linha de comando certa e fica pronto sem janelas.
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn has(args: &[String], want: &[&str]) {
    for w in want {
        assert!(
            args.iter().any(|a| a == w || a.ends_with(w)),
            "faltou {w:?} nos argumentos: {args:?}"
        );
    }
}

macro_rules! plain_emu {
    ($fn:ident, $emu:expr, $exe:expr, $folder:expr, $rom:expr, $want:expr) => {
        #[test]
        fn $fn() {
            if skip() {
                return;
            }
            static C: Case = Case {
                emu: $emu,
                exe: $exe,
                folder: $folder,
                rom: $rom,
            };
            let (_r, args, _) = launch_case(stringify!($fn), &C, |_, _, _| {});
            has(&args, &$want);
        }
    };
}

plain_emu!(
    e2e_emu_mgba_opens_the_game_fullscreen,
    "mgba",
    "mGBA.exe",
    "GBA",
    "Jogo.gba",
    ["-f", "Jogo.gba"]
);

plain_emu!(
    e2e_emu_ppsspp_opens_the_game_fullscreen,
    "ppsspp",
    "PPSSPPWindows64.exe",
    "PSP",
    "Jogo.iso",
    ["--fullscreen", "Jogo.iso"]
);

plain_emu!(
    e2e_emu_azahar_opens_the_game_fullscreen,
    "azahar",
    "azahar.exe",
    "3DS",
    "Jogo.3ds",
    ["-f", "Jogo.3ds"]
);

plain_emu!(
    e2e_emu_melonds_opens_the_game_fullscreen,
    "melonds",
    "melonDS.exe",
    "NDS",
    "Jogo.nds",
    ["-f", "Jogo.nds"]
);

plain_emu!(
    e2e_emu_flycast_opens_the_game,
    "flycast",
    "flycast.exe",
    "DREAMCAST",
    "Jogo.gdi",
    ["Jogo.gdi"]
);

plain_emu!(
    e2e_emu_eden_opens_the_game_fullscreen,
    "eden",
    "eden.exe",
    "SWITCH",
    "Jogo.nsp",
    ["-g", "-f", "Jogo.nsp"]
);

#[test]
fn e2e_emu_rpcs3_opens_without_its_own_window() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "rpcs3",
        exe: "rpcs3.exe",
        folder: "PS3",
        rom: "Jogo.iso",
    };
    let (_r, args, _) = launch_case("rpcs3-args", &C, rpcs3_with_firmware);
    has(&args, &["--no-gui", "Jogo.iso"]);
}

plain_emu!(
    e2e_emu_dolphin_answers_its_questions_by_command_line,
    "dolphin",
    "Dolphin.exe",
    "GAMECUBE",
    "Jogo.iso",
    [
        "Dolphin.Analytics.PermissionAsked=True",
        "Dolphin.Analytics.Enabled=False",
        "Dolphin.Interface.ConfirmStop=False",
        "-b",
        "-e",
        "Jogo.iso",
        "Dolphin.Display.Fullscreen=True"
    ]
);

#[test]
fn e2e_emu_rpcs3_never_shows_its_welcome_and_firmware_boxes() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "rpcs3",
        exe: "rpcs3.exe",
        folder: "PS3",
        rom: "Jogo.iso",
    };
    let (_r, _, emu) = launch_case("rpcs3-quiet", &C, rpcs3_with_firmware);
    let ini = std::fs::read_to_string(emu.join("GuiConfigs/CurrentSettings.ini")).unwrap();
    assert!(
        ini.contains("infoBoxEnabledWelcome=false") || ini.contains("infoBoxEnabledWelcome = false"),
        "{ini}"
    );
    assert!(
        ini.contains("infoBoxEnabledInstallPUP=false") || ini.contains("infoBoxEnabledInstallPUP = false"),
        "{ini}"
    );
}

#[test]
fn e2e_emu_duckstation_gets_the_ps1_bios_from_the_games_folder() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "duckstation",
        exe: "duckstation-qt-x64-ReleaseLTCG.exe",
        folder: "PS1",
        rom: "Jogo.chd",
    };
    let (_r, args, emu) = launch_case("duck", &C, |_, roms, emu| {
        std::fs::write(emu.join("portable.txt"), "").unwrap();
        std::fs::create_dir_all(roms.join("BIOS")).unwrap();
        std::fs::write(roms.join("BIOS/scph1001.bin"), vec![0u8; 512 * 1024]).unwrap();
    });
    has(&args, &["-batch", "-fullscreen", "--", "Jogo.chd"]);
    assert!(
        emu.join("bios/scph1001.bin").is_file(),
        "a BIOS não foi copiada: o DuckStation mostraria uma janela de erro"
    );
    let ini = std::fs::read_to_string(emu.join("settings.ini")).unwrap();
    assert!(
        ini.contains("[Pad1]") && ini.contains("SDL-0/"),
        "controle não configurado\n{ini}"
    );
}

#[test]
fn e2e_emu_vita3k_is_prepared_and_gets_the_game_to_run() {
    if skip() {
        return;
    }
    fn sfo(pairs: &[(&str, &str)]) -> Vec<u8> {
        let (mut keys, mut data, mut table) = (vec![], vec![], vec![]);
        for (k, v) in pairs {
            table.extend((keys.len() as u16).to_le_bytes());
            table.extend(0x0204u16.to_le_bytes());
            table.extend((v.len() as u32 + 1).to_le_bytes());
            table.extend((v.len() as u32 + 1).to_le_bytes());
            table.extend((data.len() as u32).to_le_bytes());
            keys.extend(k.bytes().chain([0]));
            data.extend(v.bytes().chain([0]));
        }
        let key_at = 20 + table.len() as u32;
        let mut out = b"\0PSF".to_vec();
        for n in [0x101u32, key_at, key_at + keys.len() as u32, pairs.len() as u32] {
            out.extend(n.to_le_bytes());
        }
        out.extend(table);
        out.extend(keys);
        out.extend(data);
        out
    }
    static C: Case = Case {
        emu: "vita3k",
        exe: "Vita3K.exe",
        folder: "PSVITA",
        rom: "",
    };
    let (_r, args, emu) = launch_case("vita", &C, |_, roms, emu| {
        let pref = emu.join("dados");
        std::fs::create_dir_all(pref.join("vs0/vsh")).unwrap(); // firmware já instalado
        std::fs::create_dir_all(pref.join("sa0/data")).unwrap();
        let g = roms.join("PSVITA/GRAVITY RUSH");
        std::fs::create_dir_all(g.join("sce_sys")).unwrap();
        std::fs::write(g.join("eboot.bin"), b"x").unwrap();
        std::fs::write(
            g.join("sce_sys/param.sfo"),
            sfo(&[("TITLE_ID", "PCSA00011"), ("TITLE", "GRAVITY RUSH")]),
        )
        .unwrap();
    });
    has(&args, &["--frontend", "sdl", "-F", "GRAVITY RUSH"]);
    let cfg = std::fs::read_to_string(emu.join("config.yml")).unwrap();
    assert!(
        cfg.contains("initial-setup: true") && cfg.contains("pref-path"),
        "o assistente do Vita3K ia aparecer\n{cfg}"
    );
}
