//! Navegar entre jogos e consoles, favoritos, busca, sair, primeira abertura e tempo de jogo.
#![allow(unused_imports)]
mod common;
use common::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn e2e_navigation_between_games_and_systems() {
    if skip() {
        return;
    }
    let (_r, s) = run_script(
        "nav",
        "right,right,left,tabnext,tabnext,tabprev,tabprev,tabnext,tabnext,tabnext,right",
    );
    let at = |i: usize| (&s[i].tab[..], &s[i].sel[..], s[i].n);
    assert_eq!(at(0), ("Início", "Beta", 4), "{s:#?}");
    assert_eq!(s[1].sel, "Gamma");
    assert_eq!(s[2].sel, "Beta", "esquerda volta um jogo");
    assert_eq!(
        (&s[3].tab[..], s[3].n),
        ("Favoritos", 0),
        "sem favoritos a aba fica vazia"
    );
    assert_eq!((&s[4].tab[..], s[4].n), ("PlayStation 2", 1), "só os jogos do PS2");
    assert_eq!(s[5].tab, "Favoritos");
    assert_eq!(s[6].tab, "Início");
    assert_eq!((&s[9].tab[..], s[9].n), ("Game Boy Advance", 3), "só os jogos do GBA");
    assert!(s.iter().all(|x| x.screen == "home"));
}

#[test]
fn e2e_favorites_work_and_survive_a_restart() {
    if skip() {
        return;
    }
    let (mut r, s) = run_script("fav", "fav,right,fav,fav,tabnext");
    assert_eq!(
        (&s[4].tab[..], s[4].n, &s[4].sel[..]),
        ("Favoritos", 1, "Alpha"),
        "{s:#?}"
    );
    let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap();
    let fav_of = |t: &str, lib: &str| -> bool {
        let i = lib
            .find(&format!("\"title\": \"{t}\""))
            .or_else(|| lib.find(&format!("\"title\":\"{t}\"")))
            .expect(t);
        let rest = &lib[i..];
        let j = rest.find("\"favorite\"").expect("favorite");
        rest[j..].split(',').next().unwrap().contains("true")
    };
    assert!(fav_of("Alpha", &lib), "Alpha favoritado");
    assert!(!fav_of("Beta", &lib), "Beta: dois toques = desfavoritado");
    // reabre: o favorito continua lá
    let _ = r.child.kill();
    let _ = r.child.wait();
    let _ = std::fs::remove_file(r.data.join("debug.log"));
    r.child = spawn(&r.data, "tabnext");
    let log = wait_log(&mut r, "script done", 30);
    let s = steps(&log);
    assert_eq!(
        (&s[0].tab[..], s[0].n, &s[0].sel[..]),
        ("Favoritos", 1, "Alpha"),
        "{s:#?}"
    );
}

#[test]
fn e2e_settings_toggles_are_saved() {
    if skip() {
        return;
    }
    let (r, s) = run_script(
        "settings",
        "settings,to:Jogos em tela cheia,accept,to:FPS,accept,to:Sincroniza,accept,back",
    );
    assert!(s.iter().any(|x| x.act == "Settings" && x.screen == "settings"));
    assert!(s.iter().any(|x| x.act == "Accept" && x.item.contains("FPS")), "{s:#?}");
    assert_eq!(s.last().unwrap().screen, "home", "B volta para o início");
    let cfg = std::fs::read_to_string(r.data.join("config.toml")).unwrap();
    assert!(cfg.contains("show_stats = true"), "FPS ligado\n{cfg}");
    assert!(cfg.contains("fullscreen_games = false"), "tela cheia desligada\n{cfg}");
    assert!(cfg.contains("cloud_auto = false"), "sincronização desligada\n{cfg}");
}

/// "Capas em 3D": começa desligada, liga e desliga com o botão A e fica guardada.
#[test]
fn e2e_settings_cover_3d_toggles_and_is_saved() {
    if skip() {
        return;
    }
    let (r, s) = run_script("cover3d", "settings,to:Capas em 3D,accept,back");
    assert!(
        s.iter().any(|x| x.act == "Accept" && x.item.contains("Capas em 3D")),
        "{s:#?}"
    );
    let cfg = std::fs::read_to_string(r.data.join("config.toml")).unwrap();
    assert!(cfg.contains("cover_3d = true"), "capa em 3D ligada\n{cfg}");
    let (r2, _) = run_script("cover3d-twice", "settings,to:Capas em 3D,accept,accept,back");
    let cfg2 = std::fs::read_to_string(r2.data.join("config.toml")).unwrap();
    assert!(
        cfg2.contains("cover_3d = false"),
        "ligar e desligar volta ao começo\n{cfg2}"
    );
}

