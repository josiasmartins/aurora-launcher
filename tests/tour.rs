//! "Como usar o Aurora": aparece uma vez, passa pelos dez cartões e volta pelas Configurações.
mod common;
use common::*;

/// Abre o Aurora com um usuário já criado mas sem ter visto o tutorial.
fn open(name: &str, script: &str, seen: bool) -> (Run, Vec<Step>) {
    let mut r = start_env(name, script, move |data, roms| {
        library_setup(data, roms);
        if seen {
            let cfg = std::fs::read_to_string(data.join("config.toml")).unwrap();
            std::fs::write(data.join("config.toml"), format!("full_tour_done = true\n{cfg}")).unwrap();
        }
        vec![
            ("AURORA_TOUR".into(), "1".into()),
            ("AURORA_PADS".into(), "xbox".into()),
        ]
    });
    let log = wait_log(&mut r, "script done", 30);
    (r, steps(&log))
}

fn seen(r: &Run) -> bool {
    std::fs::read_to_string(r.data.join("config.toml"))
        .unwrap()
        .contains("full_tour_done = true")
}

fn screens(s: &[Step]) -> Vec<&str> {
    s.iter().map(|s| s.screen.as_str()).collect()
}

#[test]
fn e2e_tour_shows_on_the_first_run_and_ten_presses_start_playing() {
    if skip() {
        return;
    }
    let (r, s) = open(
        "tour-first",
        "accept,accept,accept,accept,accept,accept,accept,accept,accept,accept",
        false,
    );
    assert_eq!(
        screens(&s),
        ["tour", "tour", "tour", "tour", "tour", "tour", "tour", "tour", "tour", "home"]
    );
    assert!(seen(&r), "o tutorial não pode voltar na próxima abertura");
}

#[test]
fn e2e_tour_can_be_skipped_at_once() {
    if skip() {
        return;
    }
    let (r, s) = open("tour-skip", "back", false);
    assert_eq!(screens(&s), ["home"]);
    assert!(seen(&r));
}

#[test]
fn e2e_tour_stays_away_once_seen_and_reopens_from_settings() {
    if skip() {
        return;
    }
    let (_r, s) = open("tour-again", "settings,to:Como usar,accept,right,back,back", true);
    assert_eq!(s[0].screen, "settings", "não deveria abrir sozinho");
    let v = screens(&s);
    assert_eq!(v[v.len() - 3..], ["tour", "tour", "home"], "{v:?}");
}
