#![cfg(windows)]
//! Mapeamento do controle Xbox em cada emulador (só roda com o controle ligado).
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ---- Mapeamento do controle (só roda com um controle Xbox ligado) ----

fn xbox_pad_connected() -> bool {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    (0..4u32).any(|i| {
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        unsafe { XInputGetState(i, &mut st) == 0 }
    })
}

#[test]
fn e2e_pad_mgba_buttons_are_mapped_for_the_xbox_controller() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "mgba",
        exe: "mGBA.exe",
        folder: "GBA",
        rom: "Jogo.gba",
    };
    let (_r, _, emu) = launch_case("pad-mgba", &C, |_, _, emu| {
        std::fs::write(emu.join("portable.ini"), "").unwrap()
    });
    let ini = std::fs::read_to_string(emu.join("config.ini")).unwrap();
    assert!(
        ini.contains("[gba.input.SDLB]") && ini.contains("keyA=0") && ini.contains("keyStart=7"),
        "botões sem função no mGBA\n{ini}"
    );
    assert!(
        ini.contains("hat0Up=6") && ini.contains("hat0Left=5"),
        "o direcional ficaria sem função\n{ini}"
    );
}

#[test]
fn e2e_pad_dolphin_keyboard_pad_is_replaced_by_the_xbox_controller() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "dolphin",
        exe: "Dolphin.exe",
        folder: "GAMECUBE",
        rom: "Jogo.iso",
    };
    let (_r, _, emu) = launch_case("pad-dolphin", &C, |_, _, emu| {
        std::fs::write(emu.join("portable.txt"), "").unwrap();
        std::fs::create_dir_all(emu.join("User/Config")).unwrap();
        std::fs::write(
            emu.join("User/Config/GCPadNew.ini"),
            "[GCPad1]\nDevice = DInput/0/Keyboard Mouse\nButtons/A = `X`\n",
        )
        .unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("User/Config/GCPadNew.ini")).unwrap();
    assert!(
        ini.contains("Device = XInput/0/Gamepad") && ini.contains("Buttons/A = `Button A`"),
        "o Dolphin ficaria no teclado\n{ini}"
    );
}

#[test]
fn e2e_pad_rpcs3_player_one_is_moved_to_the_xbox_controller() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "rpcs3",
        exe: "rpcs3.exe",
        folder: "PS3",
        rom: "Jogo.iso",
    };
    let (_r, _, emu) = launch_case("pad-rpcs3", &C, |d, r, emu| {
        rpcs3_with_firmware(d, r, emu);
        let g = emu.join("config/input_configs/global");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("Default.yml"), "Player 1 Input:\n  Handler: SDL\n  Device: 'PS4 Controller'\n  Config:\n    Left Stick Left: LS X-\n  Buddy Device: \"\"\n").unwrap();
    });
    let y = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml")).unwrap();
    assert!(
        y.contains("Handler: XInput") && y.contains("Device: 'XInput Pad #1'"),
        "o controle do PS3 ficaria sem resposta\n{y}"
    );
}

#[test]
fn e2e_pad_rpcs3_fresh_install_gets_the_xbox_controller_config() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "rpcs3",
        exe: "rpcs3.exe",
        folder: "PS3",
        rom: "Jogo.iso",
    };
    // RPCS3 recém-instalado: só existe o gamecontrollerdb.txt, nenhum Default.yml (foi o que deixou o PS3 sem controle)
    let (_r, _, emu) = launch_case("pad-rpcs3-new", &C, |d, r, emu| {
        rpcs3_with_firmware(d, r, emu);
        std::fs::create_dir_all(emu.join("config/input_configs")).unwrap();
        std::fs::write(emu.join("config/input_configs/gamecontrollerdb.txt"), "x").unwrap();
    });
    let y = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml"))
        .expect("o Aurora não criou a configuração do controle");
    assert!(y.contains("Handler: XInput") && y.contains("Cross: A"), "{y}");
}