#[test]
fn e2e_search_and_game_options_open_and_close() {
    if skip() {
        return;
    }
    let (_r, s) = run_script("screens", "search,settings,menu,back,tabnext,menu,menu");
    assert_eq!(s[0].screen, "osk", "SELECT abre a busca");
    assert_eq!(s[1].screen, "home", "START conclui a busca");
    assert_eq!(s[2].screen, "gamemenu", "X abre as opções do jogo");
    assert_eq!(s[3].screen, "home", "B fecha as opções");
}

#[test]
fn e2e_quit_from_settings_closes_the_program() {
    if skip() {
        return;
    }
    let mut r = start_with("quit", "settings,up,accept", library_setup);
    let end = Instant::now() + Duration::from_secs(25);
    let status = loop {
        if let Some(s) = r.child.try_wait().unwrap() {
            break s;
        }
        assert!(Instant::now() < end, "'Sair do Aurora' não fechou o programa");
        std::thread::sleep(Duration::from_millis(80));
    };
    assert!(status.success(), "saiu com erro: {status}");
    assert!(!r.data.join("crash.log").exists());
}

#[test]
fn e2e_first_run_asks_who_is_playing() {
    if skip() {
        return;
    }
    // dados vazios: o Aurora pede o nome do jogador no teclado da tela, sem janelas do Windows
    let mut r = start_with("onboarding", "noop", |_, _| {});
    wait_log(&mut r, "screen osk", 20);
    assert!(!r.data.join("crash.log").exists());
}

#[test]
fn e2e_playing_a_game_records_it_in_the_library() {
    if skip() {
        return;
    }
    let mut r = start_with("played", "accept", |data, roms| {
        library_setup(data, roms);
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        let mut t = std::fs::read_to_string(data.join("config.toml")).unwrap();
        t += &format!("[emu_manual]\nmgba = {:?}\n", fake.to_string_lossy());
        std::fs::write(data.join("config.toml"), t).unwrap();
    });
    let log = wait_log(&mut r, "exited after", 30);
    assert!(log.contains("launch Alpha"), "{log}");
    wait_until(10, "gravar o último jogo na biblioteca", || {
        let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap_or_default();
        lib.find("\"last_played\"").is_some_and(|i| {
            !lib[i..].split(',').next().unwrap().trim().ends_with(": 0")
                && !lib[i..].split(',').next().unwrap().trim().ends_with(":0")
        })
    });
}

/// Ponta a ponta com a INTERNET de verdade (por isso `#[ignore]`: rode com `cargo test --release --test smoke -- --ignored`).
/// Abre o Aurora com jogos conhecidos de vários consoles e confere que TODOS ganham capa de caixa, sem usar a API do GitHub.
#[test]
#[ignore]
fn e2e_real_network_every_game_gets_a_box_cover() {
    let games = [
        ("GBA", "Super Mario Advance 2 - Super Mario World (USA, Australia).gba"),
        ("GameCube", "Battle Stadium D.O.N (Japan).iso"),
        ("PSP", "NARUTO SHIPPUDEN - Ultimate Ninja Impact.iso"),
        ("PS2", "DragonBall Z - Budokai Tenkaichi 3.iso"),
        ("PS2", "Naruto Shippuden - Ultimate Ninja 4.iso"),
        ("PS2", "Naruto Shippuden - Ultimate Ninja 5.iso"),
        ("GameCube", "Simpsons, The - Hit & Run.iso"),
    ];
    let mut r = start_with("covers", "noop", |data, roms| {
        for (d, n) in games {
            std::fs::create_dir_all(roms.join(d)).unwrap();
            std::fs::write(roms.join(d).join(n), b"x").unwrap();
        }
        std::fs::write(
            data.join("config.toml"),
            format!(
                "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n",
                roms.to_string_lossy()
            ),
        )
        .unwrap();
    });
    let covers = r.data.join("covers");
    wait_until(120, "todas as capas de caixa chegarem", || {
        assert!(r.child.try_wait().unwrap().is_none(), "o Aurora fechou");
        let n = |ext: &str| {
            std::fs::read_dir(&covers).map_or(0, |d| {
                d.flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == ext))
                    .count()
            })
        };
        n("jpg") == games.len() && n("box") == games.len()
    });
}
