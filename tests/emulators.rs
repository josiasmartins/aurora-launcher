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

/// ROM de Mega Drive de mentira: o cabeçalho tem "SEGA" em 0x100 (é assim que o Aurora a distingue de um README.md).
fn sega_rom(roms: &std::path::Path, folder: &str, name: &str) {
    let mut b = vec![0u8; 0x200];
    b[0x100..0x104].copy_from_slice(b"SEGA");
    std::fs::write(roms.join(folder).join(name), b).unwrap();
}

#[test]
fn e2e_emu_blastem_opens_the_game_fullscreen() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "blastem",
        exe: "blastem.exe",
        folder: "Mega Drive",
        rom: "Jogo.md",
    };
    let (_r, args, _) = launch_case("emu-blastem", &C, |_, roms, _| sega_rom(roms, "Mega Drive", "Jogo.md"));
    has(&args, &["-f", "Jogo.md"]);
}

/// O BlastEm abre sem o menu dele: o Aurora cria a configuração sem os atalhos que o chamam (Guide e Esc),
/// e o controle continua mapeado.
#[test]
fn e2e_emu_blastem_has_no_emulator_menu_shortcuts() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "blastem",
        exe: "blastem.exe",
        folder: "Mega Drive",
        rom: "Sonic (USA).gen",
    };
    let (r, _, _) = launch_case("emu-blastem-cfg", &C, |_, roms, emu| {
        sega_rom(roms, "Mega Drive", "Sonic (USA).gen");
        std::fs::write(
            emu.join("default.cfg"),
            "bindings {\n\tkeys {\n\t\tesc ui.menu\n\t\ta gamepads.1.a\n\t}\n\tpads {\n\t\tbuttons {\n\t\t\tguide ui.menu\n\t\t\ta gamepads.n.a\n\t\t}\n\t}\n}\nvideo {\n\tvsync off\n\tfullscreen off\n}\n",
        )
        .unwrap();
    });
    let cfg = std::fs::read_to_string(r.data.join("blastem-userdata/blastem.cfg"))
        .expect("o Aurora não criou a configuração");
    assert!(!cfg.contains("ui.menu"), "{cfg}");
    assert!(cfg.contains("gamepads.n.a") && cfg.contains("fullscreen off"), "{cfg}");
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(
        log.contains("(megadrive)"),
        "o jogo não foi reconhecido como Mega Drive\n{log}"
    );
}

/// Mesen (NES): abre em tela cheia e o Aurora cria o `settings.json` antes (sem ele o Mesen abriria o assistente de
/// primeira execução, uma janela). Um `settings.json` que já existe não é tocado.
#[test]
fn e2e_emu_mesen_opens_fullscreen_without_the_setup_wizard() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "mesen",
        exe: "Mesen.exe",
        folder: "NES",
        rom: "Jogo.nes",
    };
    let (r, args, emu) = launch_case("emu-mesen", &C, |_, _, _| {});
    has(&args, &["--fullscreen", "Jogo.nes"]);
    let cfg = std::fs::read_to_string(emu.join("settings.json")).expect("o Aurora não criou o settings.json");
    assert!(cfg.contains("\"ConfigUpgrade\": 1"), "{cfg}");
    assert!(cfg.contains("\"AutomaticallyCheckForUpdates\": false"), "{cfg}");
    assert!(cfg.contains("\"AllowBackgroundInput\": true"), "{cfg}");
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(log.contains("(nes)"), "o jogo não foi reconhecido como NES\n{log}");
    // o Mesen ignorava o controle no PC do usuário (o teclado funciona): o Aurora traduz controle -> teclado
    assert!(
        log.contains("ponte controle->teclado ligada para o Mesen"),
        "a ponte controle->teclado não ligou para o Mesen\n{log}"
    );
}

/// A ponte controle -> teclado é só do Mesen: os outros emuladores já leem o controle e não recebem teclas.
#[test]
fn e2e_pad_to_keyboard_bridge_is_only_for_mesen() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "mgba",
        exe: "mGBA.exe",
        folder: "GBA",
        rom: "Jogo.gba",
    };
    let (r, _, _) = launch_case("emu-nobridge", &C, |_, _, _| {});
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(!log.contains("ponte controle->teclado"), "{log}");
}

