//! Suíte de regressão do Aurora: regras do produto e comportamento entre módulos.
//! Se algo aqui falhar, uma funcionalidade que já funcionou quebrou.
//! (Testes de detalhes internos ficam em cada módulo, em `mod tests`.)
use crate::config::Config;
use crate::emulators::{self, EMUS};
use crate::library::{self, Game};
use crate::store::PKGS;
use crate::systems::{self, SYSTEMS};
use std::path::{Path, PathBuf};

/// Pasta temporária própria de cada teste, apagada ao final.
struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("aurtest-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// PARAM.SFO mínimo com os pares chave/valor (texto UTF-8).
fn sfo(pairs: &[(&str, &str)]) -> Vec<u8> {
    let (mut keys, mut data, mut ents): (Vec<u8>, Vec<u8>, Vec<u8>) = (vec![], vec![], vec![]);
    for (k, v) in pairs {
        let ko = keys.len() as u16;
        keys.extend(k.bytes());
        keys.push(0);
        let doff = data.len() as u32;
        let mut val = v.as_bytes().to_vec();
        val.push(0);
        let len = val.len() as u32;
        data.extend(&val);
        ents.extend(ko.to_le_bytes());
        ents.extend(0x0204u16.to_le_bytes());
        ents.extend(len.to_le_bytes());
        ents.extend(len.to_le_bytes());
        ents.extend(doff.to_le_bytes());
    }
    let kt = (20 + pairs.len() * 16) as u32;
    let dt = kt + keys.len() as u32;
    let mut out = b"\0PSF".to_vec();
    out.extend(0x101u32.to_le_bytes());
    out.extend(kt.to_le_bytes());
    out.extend(dt.to_le_bytes());
    out.extend((pairs.len() as u32).to_le_bytes());
    out.extend(ents);
    out.extend(keys);
    out.extend(data);
    out
}

// ───────────────────────── tabelas de sistemas e emuladores ─────────────────────────

#[test]
fn systems_table_is_consistent() {
    let mut ids: Vec<&str> = SYSTEMS.iter().map(|s| s.id).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids de sistema repetidos");
    for s in SYSTEMS {
        assert!(!s.name.is_empty() && !s.short.is_empty(), "{}", s.id);
        assert!(!s.emus.is_empty(), "{} sem emulador", s.id);
        assert!(!s.thumbs.is_empty(), "{} sem pasta de capas", s.id);
        assert!(!s.aliases.is_empty(), "{} sem apelidos", s.id);
        for e in s.exts {
            assert_eq!(*e, e.to_lowercase(), "{}: extensão em maiúscula", s.id);
            assert!(!e.starts_with('.'), "{}: extensão com ponto", s.id);
        }
        for a in s.aliases {
            assert_eq!(*a, a.to_lowercase(), "{}: apelido em maiúscula", s.id);
        }
        for e in s.emus {
            assert!(emulators::by_id(e).is_some(), "{}: emulador {e} não existe", s.id);
        }
        assert_eq!(systems::by_id(s.id).unwrap().id, s.id);
    }
    assert!(systems::by_id("nao-existe").is_none());
}

#[test]
fn every_console_the_product_promises_is_there() {
    for id in [
        "switch", "ps5", "ps4", "ps3", "ps2", "psp", "psvita", "x360", "ps1", "gc", "wii", "3ds", "nds", "gba", "dc",
    ] {
        assert!(systems::by_id(id).is_some(), "console {id} sumiu");
    }
}

#[cfg(windows)]
#[test]
fn emulator_table_is_consistent() {
    let mut ids: Vec<&str> = EMUS.iter().map(|e| e.id).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids de emulador repetidos");
    for e in EMUS {
        assert!(!e.name.is_empty() && !e.prefixes.is_empty(), "{}", e.id);
        for p in e.prefixes {
            assert_eq!(*p, p.to_lowercase());
        }
        // o nome padrão do executável tem de ser reconhecido na busca automática
        assert!(
            emulators::exe_matches(e, &format!("{}.exe", e.prefixes[0])),
            "{}.exe não é reconhecido",
            e.prefixes[0]
        );
        assert!(
            EMUS.iter().all(|o| o.id == e.id || !o.prefixes.contains(&e.id)),
            "{} confunde com outro",
            e.id
        );
    }
    for s in SYSTEMS {
        for e in s.emus {
            assert!(EMUS.iter().any(|x| x.id == *e));
        }
    }
}

#[test]
fn every_store_emulator_is_a_known_emulator() {
    let mut ids: Vec<&str> = PKGS.iter().map(|p| p.id).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n);
    for p in PKGS {
        assert!(
            emulators::by_id(p.id).is_some(),
            "loja tem {} mas o Aurora não sabe abrir",
            p.id
        );
        assert!(
            !p.icon.is_empty() && !p.name.is_empty() && !p.desc.is_empty(),
            "{}",
            p.id
        );
        if p.id != "dolphin" && p.id != "blastem" && p.id != "project64" {
            assert!(p.repo.contains('/'), "{}: repositório inválido", p.id);
            assert!(!p.want.is_empty(), "{}: sem filtro do arquivo", p.id);
        }
        for w in p.want.iter().chain(p.deny) {
            assert_eq!(*w, w.to_lowercase(), "{}: filtro precisa ser minúsculo", p.id);
        }
    }
    // todo console precisa de um emulador instalável pela Loja
    for s in SYSTEMS {
        assert!(
            s.emus.iter().any(|e| PKGS.iter().any(|p| p.id == *e)),
            "{} sem como instalar",
            s.id
        );
    }
}

