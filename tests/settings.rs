//! Configurações, pastas de jogos, jogos ocultos, conta e Loja.
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ---- Configurações, pastas, jogos ocultos, conta, Loja, PCSX2 ----

fn cfg_of(r: &Run) -> String {
    std::fs::read_to_string(r.data.join("config.toml")).unwrap_or_default()
}

#[test]
fn e2e_graphics_settings_are_saved() {
    if skip() {
        return;
    }
    let (r, st) = run_script(
        "gfx",
        "settings,to:resolução,right,right,to:renderizador,right,to:vsync,right,back",
    );
    let c = cfg_of(&r);
    let g = c.split("[gfx_global]").nth(1).expect(&c);
    let v = |k: &str| {
        g.lines()
            .find(|l| l.trim_start().starts_with(k))
            .map(|l| l.split('=').nth(1).unwrap().trim().to_string())
            .unwrap_or_default()
    };
    assert_ne!(v("res"), "0", "resolução mudou ao apertar → duas vezes\n{c}\n{st:#?}");
    assert_ne!(v("backend"), "0", "renderizador mudou\n{c}");
    assert_ne!(v("vsync"), "0", "vsync mudou\n{c}");
}

#[test]
fn e2e_the_window_fullscreen_toggle_is_saved() {
    if skip() {
        return;
    }
    // abre em tela cheia por padrão; o botão da Configuração tira e a escolha fica guardada
    let (r, _) = run_script("winfs", "settings,to:Aurora em tela cheia,accept,back");
    assert!(cfg_of(&r).contains("window_fullscreen = false"), "{}", cfg_of(&r));
    let (r, _) = run_script(
        "winfs2",
        "settings,to:Aurora em tela cheia,accept,to:Aurora em tela cheia,accept,back",
    );
    assert!(cfg_of(&r).contains("window_fullscreen = true"), "{}", cfg_of(&r));
}

#[test]
fn e2e_the_window_starts_fullscreen_by_default() {
    if skip() {
        return;
    }
    let (r, _) = run_script("fsdefault", "settings,back");
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(
        log.contains("fullscreen on start"),
        "a janela não pediu tela cheia ao abrir\n{log}"
    );
}

#[test]
fn e2e_removing_a_games_folder_empties_the_library() {
    if skip() {
        return;
    }
    // (sem jogos o roteiro para de andar: por isso se espera o resultado, não o fim do roteiro)
    let r = start_with("rmfolder", "settings,to:Pasta:,accept", library_setup);
    wait_until(20, "a pasta sair da configuração", || {
        cfg_of(&r).contains("rom_dirs = []")
    });
    wait_until(20, "a biblioteca ficar vazia", || {
        let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap_or_default();
        !lib.contains("Alpha")
    });
}

#[test]
fn e2e_adding_a_folder_opens_the_file_browser_and_back_returns() {
    if skip() {
        return;
    }
    let (_r, s) = run_script("addfolder", "settings,to:Adicionar pasta,accept,back,back");
    let screens: Vec<&str> = s.iter().map(|x| x.screen.as_str()).collect();
    let b = screens
        .iter()
        .position(|x| *x == "browser")
        .unwrap_or_else(|| panic!("{s:#?}"));
    assert_eq!(
        screens[b + 1],
        "settings",
        "B no seletor de pastas volta para Configurações"
    );
    assert_eq!(*screens.last().unwrap(), "home");
}

#[test]
fn e2e_hiding_a_game_and_showing_it_again() {
    if skip() {
        return;
    }
    // X abre as opções, "Ocultar da biblioteca" tira o jogo; em Configurações "Mostrar jogos ocultos" traz de volta
    let (r, s) = run_script("hide", "menu,to:Ocultar,accept,settings,to:ocultos,accept,back");
    let hide = s
        .iter()
        .find(|x| x.act == "Accept" && x.screen == "home")
        .unwrap_or_else(|| panic!("{s:#?}"));
    assert_eq!(hide.n, 3, "um jogo a menos na lista: {s:#?}");
    let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap();
    assert!(
        !lib.contains("\"hidden\": true") && !lib.contains("\"hidden\":true"),
        "voltou a aparecer: {lib}"
    );
}

#[test]
fn e2e_the_player_account_row_opens_the_name_keyboard() {
    if skip() {
        return;
    }
    let (_r, s) = run_script("player", "settings,to:Jogador 1,accept,back");
    assert!(s.iter().any(|x| x.screen == "osk"), "{s:#?}");
}