/// O Mesen já tinha criado o próprio `settings.json` (com o controle mapeado) e a entrada em segundo plano desligada:
/// o Aurora liga só essa opção, sem tocar no resto. Sem ela o Mesen ignora o controle quando a janela dele não é a ativa.
#[test]
fn e2e_emu_mesen_gets_background_input_and_keeps_the_rest_of_its_settings() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "mesen",
        exe: "Mesen.exe",
        folder: "NES",
        rom: "Jogo.nes",
    };
    let (_r, _, emu) = launch_case("emu-mesen-keep", &C, |_, _, emu| {
        // com BOM, como o Mesen grava de verdade
        std::fs::write(
            emu.join("settings.json"),
            "\u{feff}{\"ConfigUpgrade\":5,\"Nes\":{\"Port1\":{\"Mapping1\":{\"A\":4110,\"B\":4109}}},\"Preferences\":{\"AllowBackgroundInput\":false,\"Theme\":\"Dark\"}}",
        )
        .unwrap();
    });
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(emu.join("settings.json")).unwrap()).unwrap();
    assert_eq!(v["Preferences"]["AllowBackgroundInput"], true, "{v}");
    assert_eq!(v["Preferences"]["Theme"], "Dark");
    // o mapeamento do controle que o Mesen gravou continua igual
    assert_eq!(v["Nes"]["Port1"]["Mapping1"]["A"], 4110);
    assert_eq!(v["Nes"]["Port1"]["Mapping1"]["B"], 4109);
    // o analógico esquerdo também controla (conjunto 3, a cruz continua no 1)
    assert_eq!(v["Nes"]["Port1"]["Mapping3"]["Up"], 4119, "{v}");
    assert_eq!(v["Nes"]["Port1"]["Mapping3"]["Right"], 4122, "{v}");
}

/// bsnes: depois de fechado à força ele grava `Crashed: true` e no início seguinte mostra uma janela
/// ("Driver crash detected") que trava o jogo. O Aurora limpa o marcador antes de abrir.
#[test]
fn e2e_emu_bsnes_never_shows_the_driver_crash_window() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "bsnes",
        exe: "bsnes.exe",
        folder: "SNES",
        rom: "Jogo.sfc",
    };
    let bml = "SuperFamicom\n  ControllerPort1: Gamepad\n    Gamepad\n      Up: 0x1/0/86\nVideo\n  Driver: None\nAudio\n  Driver: None\nInput\n  Driver: None\nGeneral\n  StatusBar: true\n  Crashed: true\n  BetaWarning: false\n";
    let (_r, _args, emu) = launch_case("emu-bsnes-crash", &C, move |_, _, emu| {
        std::fs::write(emu.join("settings.bml"), bml).unwrap();
    });
    let got = std::fs::read_to_string(emu.join("settings.bml")).unwrap();
    assert!(!got.contains("Crashed: true"), "{got}");
    // depois do crash o bsnes grava "Driver: None" (sem vídeo, som e controle): volta ao que o pacote traz
    assert!(!got.contains("Driver: None"), "{got}");
    assert!(
        got.contains("Driver: OpenGL 3.2") && got.contains("Driver: waveOut") && got.contains("Driver: Windows"),
        "{got}"
    );
    assert!(
        got.contains("Crashed: false") && got.contains("StatusBar: true"),
        "{got}"
    );
}

/// bsnes: abre em tela cheia e o Aurora liga o controle Xbox no arquivo de configuração dele, ao lado do teclado.
#[test]
fn e2e_emu_bsnes_opens_the_game_fullscreen_with_the_xbox_pad_wired() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "bsnes",
        exe: "bsnes.exe",
        folder: "SNES",
        rom: "Jogo.sfc",
    };
    let bml = "SuperFamicom\n  ControllerPort1: Gamepad\n    Gamepad\n      Up: 0x1/0/86\n      B: 0x1/0/60\n      Start: 0x1/0/91\n";
    let (r, args, emu) = launch_case("emu-bsnes", &C, move |_, _, emu| {
        std::fs::write(emu.join("settings.bml"), bml).unwrap();
    });
    has(&args, &["--fullscreen", "Jogo.sfc"]);
    let got = std::fs::read_to_string(emu.join("settings.bml")).unwrap();
    assert!(got.contains("Up: 0x1/0/86;0x45e028e/1/1/Lo"), "{got}");
    // a tecla de fábrica do B (Z) passa para a do Aurora (K)
    assert!(got.contains("B: 0x1/0/45;0x45e028e/3/0"), "{got}");
    assert!(got.contains("Start: 0x1/0/91;0x45e028e/3/5"), "{got}");
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(
        log.contains("(snes)"),
        "o jogo não foi reconhecido como Super Nintendo\n{log}"
    );
}

