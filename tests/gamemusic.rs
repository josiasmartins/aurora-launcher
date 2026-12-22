//! Música do jogo (PSP e PS3): lê o SND0.AT3 do ISO, decodifica e toca ao selecionar; some ao abrir o jogo.
mod common;
use common::*;
use std::path::PathBuf;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// ATRAC3+ estéreo só com silêncio (cabeçalho igual ao dos SND0.AT3 do PSP).
fn silent_at3() -> Vec<u8> {
    let extra = hex("2200000803000000bfaa23e958cb7144a119fffa01e4ce620100282e0000000000000000");
    let mut fmt = vec![];
    fmt.extend_from_slice(&0xFFFEu16.to_le_bytes());
    fmt.extend_from_slice(&2u16.to_le_bytes());
    fmt.extend_from_slice(&44100u32.to_le_bytes());
    fmt.extend_from_slice(&8096u32.to_le_bytes());
    fmt.extend_from_slice(&376u16.to_le_bytes());
    fmt.extend_from_slice(&0u16.to_le_bytes());
    fmt.extend_from_slice(&extra);
    let mut data = vec![];
    for _ in 0..8 {
        let mut f = vec![0u8; 376];
        f[0] = 0b0110_0000;
        data.extend_from_slice(&f);
    }
    let mut o = b"RIFF".to_vec();
    o.extend_from_slice(&((4 + 8 + fmt.len() + 8 + data.len()) as u32).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    o.extend_from_slice(&fmt);
    o.extend_from_slice(b"data");
    o.extend_from_slice(&(data.len() as u32).to_le_bytes());
    o.extend_from_slice(&data);
    o
}

/// ISO 9660 mínima: raiz -> PSP_GAME -> SND0.AT3 (ou só a pasta, sem o arquivo de música).
fn tiny_iso(payload: Option<&[u8]>) -> Vec<u8> {
    let plen = payload.map_or(0, |p| p.len());
    let mut img = vec![0u8; 24 * 2048 + plen.max(2048)];
    let rec = |lba: u32, len: u32, name: &str, dir: bool| -> Vec<u8> {
        let mut r = vec![0u8; 33 + name.len() + (name.len() + 1) % 2];
        r[0] = r.len() as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&len.to_le_bytes());
        r[25] = if dir { 2 } else { 0 };
        r[32] = name.len() as u8;
        r[33..33 + name.len()].copy_from_slice(name.as_bytes());
        r
    };
    img[16 * 2048 + 1..16 * 2048 + 6].copy_from_slice(b"CD001");
    let root = rec(20, 2048, "\0", true);
    img[16 * 2048 + 156..16 * 2048 + 156 + root.len()].copy_from_slice(&root);
    let d = rec(21, 2048, "PSP_GAME", true);
    img[20 * 2048..20 * 2048 + d.len()].copy_from_slice(&d);
    if let Some(p) = payload {
        let f = rec(22, p.len() as u32, "SND0.AT3;1", false);
        img[21 * 2048..21 * 2048 + f.len()].copy_from_slice(&f);
        img[22 * 2048..22 * 2048 + p.len()].copy_from_slice(p);
    }
    img
}

struct Setup {
    music: bool,
    system_dir: &'static str,
    rom: &'static str,
    with_snd0: bool,
}

fn setup(s: &'static Setup) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        std::fs::create_dir_all(roms.join(s.system_dir)).unwrap();
        let iso = if s.with_snd0 {
            tiny_iso(Some(&silent_at3()))
        } else {
            tiny_iso(None)
        };
        std::fs::write(roms.join(s.system_dir).join(s.rom), iso).unwrap();
        std::fs::write(
            data.join("config.toml"),
            format!(
                "first_run_done = true\naccount_asked = true\ngame_music = {}\nrom_dirs = [{:?}]\n",
                s.music,
                roms.to_string_lossy()
            ),
        )
        .unwrap();
    }
}