#[test]
fn e2e_the_store_opens_and_closes() {
    if skip() {
        return;
    }
    let (_r, s) = run_script("store", "settings,to:Loja,accept,back,back");
    assert!(s.iter().any(|x| x.screen == "store"), "{s:#?}");
    assert_eq!(s.last().unwrap().screen, "home");
}

#[test]
fn e2e_settings_are_grouped_in_sections_and_every_row_has_an_icon() {
    if skip() {
        return;
    }
    let (r, _) = run_script("setlayout", "settings,back");
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    let line = log
        .lines()
        .filter(|l| l.contains("settings layout"))
        .next_back()
        .unwrap_or_else(|| panic!("a Configuração não registrou o agrupamento\n{log}"));
    let layout = line.split("settings layout ").nth(1).unwrap();
    let (sections, icons) = layout.rsplit_once(" icons=").unwrap();
    assert_eq!(
        icons.trim(),
        "true",
        "a fonte de ícones do Windows não foi carregada: linhas sem ícone\n{line}"
    );
    let names: Vec<&str> = sections
        .split('|')
        .map(|s| s.split('=').next().unwrap())
        .filter(|n| *n != "Novidades")
        .collect();
    // uma seção por assunto, cada uma uma vez só e nesta ordem
    assert_eq!(
        names,
        [
            "Emuladores",
            "Jogadores",
            "Biblioteca de jogos",
            "Tela e desempenho",
            "Saves na nuvem",
            "Caminho dos emuladores",
            "Aurora"
        ],
        "{line}"
    );
}

#[test]
fn e2e_the_store_shows_the_icon_of_every_emulator() {
    if skip() {
        return;
    }
    let (r, _) = run_script("storeicons", "settings,to:Loja,accept,wait,wait,back,back");
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    // todos os emuladores da Loja (src/store.rs, PKGS) precisam ter o ícone carregado: "store icons N/N"
    let line = log
        .lines()
        .find_map(|l| l.strip_prefix("store icons "))
        .unwrap_or_else(|| panic!("a Loja não carregou os ícones\n{log}"));
    let (ok, all) = line.trim().split_once('/').expect("formato N/N");
    assert_eq!(ok, all, "a Loja ficou sem ícones de emulador\n{log}");
    assert!(all.parse::<usize>().unwrap() >= 17, "faltam emuladores na Loja: {line}");
}