#[test]
fn e2e_pad_pcsx2_player_one_gets_the_xbox_controller_next_to_the_keyboard() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "pcsx2",
        exe: "pcsx2-qt.exe",
        folder: "PS2",
        rom: "Jogo.iso",
    };
    let (_r, _, emu) = launch_case("pad-pcsx2", &C, |_, _, emu| {
        std::fs::create_dir_all(emu.join("inis")).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(
            emu.join("inis/PCSX2.ini"),
            "[Pad1]\nType = DualShock2\nUp = Keyboard/Up\nCross = Keyboard/K\n",
        )
        .unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("inis/PCSX2.ini")).unwrap();
    assert!(
        ini.contains("Cross = SDL-0/A")
            && ini.contains("Up = SDL-0/DPadUp")
            && ini.contains("Cross = Keyboard/K")
            && ini.contains("Up = Keyboard/Up"),
        "o controle do PS2 ficaria sem resposta\n{ini}"
    );
    // o PCSX2 recusa ("Invalid binding") o que não segue a gramática dele; gatilhos e analógicos ficavam mortos
    assert_pcsx2_bindings_are_valid(&ini);
}

/// Gramática do PCSX2 (conferida no emulog do PCSX2 2.8.2): `Keyboard/Tecla` ou `SDL-n/Nome`, e o sinal do eixo
/// vem DEPOIS da barra (`SDL-0/+LeftTrigger`). `+SDL-0/LeftTrigger` é recusado.
fn assert_pcsx2_bindings_are_valid(ini: &str) {
    let mut in_pad = false;
    let mut axes = 0;
    for l in ini.lines() {
        if l.starts_with('[') {
            in_pad = l.trim() == "[Pad1]";
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if !in_pad || !v.contains('/') {
            continue;
        }
        let (dev, name) = v.split_once('/').unwrap();
        let dev_ok = dev == "Keyboard"
            || dev
                .strip_prefix("SDL-")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let name = name.strip_prefix(['+', '-']).unwrap_or(name);
        assert!(
            dev_ok && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()),
            "{k} = {v}: o PCSX2 recusa isto ('Invalid binding') e o botão fica morto\n{ini}"
        );
        if v.contains("/+") || v.contains("/-") {
            axes += 1;
        }
    }
    assert!(
        axes >= 10,
        "faltam gatilhos e analógicos (só {axes} eixos ligados)\n{ini}"
    );
}

#[test]
fn e2e_pad_pcsx2_repairs_the_triggers_and_sticks_the_old_aurora_wrote_wrong() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "pcsx2",
        exe: "pcsx2-qt.exe",
        folder: "PS2",
        rom: "Jogo.iso",
    };
    // o PCSX2.ini de verdade do usuário (Aurora 1.4.23): botões certos, gatilhos e analógicos com o sinal na frente
    let real = "[Pad1]\nType = DualShock2\nUp = SDL-0/DPadUp\nCross = SDL-0/FaceSouth\nL1 = SDL-0/LeftShoulder\n\
                L2 = +SDL-0/LeftTrigger\nR2 = +SDL-0/RightTrigger\nLUp = -SDL-0/LeftY\nLRight = +SDL-0/LeftX\n\
                LDown = +SDL-0/LeftY\nLLeft = -SDL-0/LeftX\nRUp = -SDL-0/RightY\nRRight = +SDL-0/RightX\n\
                RDown = +SDL-0/RightY\nRLeft = -SDL-0/RightX\n";
    let (_r, _, emu) = launch_case("pad-pcsx2-old", &C, move |_, _, emu| {
        std::fs::create_dir_all(emu.join("inis")).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("inis/PCSX2.ini"), real).unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("inis/PCSX2.ini")).unwrap();
    assert!(
        ini.contains("L2 = SDL-0/+LeftTrigger") && ini.contains("LUp = SDL-0/-LeftY"),
        "{ini}"
    );
    assert!(ini.contains("Cross = SDL-0/FaceSouth"), "o resto fica como está\n{ini}");
    assert_pcsx2_bindings_are_valid(&ini);
}