#[cfg(windows)]
#[test]
fn exe_detection_ignores_installers_and_tools() {
    let rpcs3 = emulators::by_id("rpcs3").unwrap();
    assert!(emulators::exe_matches(rpcs3, "rpcs3.exe"));
    assert!(emulators::exe_matches(rpcs3, "RPCS3.EXE"));
    assert!(!emulators::exe_matches(rpcs3, "rpcs3-updater.exe"));
    assert!(!emulators::exe_matches(rpcs3, "unins000.exe"));
    assert!(!emulators::exe_matches(rpcs3, "rpcs3.dll"));
    let dolphin = emulators::by_id("dolphin").unwrap();
    assert!(emulators::exe_matches(dolphin, "Dolphin.exe"));
    assert!(!emulators::exe_matches(dolphin, "DolphinTool.exe"));
    assert!(!emulators::exe_matches(dolphin, "DolphinWX_setup.exe"));
}

// ───────────────────────── regra: nenhuma janela do emulador ─────────────────────────

fn args_of(emu: &str, sys: &str, fullscreen: bool) -> Vec<String> {
    let e = emulators::by_id(emu).unwrap();
    let s = systems::by_id(sys).unwrap();
    let cmd = emulators::build_command(
        Path::new("C:/x/emu.exe"),
        e,
        s,
        Path::new("C:/roms/jogo.iso"),
        fullscreen,
    )
    .unwrap();
    cmd.get_args().map(|a| a.to_string_lossy().to_string()).collect()
}

#[test]
fn every_launch_passes_the_game_and_never_panics() {
    for s in SYSTEMS {
        for id in s.emus {
            if *id == "vita3k" {
                continue; // Vita3K abre por título (testado no vita.rs)
            }
            for fs in [true, false] {
                let a = args_of(id, s.id, fs);
                assert!(
                    a.iter().any(|x| x.ends_with("jogo.iso")),
                    "{id}/{}: jogo não foi passado: {a:?}",
                    s.id
                );
            }
        }
    }
}

#[test]
fn the_window_opens_fullscreen_by_default() {
    assert!(Config::default().window_fullscreen);
    // quem já escolheu janela continua com janela
    let c: Config = toml::from_str("window_fullscreen = false\nrom_dirs = []\n").unwrap();
    assert!(!c.window_fullscreen);
}

#[test]
fn fullscreen_flag_is_only_sent_when_wanted() {
    for e in EMUS {
        if e.fs_args.is_empty() || e.id == "vita3k" {
            continue;
        }
        let sys = SYSTEMS.iter().find(|s| s.emus.contains(&e.id)).unwrap().id;
        let on = args_of(e.id, sys, true);
        let off = args_of(e.id, sys, false);
        assert!(
            e.fs_args.iter().all(|f| on.iter().any(|a| a == f)),
            "{}: tela cheia não enviada",
            e.id
        );
        assert!(
            !off.iter().any(|a| a == e.fs_args.last().unwrap()),
            "{}: tela cheia enviada sem pedir",
            e.id
        );
    }
}