#[test]
fn e2e_game_music_plays_the_snd0_of_the_selected_psp_game() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        music: true,
        system_dir: "PSP",
        rom: "Jogo Musical.iso",
        with_snd0: true,
    };
    let mut r = start_with("mus-on", "wait,wait,wait", setup(&S));
    let log = wait_log(&mut r, "música: tocando Jogo Musical", 25);
    assert!(
        log.contains("música: tocando Jogo Musical"),
        "tocou a música do jogo\n{log}"
    );
    assert!(log.contains("44100 Hz"), "decodificou o ATRAC3+ (44,1 kHz)\n{log}");
}

#[test]
fn e2e_game_music_is_silent_when_the_option_is_off() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        music: false,
        system_dir: "PSP",
        rom: "Jogo Musical.iso",
        with_snd0: true,
    };
    let mut r = start_with("mus-off", "wait,wait,wait,wait,wait,wait", setup(&S));
    let log = wait_log(&mut r, "script done", 30);
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or(log);
    assert!(!log.contains("música:"), "desligada: nem lê o jogo\n{log}");
}

#[test]
fn e2e_game_music_skips_games_without_snd0_and_consoles_without_music() {
    if skip() {
        return;
    }
    static NO_SND: Setup = Setup {
        music: true,
        system_dir: "PSP",
        rom: "Jogo Mudo.iso",
        with_snd0: false,
    };
    let mut r = start_with("mus-nosnd", "wait,wait,wait", setup(&NO_SND));
    let log = wait_log(&mut r, "música: Jogo Mudo não tem SND0.AT3", 25);
    assert!(!log.contains("música: tocando"), "{log}");
    drop(r);
    static GBA: Setup = Setup {
        music: true,
        system_dir: "GBA",
        rom: "Jogo Gba.gba",
        with_snd0: true,
    };
    let mut r2 = start_with("mus-gba", "wait,wait,wait,wait,wait,wait", setup(&GBA));
    let _ = wait_log(&mut r2, "script done", 30);
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let log2 = std::fs::read_to_string(r2.data.join("debug.log")).unwrap_or_default();
    assert!(!log2.contains("música:"), "GBA não tem música de jogo\n{log2}");
}

#[test]
fn e2e_game_music_stops_when_the_game_is_opened() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        music: true,
        system_dir: "PSP",
        rom: "Jogo Musical.iso",
        with_snd0: true,
    };
    // espera a música começar e abre o jogo (A): a música para
    let mut r = start_with(
        "mus-stop",
        "wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,wait,accept,wait",
        setup(&S),
    );
    let log = wait_log(&mut r, "script done", 40);
    let played = log.find("música: tocando").expect("tocou antes de abrir o jogo");
    let launched = log.find("launch Jogo Musical").expect("abriu o jogo");
    assert!(played < launched, "a música veio antes\n{log}");
    let stopped = log[played..].find("música: parada").map(|i| i + played);
    assert!(
        stopped.is_some_and(|i| i <= launched + 200),
        "a música para ao abrir o jogo\n{log}"
    );
}

#[test]
fn e2e_settings_game_music_toggles_and_is_saved() {
    if skip() {
        return;
    }
    let (r, s) = run_script("gamemusic", "settings,to:Música do jogo,accept,back");
    assert!(
        s.iter().any(|x| x.act == "Accept" && x.item.contains("Música do jogo")),
        "{s:#?}"
    );
    let cfg = std::fs::read_to_string(r.data.join("config.toml")).unwrap();
    assert!(cfg.contains("game_music = true"), "música do jogo ligada\n{cfg}");
    let (r2, _) = run_script("gamemusic-twice", "settings,to:Música do jogo,accept,accept,back");
    let cfg2 = std::fs::read_to_string(r2.data.join("config.toml")).unwrap();
    assert!(
        cfg2.contains("game_music = false"),
        "ligar e desligar volta ao começo\n{cfg2}"
    );
}