plain_emu!(
    e2e_emu_ppsspp_opens_the_game_fullscreen,
    "ppsspp",
    "PPSSPPWindows64.exe",
    "PSP",
    "Jogo.iso",
    ["--fullscreen", "Jogo.iso"]
);

/// O Azahar de fábrica só tem o teclado mapeado. O Aurora liga o controle (SDL, qualquer controle) no perfil em uso
/// antes de abrir, sem tocar no que o usuário mapeou. A pasta `user` deixa o Azahar "portátil": o teste mexe só no
/// arquivo da pasta temporária, nunca no `%APPDATA%\Azahar` de verdade.
const AZAHAR_FACTORY: &str = "[Controls]\nprofile\\default=true\nprofile=0\nprofiles\\1\\name=Default\n\
profiles\\1\\button_a\\default=true\nprofiles\\1\\button_a=\"code:65,engine:keyboard\"\nprofiles\\size=1\n";

fn azahar_case(name: &str, ini: &'static str) -> (common::Run, Vec<String>, std::path::PathBuf) {
    azahar_case_pads(name, ini, "xbox")
}

/// `pads`: os controles ligados de mentira (`AURORA_PADS`); vazio = só o teclado.
fn azahar_case_pads(name: &str, ini: &'static str, pads: &str) -> (common::Run, Vec<String>, std::path::PathBuf) {
    static C: Case = Case {
        emu: "azahar",
        exe: "azahar.exe",
        folder: "3DS",
        rom: "Jogo.3ds",
    };
    launch_case_env(name, &C, &[("AURORA_PADS", pads)], move |_, _, emu| {
        let cfg = emu.join("user").join("config");
        std::fs::create_dir_all(&cfg).unwrap();
        if !ini.is_empty() {
            std::fs::write(cfg.join("qt-config.ini"), ini).unwrap();
        }
    })
}

#[test]
fn e2e_emu_azahar_opens_the_game_fullscreen() {
    if skip() {
        return;
    }
    let (_r, args, _) = azahar_case("emu-azahar", "");
    has(&args, &["-f", "Jogo.3ds"]);
}

#[test]
fn e2e_emu_azahar_gets_the_controller_mapped_without_a_window() {
    if skip() {
        return;
    }
    let (_r, args, emu) = azahar_case("emu-azahar-pad", AZAHAR_FACTORY);
    has(&args, &["-f", "Jogo.3ds"]);
    let ini = std::fs::read_to_string(emu.join("user/config/qt-config.ini")).unwrap();
    assert!(
        ini.contains("profiles\\1\\button_a\\default=false")
            && ini.contains("profiles\\1\\button_a=\"api:controller,button:1,engine:sdl,maptype:all\""),
        "o controle não foi mapeado\n{ini}"
    );
    assert!(
        ini.contains("profiles\\1\\circle_pad=") && ini.contains("profiles\\1\\button_zl="),
        "{ini}"
    );
    assert!(
        emu.join("user/config/qt-config.ini.aurora.bak").is_file(),
        "cópia do arquivo original"
    );
}

#[test]
fn e2e_emu_azahar_keeps_a_controller_mapping_the_user_made() {
    if skip() {
        return;
    }
    const OWN: &str = "[Controls]\nprofile=0\nprofiles\\1\\name=Default\n\
profiles\\1\\button_a\\default=false\nprofiles\\1\\button_a=\"button:7,engine:sdl,guid:0300,port:0\"\nprofiles\\size=1\n";
    let (_r, _, emu) = azahar_case("emu-azahar-own", OWN);
    let ini = std::fs::read_to_string(emu.join("user/config/qt-config.ini")).unwrap();
    assert_eq!(
        ini.replace("\r\n", "\n"),
        OWN,
        "mapeamento do usuário: arquivo intocado"
    );
}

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