#[test]
fn emulators_are_started_without_asking_the_user_anything() {
    // Regra do produto: nenhum aviso ou janela do emulador pode aparecer. Estes argumentos evitam as conhecidas.
    let d = args_of("dolphin", "gc", true).join(" ");
    for must in [
        "Dolphin.Analytics.PermissionAsked=True",
        "Dolphin.Analytics.Enabled=False",
        "Dolphin.Interface.ConfirmStop=False",
        "Dolphin.Interface.UsePanicHandlers=False",
        "-b",
        "-e",
    ] {
        assert!(d.contains(must), "Dolphin sem {must}: {d}");
    }
    assert!(
        args_of("rpcs3", "ps3", true).contains(&"--no-gui".to_string()),
        "RPCS3 abriria a janela principal"
    );
    assert!(
        args_of("pcsx2", "ps2", true).contains(&"-batch".to_string()),
        "PCSX2 sem -batch"
    );
    assert!(
        args_of("duckstation", "ps1", true).contains(&"-batch".to_string()),
        "DuckStation sem -batch"
    );
    // a rom vem depois de "--" nos emuladores Qt (nomes de arquivo nunca viram opção)
    for (e, s) in [("pcsx2", "ps2"), ("duckstation", "ps1")] {
        let a = args_of(e, s, true);
        let dd = a.iter().position(|x| x == "--").expect("sem --");
        assert!(a.iter().position(|x| x.ends_with("jogo.iso")).unwrap() > dd, "{e}");
    }
}

#[test]
fn every_console_has_exactly_one_emulator() {
    for s in SYSTEMS {
        assert_eq!(
            s.emus.len(),
            1,
            "{}: deve haver um único emulador, tem {:?}",
            s.id,
            s.emus
        );
    }
    assert_eq!(systems::by_id("switch").unwrap().emus, ["eden"]);
    // só o que algum console usa fica na lista de emuladores
    for e in emulators::EMUS {
        assert!(
            SYSTEMS.iter().any(|s| s.emus.contains(&e.id)),
            "{} não é usado por nenhum console",
            e.id
        );
    }
}

#[test]
fn system_is_guessed_from_the_folder_names() {
    let id = |p: &str| systems::hint_from_path(&sample(p)).map(|s| s.id);
    assert_eq!(id("D:\\PSVITA\\GRAVITY RUSH\\jogo.vpk"), Some("psvita"));
    assert_eq!(id("D:\\PS3\\games\\jogo.iso"), Some("ps3"));
    assert_eq!(id("D:\\GBA\\jogo.gba"), Some("gba"));
    assert_eq!(id("E:\\Roms\\PS2\\jogo.iso"), Some("ps2"));
    assert_eq!(id("E:\\Roms\\Nintendo Switch\\jogo.nsp"), Some("switch"));
    assert_eq!(id("D:\\Games\\jogo.iso"), None);
    // o arquivo em si não conta como pista (só as pastas)
    assert_eq!(id("D:\\Jogos\\ps3.iso"), None);
}

#[test]
fn mega_drive_roms_are_recognised_by_extension_and_folder() {
    for e in ["md", "gen", "smd", "32x"] {
        assert_eq!(systems::candidates(e)[0].id, "megadrive", ".{e}");
    }
    let id = |p: &str| systems::hint_from_path(&sample(p)).map(|s| s.id);
    assert_eq!(id("D:\\Roms\\Mega Drive\\Sonic.bin"), Some("megadrive"));
    assert_eq!(id("D:\\Roms\\Genesis\\Sonic.bin"), Some("megadrive"));
    assert_eq!(id("D:\\Roms\\MD\\Sonic.bin"), Some("megadrive"));
    assert_eq!(systems::by_id("megadrive").unwrap().emus, ["blastem"]);
    assert!(emulators::by_id("blastem").is_some());
}

#[test]
fn nes_roms_are_recognised_by_extension_and_folder() {
    for e in ["nes", "unf", "unif", "fds"] {
        assert_eq!(systems::candidates(e)[0].id, "nes", ".{e}");
    }
    let id = |p: &str| systems::hint_from_path(&sample(p)).map(|s| s.id);
    assert_eq!(id("D:\\Roms\\NES\\Jogo.zip"), Some("nes"));
    assert_eq!(id("D:\\Roms\\Famicom\\Jogo.zip"), Some("nes"));
    assert_eq!(systems::by_id("nes").unwrap().emus, ["mesen"]);
    // o NES e o SNES não se confundem pelo nome da pasta
    assert_eq!(id("D:\\Roms\\SNES\\Jogo.zip"), Some("snes"));
    assert!(emulators::by_id("mesen").is_some());
}