// ---- Controle: configuração antiga e mapeamento do próprio usuário ----

#[test]
fn e2e_pad_mgba_old_config_with_only_buttons_gets_the_dpad_without_losing_the_buttons() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    // era o que o Aurora 1.4.23 deixava: só botões, e a seta parava de funcionar
    static C: Case = Case {
        emu: "mgba",
        exe: "mGBA.exe",
        folder: "GBA",
        rom: "Jogo.gba",
    };
    let (_r, _, emu) = launch_case("pad-mgba-old", &C, |_, _, emu| {
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(
            emu.join("config.ini"),
            "[gba.input.SDLB]\nkeyL=4\nkeyR=5\nkeyB=1\nkeySelect=6\nkeyA=0\nkeyStart=7\n\n[ports.qt]\nfullscreen=1\n",
        )
        .unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("config.ini")).unwrap();
    for k in [
        "hat0Up=6",
        "hat0Right=4",
        "hat0Down=7",
        "hat0Left=5",
        "keyA=0",
        "keyStart=7",
        "fullscreen=1",
    ] {
        assert!(ini.contains(k), "faltou {k}\n{ini}");
    }
    assert!(!ini.contains("axis"), "o Game Boy não tem analógico\n{ini}");
}

#[test]
fn e2e_pad_mgba_users_own_mapping_is_left_alone() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "mgba",
        exe: "mGBA.exe",
        folder: "GBA",
        rom: "Jogo.gba",
    };
    let mine = "[gba.input.SDLB]\nkeyA=3\nhat0Up=7\n";
    let (_r, _, emu) = launch_case("pad-mgba-mine", &C, move |_, _, emu| {
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("config.ini"), mine).unwrap();
    });
    let after = std::fs::read_to_string(emu.join("config.ini")).unwrap();
    // o do controle fica igual; o teclado, que ele não tinha mapeado, entra num bloco separado
    assert!(
        after.starts_with(mine.trim()),
        "o mapeamento do usuário foi alterado: {after}"
    );
    assert!(after.contains("[gba.input.QT_K]"), "{after}");
    assert_eq!(after.matches("[gba.input.SDLB]").count(), 1, "{after}");
}

#[test]
fn e2e_pad_pcsx2_users_own_controller_mapping_is_left_alone() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "pcsx2",
        exe: "pcsx2-qt.exe",
        folder: "PS2",
        rom: "Jogo.iso",
    };
    let (_r, _, emu) = launch_case("pad-pcsx2-mine", &C, |_, _, emu| {
        std::fs::create_dir_all(emu.join("inis")).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(
            emu.join("inis/PCSX2.ini"),
            "[Pad1]\nType = DualShock2\nUp = SDL-1/DPadUp\nCross = SDL-1/B\n",
        )
        .unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("inis/PCSX2.ini")).unwrap();
    assert!(
        ini.contains("Cross = SDL-1/B") && ini.contains("Up = SDL-1/DPadUp") && !ini.contains("SDL-0/A"),
        "o mapeamento do usuário foi alterado\n{ini}"
    );
}

#[test]
fn e2e_pad_rpcs3_users_own_player_one_on_xinput_is_not_rewritten() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case {
        emu: "rpcs3",
        exe: "rpcs3.exe",
        folder: "PS3",
        rom: "Jogo.iso",
    };
    let mine =
        "Player 1 Input:\n  Handler: XInput\n  Device: 'XInput Pad #1'\n  Config:\n    Cross: X\n    Circle: B\n";
    let (_r, _, emu) = launch_case("pad-rpcs3-mine", &C, move |d, r, emu| {
        rpcs3_with_firmware(d, r, emu);
        let g = emu.join("config/input_configs/global");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("Default.yml"), mine).unwrap();
    });
    let y = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml")).unwrap();
    assert_eq!(y.trim(), mine.trim(), "o mapeamento do usuário foi alterado");
}