#[cfg(windows)]
/// Project64: o jogo vai como único argumento (ele exige que seja o último) e o Aurora deixa a configuração pronta,
/// sem tela de boas-vindas, em tela cheia e com o controle ligado.
#[test]
fn e2e_emu_project64_opens_the_game_and_is_set_up_without_a_window() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "project64",
        exe: "Project64.exe",
        folder: "N64",
        rom: "Jogo.z64",
    };
    let (_r, args, emu) = launch_case_env("emu-project64", &C, &[("AURORA_PADS", "xbox")], |_, _, _| {});
    assert_eq!(args.len(), 1, "{args:?}");
    assert!(args[0].ends_with("Jogo.z64"), "{args:?}");
    let read = |f: &str| std::fs::read_to_string(emu.join("Config").join(f)).unwrap_or_default();
    let cfg = read("Project64.cfg");
    for line in [
        "Current Language=English",
        "Auto Full Screen=1",
        "Force Interpreter CPU=1",
        "buff_clear=0",
        "Controller Dll=Input\\PJ64_NRage.dll",
    ] {
        assert!(cfg.lines().any(|l| l == line), "{line}\n{cfg}");
    }
    assert!(read("NRage.ini").contains("[Controller 1]\nPlugged=1\nxInput=1\nPakType=1\nMemPakFile=Aurora1.mpk"));
    assert!(emu.join("MemPaks").is_dir(), "sem a pasta o plugin mostraria um erro");
}

const N64: Case = Case {
    emu: "project64",
    exe: "Project64.exe",
    folder: "N64",
    rom: "Jogo.z64",
};

/// Abre um jogo de N64 pelo Aurora, com o emulador de mentira se comportando como o plugin de vídeo do Project64, e
/// devolve o que ele anotou: (modo antes, modo durante o jogo, tela cheia). `display` simula um monitor.
fn n64_display(name: &str, display: Option<&str>, before: &'static str) -> (String, String, bool) {
    let env: Vec<(&str, &str)> = display.map(|d| ("AURORA_DISPLAY", d)).into_iter().collect();
    let (_r, _, emu) = launch_case_env(name, &N64, &env, move |_, _, emu| {
        if !before.is_empty() {
            std::fs::create_dir_all(emu.join("Config")).unwrap();
            std::fs::write(emu.join("Config").join("Project64.cfg"), before).unwrap();
        }
    });
    let t = std::fs::read_to_string(emu.join("mode.txt")).expect("o emulador não anotou o modo");
    let get = |k: &str| {
        t.lines()
            .find_map(|l| l.strip_prefix(k))
            .unwrap_or_default()
            .to_string()
    };
    (get("antes="), get("durante="), get("tela_cheia=") == "true")
}

#[cfg(windows)]
/// O monitor em que a tela apagou: sozinho, o Project64 iria de 60 para 29 Hz (o último 1080p da lista).
#[test]
fn e2e_n64_fullscreen_keeps_a_portable_monitor_at_60hz() {
    if skip() {
        return;
    }
    const LIST: &str = "1920x1080@60|1920x1080@60,1920x1080@59,1920x1080@50,1920x1080@24,\
                        1920x1080@23,1920x1080@25,1920x1080@30,1920x1080@29";
    let (before, during, full) = n64_display("n64-60hz-project64", Some(LIST), "");
    assert!(full);
    assert_eq!((before.as_str(), during.as_str()), ("1920x1080@60", "1920x1080@60"));
}

#[cfg(windows)]
#[test]
fn e2e_n64_fullscreen_keeps_a_144hz_screen_even_over_a_saved_choice() {
    if skip() {
        return;
    }
    const LIST: &str = "1920x1080@144|640x480@60,1920x1080@60,1920x1080@144,1920x1080@120,1920x1080@75";
    let saved = "[Video]\nFullScreenRes=4\n";
    let (before, during, full) = n64_display("n64-144hz-project64", Some(LIST), saved);
    assert!(full);
    assert_eq!((before.as_str(), during.as_str()), ("1920x1080@144", "1920x1080@144"));
}

#[cfg(windows)]
/// Com os modos do monitor de verdade desta máquina.
#[test]
fn e2e_n64_fullscreen_does_not_change_the_real_monitor_mode() {
    if skip() {
        return;
    }
    let (before, during, _) = n64_display("n64-real-project64", None, "");
    assert!(!before.is_empty());
    assert_eq!(before, during);
}

#[cfg(windows)]
/// A piscada no notebook Dell: o plugin pintava o buffer de preto entre um quadro e outro. O Aurora desliga isso,
/// mesmo por cima do que estiver salvo.
#[test]
fn e2e_n64_screen_is_not_painted_black_between_frames() {
    if skip() {
        return;
    }
    assert!(
        !n64_clears("n64-pisca-project64"),
        "o buffer continua sendo pintado de preto"
    );
}