#[test]
fn snes_roms_are_recognised_by_extension_and_folder() {
    for e in ["sfc", "smc", "swc", "fig"] {
        assert_eq!(systems::candidates(e)[0].id, "snes", ".{e}");
    }
    let id = |p: &str| systems::hint_from_path(&sample(p)).map(|s| s.id);
    assert_eq!(id("D:\\Roms\\SNES\\Jogo.zip"), Some("snes"));
    assert_eq!(id("D:\\Roms\\Super Nintendo\\Jogo.zip"), Some("snes"));
    assert_eq!(systems::by_id("snes").unwrap().emus, ["bsnes"]);
    assert!(emulators::by_id("bsnes").is_some());
}

#[test]
fn disc_images_are_ambiguous_but_roms_are_not() {
    let iso: Vec<&str> = systems::candidates("iso").iter().map(|s| s.id).collect();
    for s in ["ps3", "ps2", "psp", "x360", "gc", "wii"] {
        assert!(iso.contains(&s), "iso deveria servir ao {s}");
    }
    assert_eq!(systems::candidates("gba").len(), 1);
    assert_eq!(systems::candidates("nsp")[0].id, "switch");
    assert!(systems::candidates("txt").is_empty());
    assert!(
        systems::candidates("ISO").is_empty(),
        "extensões chegam sempre em minúscula"
    );
}

// ───────────────────────── biblioteca ─────────────────────────

#[test]
fn titles_are_cleaned_for_display() {
    assert_eq!(library::clean_title("Super Mario World (USA) [!]"), "Super Mario World");
    assert_eq!(library::clean_title("Game_Name_(Europe)"), "Game Name");
    assert_eq!(
        library::clean_title("Zelda - Link's Awakening [b1]"),
        "Zelda - Link's Awakening"
    );
    assert_eq!(library::clean_title("Sem Marcas"), "Sem Marcas");
    assert_eq!(library::clean_title("[Só Colchete]"), "[Só Colchete]"); // nunca devolve vazio
}