#[test]
fn e2e_ps2_game_opens_with_the_bios_found_on_the_drive() {
    if skip() {
        return;
    }
    let mut r = start_with("ps2bios", "accept", |data, roms| {
        let emu = data.join("emulators").join("pcsx2");
        std::fs::create_dir_all(emu.join("inis")).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join("pcsx2-qt.exe")).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("inis/PCSX2.ini"), "[UI]\nSetupWizardIncomplete = true\n").unwrap();
        // a BIOS fica numa subpasta do "disco" (como D:\PS2\BIOS), a pasta de jogos é a raiz
        std::fs::create_dir_all(roms.join("PS2/BIOS")).unwrap();
        std::fs::write(roms.join("PS2/BIOS/scph77001-us.bin"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        std::fs::write(roms.join("PS2/Dragon Ball.iso"), b"x").unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n\n[emu_manual]\npcsx2 = {:?}\n",
            roms.to_string_lossy(),
            emu.join("pcsx2-qt.exe").to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    wait_log(&mut r, "exited after", 40);
    let ini = std::fs::read_to_string(r.data.join("emulators/pcsx2/inis/PCSX2.ini")).unwrap();
    assert!(
        ini.contains("SettingsVersion = 1"),
        "o PCSX2 descartaria o arquivo e abriria o assistente\n{ini}"
    );
    assert!(
        ini.contains("SetupWizardIncomplete = false"),
        "o assistente ia aparecer\n{ini}"
    );
    assert!(
        ini.contains("BIOS = scph77001-us.bin") && ini.contains("PS2"),
        "sem BIOS: o PCSX2 mostraria o erro\n{ini}"
    );
}

/// Um PS2 com o PCSX2 instalado e nenhuma BIOS no PC. `dump` = pasta com um arquivo que o usuário pode escolher.
fn ps2_without_bios(name: &str, script: &str, dump: bool) -> Run {
    // nome próprio: os testes rodam juntos, e o Aurora fecha um emulador de mesmo nome que já esteja aberto
    let exe = format!("{name}_pcsx2-qt.exe");
    start_with(name, script, move |data, roms| {
        let emu = data.join("emulators").join("pcsx2");
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(&exe)).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::create_dir_all(roms.join("PS2")).unwrap();
        std::fs::write(roms.join("PS2/Dragon Ball.iso"), b"x").unwrap();
        if dump {
            // nome de pasta que a procura automática não olha
            std::fs::create_dir_all(roms.join("Meu console")).unwrap();
            std::fs::write(roms.join("Meu console/scph.bin"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        }
        let toml = format!(
            "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n\n[emu_manual]\npcsx2 = {:?}\n",
            roms.to_string_lossy(),
            emu.join(&exe).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    })
}

/// PS2 pronto para jogar (BIOS ao lado dos jogos), com o que o teste quiser a mais no config.toml.
fn ps2_ready(name: &str, script: &str, extra: &'static str) -> Run {
    let exe = format!("{name}_pcsx2-qt.exe");
    start_with(name, script, move |data, roms| {
        let emu = data.join("emulators").join("pcsx2");
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(&exe)).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::create_dir_all(roms.join("PS2")).unwrap();
        std::fs::write(roms.join("PS2/Dragon Ball.iso"), b"x").unwrap();
        std::fs::create_dir_all(roms.join("BIOS")).unwrap();
        std::fs::write(roms.join("BIOS/scph.bin"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_auto = false\nrom_dirs = [{:?}]\n\n[emu_manual]\npcsx2 = {:?}\n{extra}",
            roms.to_string_lossy(),
            emu.join(&exe).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    })
}

#[test]
fn e2e_ultra_mode_is_turned_on_in_settings_and_the_ps2_game_opens_light() {
    if skip() {
        return;
    }
    let mut r = ps2_ready("ultraon", "settings,to:ultra desempenho,accept,back,accept", "");
    let log = wait_log(&mut r, "exited after", 40);
    assert!(log.contains("ultra: prioridade do emulador elevada"), "{log}");
    assert!(cfg_of(&r).contains("ultra = true"), "{}", cfg_of(&r));
    let ini = std::fs::read_to_string(r.data.join("emulators/pcsx2/inis/PCSX2.ini")).unwrap();
    for line in [
        "EECycleRate = -1",
        "EECycleSkip = 1",
        "upscale_multiplier = 1",
        "VsyncEnable = false",
        // o PCSX2 não pode escrever o aviso dele por cima do jogo
        "WarnAboutUnsafeSettings = false",
    ] {
        assert!(ini.lines().any(|l| l == line), "{line}\n{ini}");
    }
}

#[test]
fn e2e_turning_ultra_mode_off_puts_the_ps2_settings_back() {
    if skip() {
        return;
    }
    let mut r = ps2_ready("ultraback", "accept", "\n[gfx_global]\nultra = true\n");
    wait_log(&mut r, "exited after", 40);
    let ini = r.data.join("emulators/pcsx2/inis/PCSX2.ini");
    assert!(std::fs::read_to_string(&ini).unwrap().contains("EECycleRate = -1"));
    // abre a Aurora de novo, desliga nas Configurações e joga
    let _ = r.child.kill();
    let _ = r.child.wait();
    std::fs::remove_file(r.data.join("debug.log")).unwrap();
    r.child = spawn(&r.data, "settings,to:ultra desempenho,accept,back,accept");
    let log = wait_log(&mut r, "exited after", 40);
    assert!(!log.contains("ultra:"), "{log}");
    assert!(cfg_of(&r).contains("ultra = false"), "{}", cfg_of(&r));
    let t = std::fs::read_to_string(&ini).unwrap();
    for key in [
        "EECycle",
        "HWDownloadMode",
        "upscale_multiplier",
        "VsyncEnable",
        "WarnAboutUnsafeSettings",
    ] {
        assert!(!t.contains(key), "{key} ficou depois de desligar\n{t}");
    }
}

#[test]
fn e2e_without_ultra_mode_the_ps2_speed_settings_are_left_alone() {
    if skip() {
        return;
    }
    let mut r = ps2_ready("ultraoff", "accept", "");
    let log = wait_log(&mut r, "exited after", 40);
    assert!(!log.contains("ultra:"), "{log}");
    let ini = std::fs::read_to_string(r.data.join("emulators/pcsx2/inis/PCSX2.ini")).unwrap();
    assert!(!ini.contains("EECycle") && !ini.contains("HWDownloadMode"), "{ini}");
}

#[test]
fn e2e_ultra_mode_can_be_chosen_for_one_game_only() {
    if skip() {
        return;
    }
    // X abre as opções; "Gráficos deste jogo" vira personalizado e a linha seguinte é o modo ultra
    let mut r = ps2_ready("ultragame", "menu,down,down,down,accept,down,accept,back", "");
    wait_log(&mut r, "act Back -> home", 40);
    let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap();
    assert!(
        lib.contains("\"ultra\": true") || lib.contains("\"ultra\":true"),
        "{lib}"
    );
    assert!(
        !cfg_of(&r).contains("ultra = true"),
        "o global não muda\n{}",
        cfg_of(&r)
    );
}

#[test]
fn e2e_ps2_without_bios_aurora_asks_and_never_opens_the_emulator() {
    if skip() {
        return;
    }
    // abre o jogo, pede para verificar de novo (continua sem BIOS) e volta
    let mut r = ps2_without_bios("ps2nobios", "accept,down,accept,back", false);
    let log = wait_log(&mut r, "act Back -> home", 40);
    assert!(log.contains("bios missing"), "{log}");
    assert!(log.contains("-> bios"), "a tela da Aurora apareceu\n{log}");
    assert_eq!(log.matches("bios missing").count(), 2, "{log}");
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(
        !r.data.join("emulators/pcsx2/args.txt").exists(),
        "o PCSX2 foi aberto sem BIOS: ele mostraria o assistente ao usuário\n{log}"
    );
}

#[test]
fn e2e_ps2_bios_chosen_in_aurora_is_copied_and_the_game_opens_by_itself() {
    if skip() {
        return;
    }
    // abre o jogo, "procurar", entra na pasta e escolhe o arquivo
    let mut r = ps2_without_bios("ps2pick", "accept,accept,accept,accept", true);
    let log = wait_log(&mut r, "exited after", 40);
    assert!(log.contains("bios missing") && log.contains("bios imported"), "{log}");
    assert!(
        log.contains("browser hints: Abrir, Subir | Escolha o arquivo .bin"),
        "a escolha da BIOS não oferece atalhos de pasta\n{log}"
    );
    let emu = r.data.join("emulators/pcsx2");
    assert!(emu.join("bios/scph.bin").is_file(), "{log}");
    let ini = std::fs::read_to_string(emu.join("inis/PCSX2.ini")).unwrap();
    assert!(
        ini.contains("BIOS = scph.bin") && ini.contains("SettingsVersion = 1"),
        "{ini}"
    );
    let args = std::fs::read_to_string(emu.join("args.txt")).unwrap();
    assert!(args.contains("Dragon Ball.iso"), "{args}");
}

fn debug_log(r: &Run) -> String {
    std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default()
}

#[test]
fn e2e_controllers_xbox_and_sdl_together_each_get_a_player_slot() {
    if skip() {
        return;
    }
    let (r, _) = run_script_pads(
        "padsmix",
        "settings,to:Jogador 3,back",
        "xbox,sdl:DualSense,sdl:Switch Pro Controller",
    );
    let log = debug_log(&r);
    assert!(
        log.contains("controllers 3: Xbox:Controle Xbox | SDL:DualSense | SDL:Switch Pro Controller"),
        "{log}"
    );
    // uma linha de jogador por controle, e a do SDL mostra o nome do aparelho
    assert!(log.contains("Jogadores=3"), "{log}");
}

#[test]
fn e2e_up_to_eight_controllers_are_accepted_and_the_ninth_is_ignored() {
    if skip() {
        return;
    }
    let (r, _) = run_script_pads(
        "pads8",
        "settings,to:Jogador 8,back",
        "xbox,xbox,xbox,xbox,sdl:A,sdl:B,sdl:C,sdl:D,sdl:E,sdl:F",
    );
    let log = debug_log(&r);
    assert!(log.contains("controllers 8: "), "{log}");
    assert!(log.contains("Jogadores=8"), "{log}");
    assert!(!log.contains("Jogador 9"), "{log}");
}

#[test]
fn e2e_a_sdl_controller_can_choose_the_player_profile() {
    if skip() {
        return;
    }
    let (r, steps) = run_script_pads("padsprofile", "settings,to:Jogador 2,right,back", "xbox,sdl:DualSense");
    assert!(steps.iter().any(|s| s.act == "Settings"));
    let cfg = std::fs::read_to_string(r.data.join("config.toml")).unwrap_or_default();
    assert!(cfg.contains("slot_player"), "o perfil da vaga 2 não foi gravado\n{cfg}");
}