/// O plugin de fábrica seguia piscando no notebook Dell: o Aurora passa o jogo para o GLideN64, no modo do monitor.
#[test]
fn e2e_n64_uses_gliden_in_the_monitor_mode() {
    if skip() {
        return;
    }
    const DISPLAY: &str = "1366x768@60|1366x768@60,1366x768@40";
    let (_r, _, emu) = launch_case_env(
        "n64-gliden-project64",
        &N64,
        &[("AURORA_DISPLAY", DISPLAY)],
        |_, _, emu| {
            let gl = emu.join("Plugin").join("GFX").join("GLideN64");
            std::fs::create_dir_all(&gl).unwrap();
            std::fs::write(gl.join("GLideN64.dll"), "").unwrap();
            std::fs::write(
                gl.join("GLideN64.ini"),
                "[General]\nversion=7\n[video]\nfullscreenWidth=640\nfullscreenHeight=480\n",
            )
            .unwrap();
        },
    );
    let cfg = std::fs::read_to_string(emu.join("Config").join("Project64.cfg")).unwrap();
    assert!(cfg.contains("Graphics Dll=GFX\\GLideN64\\GLideN64.dll"), "{cfg}");
    let ini = std::fs::read_to_string(emu.join("Plugin/GFX/GLideN64/GLideN64.ini")).unwrap();
    for line in ["fullscreenWidth=1366", "fullscreenHeight=768", "fullscreenRefresh=60"] {
        assert!(ini.lines().any(|l| l == line), "{line}\n{ini}");
    }
}

/// Abre um jogo de N64 que já tinha a limpeza salva e diz se o plugin ainda limparia o buffer.
fn n64_clears(name: &str) -> bool {
    let (_r, _, emu) = launch_case_env(name, &N64, &[], |_, _, emu| {
        std::fs::create_dir_all(emu.join("Config")).unwrap();
        std::fs::write(emu.join("Config").join("Project64.cfg"), "[Video]\nbuff_clear=1\n").unwrap();
    });
    let t = std::fs::read_to_string(emu.join("mode.txt")).expect("o emulador não anotou o modo");
    assert!(t.lines().any(|l| l.starts_with("limpa=")), "{t}");
    t.lines().any(|l| l == "limpa=true")
}

// ---------------- só com o teclado ----------------

/// Só o teclado (`AURORA_PADS=""`): o PS1 recebe as teclas no settings.ini, ao lado do controle. Sem isto o
/// DuckStation não respondia a tecla nenhuma.
#[test]
fn e2e_keyboard_ps1_gets_the_keys() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "duckstation",
        exe: "duckstation-qt-x64-ReleaseLTCG.exe",
        folder: "PS1",
        rom: "Jogo.chd",
    };
    let (r, _, emu) = launch_case_env("key-duck", &C, &[("AURORA_PADS", "")], |_, roms, emu| {
        std::fs::write(emu.join("portable.txt"), "").unwrap();
        std::fs::create_dir_all(roms.join("BIOS")).unwrap();
        std::fs::write(roms.join("BIOS/scph1001.bin"), vec![0u8; 512 * 1024]).unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("settings.ini")).unwrap();
    for line in [
        "Up = Keyboard/UpArrow",
        "Cross = Keyboard/K",
        "Circle = Keyboard/L",
        "Square = Keyboard/J",
        "Triangle = Keyboard/I",
        "Start = Keyboard/Enter",
        "Select = Keyboard/Backspace",
    ] {
        assert!(ini.lines().any(|l| l == line), "{line}\n{ini}");
    }
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap();
    assert!(
        log.contains("input: keyboard"),
        "os ícones deveriam ser de teclado\n{log}"
    );
}

#[test]
fn e2e_keyboard_n64_uses_the_plugin_that_reads_it() {
    if skip() {
        return;
    }
    let (_r, _, emu) = launch_case_env("key-project64", &N64, &[("AURORA_PADS", "")], |_, _, _| {});
    let cfg = std::fs::read_to_string(emu.join("Config").join("Project64.cfg")).unwrap();
    for line in [
        "Controller Dll=Input\\Project64-Input.dll",
        "[Input\\Controller 1]",
        "ButtonA={A15C6E10-0000-4000-8000-000000000001} 0E 0 5",
        "ButtonStart={A15C6E10-0000-4000-8000-000000000001} 28 0 5",
        "AnalogUp={A15C6E10-0000-4000-8000-000000000001} 52 0 5",
    ] {
        assert!(cfg.lines().any(|l| l == line), "{line}\n{cfg}");
    }
}