#[test]
fn game_id_is_stable_case_insensitive_and_unique() {
    let a = library::game_id(Path::new("D:\\PS3\\Jogo.iso"));
    assert_eq!(a, library::game_id(Path::new("D:\\PS3\\Jogo.iso")));
    assert_eq!(a, library::game_id(Path::new("d:\\ps3\\JOGO.ISO")));
    assert_ne!(a, library::game_id(Path::new("D:\\PS3\\Outro.iso")));
    assert_eq!(a.len(), 16);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn sfo_reader_handles_good_and_bad_files() {
    let f = sfo(&[("TITLE", "Gravity Rush™"), ("TITLE_ID", "PCSA00011")]);
    assert_eq!(library::sfo_get(&f, "TITLE_ID").as_deref(), Some("PCSA00011"));
    assert_eq!(library::sfo_get(&f, "TITLE").as_deref(), Some("Gravity Rush™"));
    assert_eq!(library::sfo_get(&f, "OUTRO"), None);
    assert_eq!(library::sfo_get(b"", "TITLE"), None);
    assert_eq!(
        library::sfo_get(b"nao e um sfo, so lixo com mais de 20 bytes", "TITLE"),
        None
    );
    assert_eq!(library::sfo_get(&f[..30], "TITLE"), None); // truncado: não pode dar pânico
    assert_eq!(library::sfo_get(&f[..f.len() - 5], "TITLE_ID"), None); // dados cortados
}

#[test]
fn scan_finds_every_kind_of_game_and_ignores_the_rest() {
    let t = Tmp::new("scan");
    t.file("GBA/Pokemon (USA).gba", b"rom");
    t.file("GBA/Super Mario World.gba", b"rom");
    t.file("Switch/Zelda [0100000000000000].nsp", b"x");
    t.file("Switch/Zelda Update [0100000000000800].nsp", b"x"); // atualização não é jogo
    t.file("Switch/Zelda (DLC).nsp", b"x");
    t.file("NDS/Mario 64.nds", b"rom");
    t.file("PS1/Crash.cue", b"cue");
    t.file("readme.txt", b"oi");
    t.file("README.md", b"# oi"); // .md não é jogo
                                  // pasta de PS Vita (dump decifrado) com título e código PCS...
    t.file("PSVITA/PCSA11111/eboot.bin", b"SCE\0");
    t.file(
        "PSVITA/PCSA11111/sce_sys/param.sfo",
        &sfo(&[("TITLE", "Jogo de Vita"), ("TITLE_ID", "PCSA11111")]),
    );
    // pasta de PS3
    t.file(
        "PS3/Jogo PS3/PS3_GAME/PARAM.SFO",
        &sfo(&[("TITLE", "Jogo de PS3"), ("TITLE_ID", "BLUS00001")]),
    );
    t.file("PS3/Jogo PS3/PS3_GAME/USRDIR/EBOOT.BIN", b"x");
    // pasta de PS4
    t.file("PS4/CUSA00001/eboot.bin", b"x");
    t.file(
        "PS4/CUSA00001/sce_sys/param.sfo",
        &sfo(&[("TITLE", "Jogo de PS4"), ("TITLE_ID", "CUSA00001")]),
    );
    // pasta de PS5: o código do jogo começa com PPSA
    t.file("PS5/PPSA00001/eboot.bin", b"x");
    t.file(
        "PS5/PPSA00001/sce_sys/param.sfo",
        &sfo(&[("TITLE", "Jogo de PS5"), ("TITLE_ID", "PPSA00001")]),
    );
    // pastas que nunca são varridas
    t.file("bios/scph1001.bin", b"x");
    t.file("PS3/dev_hdd0/game/lixo.nsp", b"x");
    t.file("emulators/rpcs3/jogo.gba", b"x");

    let games = library::scan(std::slice::from_ref(&t.0), &[]);
    let by = |title: &str| {
        games.iter().find(|g| g.title == title).unwrap_or_else(|| {
            panic!(
                "faltou {title}; achei {:?}",
                games.iter().map(|g| (&g.title, &g.system)).collect::<Vec<_>>()
            )
        })
    };
    assert_eq!(by("Pokemon").system, "gba");
    assert_eq!(by("Super Mario World").system, "gba");
    assert_eq!(by("Zelda").system, "switch");
    assert_eq!(by("Mario 64").system, "nds");
    assert_eq!(by("Crash").system, "ps1");
    assert_eq!(by("Jogo de Vita").system, "psvita");
    assert_eq!(by("Jogo de PS3").system, "ps3");
    assert_eq!(by("Jogo de PS4").system, "ps4");
    assert_eq!(by("Jogo de PS5").system, "ps5");
    assert!(
        !games
            .iter()
            .any(|g| g.title.contains("Update") || g.title.contains("DLC")),
        "update/DLC viraram jogo"
    );
    assert!(!games.iter().any(|g| g.title == "README"), "arquivo .md virou jogo");
    assert!(!games
        .iter()
        .any(|g| g.path.to_string_lossy().contains("emulators") || g.path.to_string_lossy().contains("dev_hdd0")));
    assert_eq!(
        games.len(),
        9,
        "{:?}",
        games.iter().map(|g| &g.title).collect::<Vec<_>>()
    );
    // ordenado por título, sem diferenciar maiúsculas
    let titles: Vec<String> = games.iter().map(|g| g.title.to_lowercase()).collect();
    let mut sorted = titles.clone();
    sorted.sort();
    assert_eq!(titles, sorted);
}

#[test]
fn rescan_keeps_favorites_history_and_manual_choices() {
    let t = Tmp::new("rescan");
    let rom = t.file("GBA/Jogo.gba", b"rom");
    let first = library::scan(std::slice::from_ref(&t.0), &[]);
    assert_eq!(first.len(), 1);
    let mut g: Game = first[0].clone();
    g.favorite = true;
    g.last_played = 123;
    g.play_secs = 456;
    g.hidden = true;
    g.sys_locked = true;
    g.system = "gc".into();
    let again = library::scan(std::slice::from_ref(&t.0), &[g]);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].path, rom);
    assert!(again[0].favorite && again[0].hidden && again[0].sys_locked);
    assert_eq!((again[0].last_played, again[0].play_secs), (123, 456));
    assert_eq!(again[0].system, "gc", "sistema escolhido pelo usuário foi desfeito");
}

