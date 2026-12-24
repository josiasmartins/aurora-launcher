//! Tela "Detalhes do jogo": abre pelo menu do jogo (X), mostra o que está guardado sem precisar de rede,
//! rola, fecha com B e abre o jogo com A.
mod common;
use common::*;
use std::path::PathBuf;

fn game_id(path: &std::path::Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn setup(seed: bool) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        let rom = roms.join("GBA").join("Jogo Detalhado.gba");
        std::fs::write(&rom, b"rom").unwrap();
        let id = game_id(&rom);
        std::fs::create_dir_all(data.join("covers")).unwrap();
        let mut flat = image::RgbImage::new(60, 80);
        for p in flat.pixels_mut() {
            *p = image::Rgb([30, 80, 160]);
        }
        flat.save(data.join("covers").join(format!("{id}.jpg"))).unwrap();
        std::fs::write(data.join("covers").join(format!("{id}.nobox")), "").unwrap();
        if seed {
            std::fs::create_dir_all(data.join("details")).unwrap();
            let long = "Uma aventura longa. ".repeat(80);
            std::fs::write(
                data.join("details").join(format!("{id}.json")),
                format!(
                    r#"{{"title":"Jogo Detalhado","synopsis":"{long}","genres":["Aventura"],"developers":["Estúdio Teste"],"publishers":["Editora Teste"],"year":2004,"url":"https://exemplo.org","lang":"pt","v":2}}"#
                ),
            )
            .unwrap();
        }
        // emulador de mentira: sem ele o teste abriria o que estiver instalado na máquina
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        std::fs::write(
            data.join("config.toml"),
            format!(
                "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
                roms.to_string_lossy(),
                fake.to_string_lossy()
            ),
        )
        .unwrap();
    }
}

#[test]
fn e2e_details_open_from_the_game_menu_and_show_the_saved_data_without_network() {
    if skip() {
        return;
    }
    // X abre o menu do jogo; "Detalhes do jogo" é o 2º item
    let mut r = start_with("det-open", "menu,down,accept,wait,wait,wait", setup(true));
    let log = wait_log(&mut r, "script done", 30);
    assert!(log.contains("screen details"), "a tela de detalhes abriu\n{log}");
    assert!(
        log.contains("detalhes: Jogo Detalhado (pronto)"),
        "mostra o que estava guardado\n{log}"
    );
    assert!(
        !log.contains("detalhes: buscando"),
        "com os dados guardados não busca na rede\n{log}"
    );
}

#[test]
fn e2e_details_scroll_and_back_return_to_the_home_screen() {
    if skip() {
        return;
    }
    let mut r = start_with(
        "det-back",
        "menu,down,accept,wait,down,down,down,pagedown,up,wait,back,wait",
        setup(true),
    );
    let log = wait_log(&mut r, "script done", 30);
    let opened = log.find("screen details").expect("abriu");
    let after = &log[opened..];
    assert!(after.contains("screen home"), "B volta para a tela inicial\n{log}");
    assert!(!log.contains("panicked"), "rolar não derruba o programa\n{log}");
}

#[test]
fn e2e_details_for_a_game_without_saved_data_start_a_search_in_the_background() {
    if skip() {
        return;
    }
    let mut r = start_with("det-search", "menu,down,accept,wait,wait,wait,wait", setup(false));
    let log = wait_log(&mut r, "script done", 40);
    assert!(
        log.contains("detalhes: buscando Jogo Detalhado"),
        "pede os dados em segundo plano\n{log}"
    );
    assert!(
        log.contains("detalhes: Jogo Detalhado (carregando)"),
        "mostra 'buscando' sem travar a tela\n{log}"
    );
}

#[test]
fn e2e_details_play_from_the_details_screen_closes_it() {
    if skip() {
        return;
    }
    let mut r = start_with("det-play", "menu,down,accept,wait,accept,wait", setup(true));
    let log = wait_log(&mut r, "script done", 30);
    let opened = log.find("screen details").expect("abriu");
    assert!(
        log[opened..].contains("launch Jogo Detalhado (gba)"),
        "A abre o jogo a partir dos detalhes\n{log}"
    );
    assert!(
        !log[opened..].contains("act Accept -> details"),
        "a tela de detalhes fechou\n{log}"
    );
}