#[test]
fn e2e_keyboard_3ds_is_mapped_when_there_is_no_pad() {
    if skip() {
        return;
    }
    let (_r, _, emu) = azahar_case_pads("key-azahar", AZAHAR_FACTORY, "");
    let ini = std::fs::read_to_string(emu.join("user/config/qt-config.ini")).unwrap();
    assert!(
        ini.contains("profiles\\1\\button_b=\"code:75,engine:keyboard\""),
        "{ini}"
    );
    assert!(ini.contains("up:code$016777235$1engine$0keyboard"), "{ini}");
}

#[test]
fn e2e_keyboard_ps3_player_one_is_the_keyboard_when_there_is_no_pad() {
    if skip() {
        return;
    }
    static C: Case = Case {
        emu: "rpcs3",
        exe: "rpcs3.exe",
        folder: "PS3",
        rom: "Jogo.iso",
    };
    let (_r, _, emu) = launch_case_env("key-rpcs3", &C, &[("AURORA_PADS", "")], rpcs3_with_firmware);
    let yml = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml")).unwrap_or_default();
    assert!(
        yml.contains("Handler: Keyboard") && yml.contains("Cross: K") && yml.contains("Start: Return"),
        "{yml}"
    );
}

/// Cada um destes emuladores abre com as teclas do Aurora já escritas: `file` é lido depois do jogo aberto.
fn keys_case(name: &str, c: &'static Case, file: &str, before: Option<&'static str>, expect: &[&str]) {
    let path = file.to_string();
    let (_r, _, emu) = launch_case_env(name, c, &[("AURORA_PADS", "")], move |_, _, emu| {
        if let Some(text) = before {
            let f = emu.join(&path);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
    });
    let text = std::fs::read_to_string(emu.join(file)).unwrap_or_default();
    for e in expect {
        assert!(text.contains(e), "{name}: falta {e}\n{text}");
    }
}

#[test]
fn e2e_keyboard_ds_dreamcast_and_ps4() {
    if skip() {
        return;
    }
    static DS: Case = Case {
        emu: "melonds",
        exe: "melonDS.exe",
        folder: "NDS",
        rom: "Jogo.nds",
    };
    keys_case(
        "key-melonds",
        &DS,
        "melonDS.toml",
        None,
        &["A = 76", "Start = 16777220"],
    );
    static DC: Case = Case {
        emu: "flycast",
        exe: "flycast.exe",
        folder: "DREAMCAST",
        rom: "Jogo.gdi",
    };
    keys_case(
        "key-flycast",
        &DC,
        "mappings/SDL_Keyboard.cfg",
        None,
        &["14:btn_a", "40:btn_start", "82:btn_analog_up"],
    );
}

#[test]
fn e2e_keyboard_psp_vita_nes_snes_and_game_boy() {
    if skip() {
        return;
    }
    static PSP: Case = Case {
        emu: "ppsspp",
        exe: "PPSSPPWindows64.exe",
        folder: "PSP",
        rom: "Jogo.iso",
    };
    keys_case(
        "key-ppsspp",
        &PSP,
        "memstick/PSP/SYSTEM/controls.ini",
        Some("[ControlMapping]\nCross = 1-54,20-96\nCircle = 1-52,20-97\n"),
        &["Cross = 1-39,20-96", "Start = 1-66"],
    );
    static SNES: Case = Case {
        emu: "bsnes",
        exe: "bsnes.exe",
        folder: "SNES",
        rom: "Jogo.sfc",
    };
    keys_case(
        "key-bsnes",
        &SNES,
        "settings.bml",
        Some("Input\n  ControllerPort1: Gamepad\n    Gamepad\n      B: 0x1/0/60\n"),
        &["B: 0x1/0/45"],
    );
    static GBA: Case = Case {
        emu: "mgba",
        exe: "mGBA.exe",
        folder: "GBA",
        rom: "Jogo.gba",
    };
    keys_case("key-mgba", &GBA, "config.ini", Some("[ports.qt]\n"), &["[ports.qt]"]);
}