#[cfg(windows)]
#[test]
fn a_ps5_game_launches_through_kytyps5_with_its_folder() {
    let t = Tmp::new("ps5");
    t.file("PPSA1/eboot.bin", b"x");
    let g = Game {
        id: "1".into(),
        path: t.0.join("PPSA1"),
        title: "x".into(),
        system: "ps5".into(),
        local_cover: None,
        favorite: false,
        last_played: 0,
        play_secs: 0,
        gfx: None,
        sys_locked: false,
        hidden: false,
        cloud_off: false,
    };
    assert_eq!(
        g.launch_path(),
        g.path,
        "o KytyPS5 recebe a pasta do jogo, não o eboot.bin"
    );
    let e = emulators::by_id("kytyps5").unwrap();
    assert_eq!(systems::by_id("ps5").unwrap().emus, ["kytyps5"]);
    let cmd =
        emulators::build_command(Path::new("C:/x/kyty_emulator.exe"), e, g.sys(), &g.launch_path(), true).unwrap();
    let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy().to_string()).collect();
    assert_eq!(args[0], "--fullscreen", "{args:?}");
    let i = args.iter().position(|a| a == "--game").expect("faltou --game");
    assert!(args[i + 1].ends_with("PPSA1"), "{args:?}");
    assert!(args.windows(2).any(|w| w == ["--screen-width", "1920"]), "{args:?}");
    // o launcher e o atualizador do projeto não são o emulador
    assert!(emulators::exe_matches(e, "kyty_emulator.exe"));
    assert!(!emulators::exe_matches(e, "kyty_launcher.exe"));
    assert!(!emulators::exe_matches(e, "kyty_updater.exe"));
}

#[test]
fn a_ps4_game_launches_through_its_eboot() {
    let t = Tmp::new("ps4");
    t.file("CUSA1/eboot.bin", b"x");
    let g = Game {
        id: "1".into(),
        path: t.0.join("CUSA1"),
        title: "x".into(),
        system: "ps4".into(),
        local_cover: None,
        favorite: false,
        last_played: 0,
        play_secs: 0,
        gfx: None,
        sys_locked: false,
        hidden: false,
        cloud_off: false,
    };
    assert!(g.launch_path().ends_with("eboot.bin"));
    let mut other = g.clone();
    other.system = "ps3".into();
    assert_eq!(other.launch_path(), other.path);
    assert!(g.cloud_on());
}

#[test]
fn library_file_from_an_older_version_still_loads() {
    // campos novos têm valor padrão: biblioteca salva por versões antigas não pode se perder
    let old = r#"[{"id":"abc","path":"D:\\PS3\\a.iso","title":"A","system":"ps3"}]"#;
    let v: Vec<Game> = serde_json::from_str(old).unwrap();
    assert_eq!(v.len(), 1);
    assert!(!v[0].favorite && !v[0].hidden && v[0].gfx.is_none() && v[0].cloud_on());
}

// ───────────────────────── configuração ─────────────────────────

#[test]
fn config_survives_a_save_and_load_roundtrip() {
    let mut c = Config::default();
    c.rom_dirs.push(PathBuf::from("D:\\PS3"));
    c.emu_manual.insert("rpcs3".into(), "C:\\x\\rpcs3.exe".into());
    c.show_stats = true;
    c.cover_3d = true;
    c.game_music = true;
    c.set_player(0, "Josias");
    c.known_versions.insert("eden".into(), "v0.1".into());
    c.gfx_global.res = 1080;
    let text = toml::to_string_pretty(&c).unwrap();
    let back: Config = toml::from_str(&text).unwrap();
    assert_eq!(back.rom_dirs, c.rom_dirs);
    assert_eq!(back.emu_manual, c.emu_manual);
    assert!(back.show_stats);
    assert!(back.cover_3d, "a capa em 3D é guardada");
    assert!(back.game_music, "a música do jogo é guardada");
    assert_eq!(back.player(0), Some("Josias"));
    assert_eq!(back.known_versions["eden"], "v0.1");
    assert_eq!(back.gfx_global.height(), 1080);
}

#[test]
fn config_from_an_older_version_gets_defaults_for_new_options() {
    let c: Config = toml::from_str("fullscreen_games = false\nrom_dirs = []\n").unwrap();
    assert!(!c.fullscreen_games);
    assert!(c.cloud_auto, "nuvem automática é o padrão");
    assert!(!c.show_stats && !c.first_run_done);
    let empty: Config = toml::from_str("").unwrap();
    assert!(empty.fullscreen_games && empty.cloud_auto);
}

#[test]
fn defaults_match_the_product_rules() {
    let c = Config::default();
    assert!(c.fullscreen_games, "jogos abrem em tela cheia por padrão");
    assert!(c.cloud_auto, "saves na nuvem são automáticos");
    assert!(!c.show_stats, "o painel de FPS começa desligado");
    assert!(!c.cover_3d, "a capa em 3D começa desligada");
    assert!(!c.game_music, "a música do jogo começa desligada");
    assert!(c.gfx_global.is_default());
}

#[test]
fn a_profile_can_only_be_on_one_controller() {
    let mut c = Config::default();
    c.set_player(0, "Ana");
    c.set_player(1, "Bia");
    assert_eq!(
        (c.player(0), c.player(1), c.player(2)),
        (Some("Ana"), Some("Bia"), None)
    );
    c.set_player(1, "Ana"); // Ana muda para o controle 2: sai do 1
    assert_eq!((c.player(0), c.player(1)), (None, Some("Ana")));
    assert_eq!(c.players, vec!["Ana".to_string(), "Bia".to_string()]);
    c.set_player(1, ""); // sem perfil
    assert_eq!(c.player(1), None);
    assert_eq!(c.slot_player.len(), crate::controllers::MAX);
}

#[test]
fn a_manual_emulator_path_wins_but_only_if_the_file_exists() {
    let t = Tmp::new("emupath");
    let auto = t.file("auto/rpcs3.exe", b"x");
    let manual = t.file("manual/rpcs3.exe", b"x");
    let mut c = Config::default();
    c.emu_found.insert("rpcs3".into(), auto.to_string_lossy().into());
    assert_eq!(c.emu_path("rpcs3"), Some(auto.clone()));
    c.emu_manual.insert("rpcs3".into(), manual.to_string_lossy().into());
    assert_eq!(c.emu_path("rpcs3"), Some(manual.clone()));
    std::fs::remove_file(&manual).unwrap();
    assert_eq!(
        c.emu_path("rpcs3"),
        Some(auto),
        "caminho manual apagado deve cair para o detectado"
    );
    assert_eq!(c.emu_path("dolphin"), None);
}

// ───────────────────────── atualizações ─────────────────────────

#[test]
fn version_comparison() {
    use crate::updates::newer;
    assert!(newer("v1.4.6", "1.4.5"));
    assert!(newer("1.10.0", "1.9.9"), "comparação numérica, não de texto");
    assert!(newer("2.0", "1.99.99"));
    assert!(newer("1.4.5.1", "1.4.5"));
    assert!(!newer("1.4.5", "1.4.5"));
    assert!(!newer("v1.4.5", "1.4.6"));
    assert!(!newer("1.0", "1.0.1"));
}

// ───────────────────────── o produto empacotado ─────────────────────────

#[test]
fn installer_version_matches_the_program_version() {
    let ps1 = include_str!("../installer/install.ps1");
    let want = format!("DisplayVersion='{}'", env!("CARGO_PKG_VERSION"));
    assert!(
        ps1.contains(&want),
        "installer/install.ps1 deveria ter {want} (versão do Cargo.toml)"
    );
}

#[test]
fn installer_scripts_are_utf8_with_bom_so_accents_survive() {
    // sem BOM o Windows PowerShell 5 lê como ANSI e mostra "instalaÃ§Ã£o"
    for (name, bytes) in [
        ("install.ps1", &include_bytes!("../installer/install.ps1")[..]),
        ("uninstall.ps1", &include_bytes!("../installer/uninstall.ps1")[..]),
    ] {
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF], "{name} sem BOM UTF-8");
    }
}

#[test]
fn installer_explains_when_the_antivirus_blocks_it() {
    let ps1 = include_str!("../installer/install.ps1");
    assert!(
        ps1.to_lowercase().contains("virus"),
        "a mensagem amigável sobre o antivírus sumiu"
    );
}

#[test]
fn release_build_is_small_and_has_an_icon() {
    let toml = include_str!("../Cargo.toml");
    assert!(
        toml.contains("panic = \"abort\"") && toml.contains("lto"),
        "perfil release otimizado alterado"
    );
    assert!(include_bytes!("../assets/icon256.png").len() > 1000);
}

#[test]
fn mute_flag_exists_for_silent_runs() {
    // os testes e a CI rodam o programa com AURORA_MUTE para não tocar a abertura
    assert!(include_str!("sound.rs").contains("AURORA_MUTE"));
}

// ───────────────────────── jogo duplicado no PS Vita ─────────────────────────

fn vita_dump(t: &Tmp, rel: &str, id: &str) {
    t.file(&format!("{rel}/eboot.bin"), b"SCE\0");
    t.file(
        &format!("{rel}/sce_sys/param.sfo"),
        &sfo(&[("TITLE", "GRAVITY RUSH"), ("TITLE_ID", id)]),
    );
}

#[test]
fn the_same_vita_game_in_two_files_shows_up_once() {
    let t = Tmp::new("vitadup");
    vita_dump(
        &t,
        "PSVITA/GRAVITY RUSH/GRAVITY RUSH (PCSA00011)/app/PCSA00011",
        "PCSA00011",
    );
    // a outra cópia: arquivo .vpk com o mesmo jogo (zip com eboot.bin e sce_sys)
    let src = t.0.join("vpksrc");
    vita_dump(&t, "vpksrc", "PCSF00024");
    let vpk = t.0.join("PSVITA/GRAVITY RUSH/GRAVITY RUSH (PCSF00024).vpk");
    assert!(crate::archives::tar()
        .args(["--format", "zip", "-cf"])
        .arg(&vpk)
        .arg("-C")
        .arg(&src)
        .args(["eboot.bin", "sce_sys"])
        .status()
        .unwrap()
        .success());
    std::fs::remove_dir_all(&src).unwrap();
    let games = library::scan(&[t.0.join("PSVITA")], &[]);
    let vita: Vec<&Game> = games.iter().filter(|g| g.system == "psvita").collect();
    assert_eq!(
        vita.len(),
        1,
        "Gravity Rush duplicado: {:?}",
        vita.iter().map(|g| &g.path).collect::<Vec<_>>()
    );
    assert!(vita[0].path.is_dir(), "deveria valer a pasta extraída, não o .vpk");
}

#[test]
fn deduping_keeps_the_best_copy_and_the_users_progress() {
    let t = Tmp::new("vitamerge");
    vita_dump(&t, "a/Jogo", "PCSA00001");
    let dir = t.0.join("a/Jogo");
    let vpk = t.file("a/Jogo.vpk", b"x");
    let mk = |path: PathBuf, title: &str, sys: &str| Game {
        id: library::game_id(&path),
        path,
        title: title.into(),
        system: sys.into(),
        local_cover: None,
        favorite: false,
        last_played: 0,
        play_secs: 0,
        gfx: None,
        sys_locked: false,
        hidden: false,
        cloud_off: false,
    };
    let mut a = mk(vpk.clone(), "Jogo", "psvita");
    a.favorite = true;
    a.play_secs = 900;
    a.last_played = 50;
    let b = mk(dir.clone(), "jogo ", "psvita"); // mesmo título (sem diferenciar maiúsculas/espaços)
    let other_console = mk(t.0.join("a/Jogo.gba"), "Jogo", "gba"); // outro console nunca é mesclado
    let mut v = vec![a, b, other_console];
    library::dedupe_vita(&mut v);
    assert_eq!(v.len(), 2);
    let vita = v.iter().find(|g| g.system == "psvita").unwrap();
    assert_eq!(vita.path, dir);
    assert!(
        vita.favorite && vita.play_secs == 900 && vita.last_played == 50,
        "perdeu favorito/horas"
    );
    assert!(v.iter().any(|g| g.system == "gba"));
}

#[test]
fn different_vita_games_are_never_merged() {
    let mk = |t: &str| Game {
        id: t.into(),
        path: PathBuf::from(format!("D:/x/{t}.vpk")),
        title: t.into(),
        system: "psvita".into(),
        local_cover: None,
        favorite: false,
        last_played: 0,
        play_secs: 0,
        gfx: None,
        sys_locked: false,
        hidden: false,
        cloud_off: false,
    };
    let mut v = vec![mk("Gravity Rush"), mk("Gravity Rush 2"), mk("Persona 4 Golden")];
    library::dedupe_vita(&mut v);
    assert_eq!(v.len(), 3);
}

/// Os exemplos são escritos com "\\"; fora do Windows o separador é "/".
fn sample(p: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(p.replace('\\', std::path::MAIN_SEPARATOR_STR))
}

#[cfg(not(windows))]
#[test]
fn linux_emulators_are_recognised_without_exe() {
    let found = |id: &str, name: &str| emulators::exe_matches(emulators::by_id(id).unwrap(), name);
    assert!(found("mgba", "mgba-qt") && found("mgba", "mGBA-0.10.AppImage"));
    assert!(found("dolphin", "dolphin-emu") && !found("dolphin", "dolphin"));
    assert!(!found("mgba", "mgba.6.gz") && !found("pcsx2", "pcsx2-updater"));
}
