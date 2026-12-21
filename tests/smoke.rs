//! Teste de fumaça: abre o Aurora.exe de verdade (dados isolados, sem som) e confere que ele
//! sobe, não cai e monta a biblioteca. Abre uma janela por alguns segundos.
//! Pule com AURORA_SKIP_GUI_TESTS=1 (a CI do GitHub não tem placa de vídeo).
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// No máximo 8 Auroras abertos ao mesmo tempo: com dezenas de janelas juntas o computador engasga e os testes dão falso alarme.
static SLOTS: (std::sync::Mutex<usize>, std::sync::Condvar) = (std::sync::Mutex::new(0), std::sync::Condvar::new());
struct Slot;
impl Slot {
    fn take() -> Slot {
        let mut n = SLOTS.0.lock().unwrap();
        while *n >= 8 {
            n = SLOTS.1.wait(n).unwrap();
        }
        *n += 1;
        Slot
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        *SLOTS.0.lock().unwrap() -= 1;
        SLOTS.1.notify_one();
    }
}

struct Run {
    child: Child,
    data: PathBuf,
    _slot: Slot,
}
impl Drop for Run {
    fn drop(&mut self) {
        // fecha o Aurora e o "jogo" que ele abriu
        let _ = Command::new("taskkill").args(["/PID", &self.child.id().to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(self.data.parent().unwrap());
    }
}

fn skip() -> bool {
    std::env::var_os("AURORA_SKIP_GUI_TESTS").is_some()
}

fn start(name: &str, setup: impl FnOnce(&PathBuf, &PathBuf)) -> Run {
    start_with(name, "", setup)
}

fn start_with(name: &str, script: &str, setup: impl FnOnce(&PathBuf, &PathBuf)) -> Run {
    let root = std::env::temp_dir().join(format!("aurora-smoke-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let slot = Slot::take();
    let (data, roms) = (root.join("data"), root.join("roms"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&roms).unwrap();
    setup(&data, &roms);
    let child = spawn(&data, script);
    Run { child, data, _slot: slot }
}

fn spawn(data: &PathBuf, script: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_aurora"))
        .env("AURORA_DATA", data)
        .env("AURORA_MUTE", "1")
        .envs(if script.is_empty() { vec![] } else { vec![("AURORA_SCRIPT", script), ("AURORA_NOSPLASH", "1"), ("AURORA_LOG", "1")] })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("não abriu o Aurora.exe")
}

fn alive_for(r: &mut Run, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if r.child.try_wait().unwrap().is_some() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

#[test]
fn first_run_opens_and_stays_open() {
    if skip() {
        return;
    }
    let mut r = start("first", |_, _| {});
    assert!(alive_for(&mut r, 6), "o Aurora fechou sozinho na primeira abertura");
    assert!(!r.data.join("crash.log").exists(), "crash.log: {}", std::fs::read_to_string(r.data.join("crash.log")).unwrap_or_default());
}

#[test]
fn it_builds_the_library_from_the_rom_folders() {
    if skip() {
        return;
    }
    let mut r = start("library", |data, roms| {
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        std::fs::write(roms.join("GBA").join("Jogo de Teste (USA).gba"), b"rom").unwrap();
        let toml = format!("first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n", roms.to_string_lossy());
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    let lib = r.data.join("library.json");
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end && !lib.exists() {
        assert!(r.child.try_wait().unwrap().is_none(), "o Aurora fechou durante a varredura");
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(lib.exists(), "o Aurora não salvou a biblioteca em 20 s");
    let text = std::fs::read_to_string(&lib).unwrap();
    assert!(text.contains("Jogo de Teste") && text.contains("\"gba\""), "{text}");
    assert!(alive_for(&mut r, 2));
    assert!(!r.data.join("crash.log").exists());
}

#[test]
fn a_corrupted_config_and_library_do_not_crash_it() {
    if skip() {
        return;
    }
    let mut r = start("corrupt", |data, _| {
        std::fs::write(data.join("config.toml"), "isto = não é [ toml válido").unwrap();
        std::fs::write(data.join("library.json"), "{ json quebrado").unwrap();
    });
    assert!(alive_for(&mut r, 6), "arquivos corrompidos derrubaram o Aurora");
    assert!(!r.data.join("crash.log").exists());
}

fn wait_log(r: &mut Run, needle: &str, secs: u64) -> String {
    let log = r.data.join("debug.log");
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let t = std::fs::read_to_string(&log).unwrap_or_default();
        if t.contains(needle) {
            return t;
        }
        assert!(r.child.try_wait().unwrap().is_none(), "o Aurora fechou antes de '{needle}':\n{t}");
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("'{needle}' não apareceu em {secs} s:\n{}", std::fs::read_to_string(&log).unwrap_or_default());
}

/// Ponta a ponta com o exe real: um roteiro de botões (como o controle faria) percorre as telas e abre um jogo
/// com um "emulador" de mentira. Confere as telas visitadas, que o jogo foi lançado e que nada cai.
#[test]
fn the_whole_app_walks_through_screens_and_launches_a_game() {
    if skip() {
        return;
    }
    let mut run = start_with("e2e", "settings,down,down,right,left,back,settings,settings,tabnext,tabprev,menu,back,accept", |data, roms| {
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        std::fs::write(roms.join("GBA").join("Jogo de Teste (USA).gba"), b"rom").unwrap();
        let fake = data.join("mgba.exe");
        std::fs::copy(r"C:\Windows\System32\cmd.exe", &fake).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            roms.to_string_lossy(),
            fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    let log = wait_log(&mut run, "script done", 40);
    let acts: Vec<&str> = log.lines().filter(|l| l.starts_with("act ")).collect();
    assert!(acts.iter().any(|l| l.starts_with("act Settings -> settings")), "START não abriu a Configuração:\n{log}");
    assert!(acts.iter().any(|l| l.starts_with("act Back -> home")), "B não voltou para o início:\n{log}");
    assert!(acts.iter().any(|l| l.starts_with("act Menu -> gamemenu")), "X não abriu as opções do jogo:\n{log}");
    assert!(log.contains("launch Jogo de Teste (USA) (gba)") || log.contains("launch Jogo de Teste"), "o jogo não foi lançado:\n{log}");
    assert!(!log.contains("no emulator"), "emulador não encontrado:\n{log}");
    assert!(!run.data.join("crash.log").exists(), "crash.log: {}", std::fs::read_to_string(run.data.join("crash.log")).unwrap_or_default());
}

fn wait_until(secs: u64, what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    panic!("{what}: não aconteceu em {secs} s");
}

/// Ponta a ponta do SAVE com o exe real: abre o jogo (emulador de mentira grava um save ao lado da ROM),
/// confere que o save subiu sozinho para a pasta da nuvem; depois simula um PC novo (apaga o save local),
/// abre o Aurora de novo e confere que o save volta sozinho.
#[test]
fn a_game_save_goes_to_the_cloud_by_itself_and_comes_back_on_a_new_pc() {
    if skip() {
        return;
    }
    let script = "settings,back,settings,back,tabnext,tabprev,settings,back,accept";
    let mut cloud = PathBuf::new();
    let mut rom = PathBuf::new();
    let mut run = start_with("save", script, |data, roms| {
        cloud = data.parent().unwrap().join("OneDrive");
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        rom = roms.join("GBA").join("Jogo de Teste (USA).gba");
        std::fs::write(&rom, b"rom").unwrap();
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_dir = {:?}\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            cloud.to_string_lossy(), roms.to_string_lossy(), fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    let sav = rom.with_extension("sav");
    let in_cloud = |c: &PathBuf| {
        walkdir_find(c, "Jogo de Teste (USA).sav").map(|p| std::fs::read(p).unwrap_or_default())
    };
    // 1) o jogo roda, grava o save, e o Aurora o envia para a nuvem sem ninguém pedir
    wait_until(30, "o save chegar na pasta da nuvem", || in_cloud(&cloud).as_deref() == Some(b"SAVE".as_slice()));
    assert!(sav.exists());
    // 2) PC novo: some o save local, o Aurora é reaberto (sem roteiro) e baixa da nuvem sozinho
    let _ = run.child.kill();
    let _ = run.child.wait();
    std::fs::remove_file(&sav).unwrap();
    run.child = spawn(&run.data, "");
    wait_until(30, "o save voltar da nuvem", || std::fs::read(&sav).map_or(false, |b| b == b"SAVE"));
    assert!(!run.data.join("crash.log").exists());
}

fn walkdir_find(root: &PathBuf, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = walkdir_find(&p, name) {
                return Some(f);
            }
        } else if p.file_name().map_or(false, |n| n == name) {
            return Some(p);
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Ponta a ponta por funcionalidade: cada teste abre o Aurora.exe real, aperta botões por roteiro e confere
// o que o programa registra (debug.log), grava (config.toml, library.json) ou faz (sair).
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Step {
    act: String,
    screen: String,
    tab: String,
    sel: String,
    n: usize,
    item: String,
}

fn steps(log: &str) -> Vec<Step> {
    log.lines()
        .filter_map(|l| {
            let l = l.strip_prefix("act ")?;
            let (act, rest) = l.split_once(" -> ")?;
            let mut f = rest.split(" | ");
            let screen = f.next()?.to_string();
            let mut s = Step { act: act.into(), screen, ..Default::default() };
            for kv in f {
                match kv.split_once('=') {
                    Some(("tab", v)) => s.tab = v.into(),
                    Some(("sel", v)) => s.sel = v.into(),
                    Some(("n", v)) => s.n = v.parse().unwrap_or(0),
                    Some(("item", v)) => s.item = v.into(),
                    _ => {}
                }
            }
            Some(s)
        })
        .collect()
}

fn library_setup(data: &PathBuf, roms: &PathBuf) {
    for (dir, name) in [("GBA", "Alpha (USA).gba"), ("GBA", "Beta (USA).gba"), ("GBA", "Gamma (USA).gba"), ("PS2", "Zeta.iso")] {
        std::fs::create_dir_all(roms.join(dir)).unwrap();
        std::fs::write(roms.join(dir).join(name), b"rom").unwrap();
    }
    let toml = format!("first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n", roms.to_string_lossy());
    std::fs::write(data.join("config.toml"), toml).unwrap();
}

/// Abre com a biblioteca de teste, roda o roteiro até o fim e devolve (execução, passos registrados).
fn run_script(name: &str, script: &str) -> (Run, Vec<Step>) {
    let mut r = start_with(name, script, library_setup);
    let log = wait_log(&mut r, "script done", 30);
    (r, steps(&log))
}

#[test]
fn e2e_navigation_between_games_and_systems() {
    if skip() {
        return;
    }
    let (_r, s) = run_script("nav", "right,right,left,tabnext,tabnext,tabprev,tabprev,tabnext,tabnext,tabnext,right");
    let at = |i: usize| (&s[i].tab[..], &s[i].sel[..], s[i].n);
    assert_eq!(at(0), ("Início", "Beta", 4), "{s:#?}");
    assert_eq!(s[1].sel, "Gamma");
    assert_eq!(s[2].sel, "Beta", "esquerda volta um jogo");
    assert_eq!((&s[3].tab[..], s[3].n), ("Favoritos", 0), "sem favoritos a aba fica vazia");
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
    assert_eq!((&s[4].tab[..], s[4].n, &s[4].sel[..]), ("Favoritos", 1, "Alpha"), "{s:#?}");
    let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap();
    let fav_of = |t: &str, lib: &str| -> bool {
        let i = lib.find(&format!("\"title\": \"{t}\"")).or_else(|| lib.find(&format!("\"title\":\"{t}\""))).expect(t);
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
    assert_eq!((&s[0].tab[..], s[0].n, &s[0].sel[..]), ("Favoritos", 1, "Alpha"), "{s:#?}");
}

#[test]
fn e2e_settings_toggles_are_saved() {
    if skip() {
        return;
    }
    let (r, s) = run_script("settings", "settings,to:FPS,accept,to:Jogos em tela cheia,accept,to:Sincroniza,accept,back");
    assert!(s.iter().any(|x| x.act == "Settings" && x.screen == "settings"));
    assert!(s.iter().any(|x| x.act == "Accept" && x.item.contains("FPS")), "{s:#?}");
    assert_eq!(s.last().unwrap().screen, "home", "B volta para o início");
    let cfg = std::fs::read_to_string(r.data.join("config.toml")).unwrap();
    assert!(cfg.contains("show_stats = true"), "FPS ligado\n{cfg}");
    assert!(cfg.contains("fullscreen_games = false"), "tela cheia desligada\n{cfg}");
    assert!(cfg.contains("cloud_auto = false"), "sincronização desligada\n{cfg}");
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
        lib.find("\"last_played\"").map_or(false, |i| !lib[i..].split(',').next().unwrap().trim().ends_with(": 0") && !lib[i..].split(',').next().unwrap().trim().ends_with(":0"))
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
        std::fs::write(data.join("config.toml"), format!("first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n", roms.to_string_lossy())).unwrap();
    });
    let covers = r.data.join("covers");
    wait_until(120, "todas as capas de caixa chegarem", || {
        assert!(r.child.try_wait().unwrap().is_none(), "o Aurora fechou");
        let n = |ext: &str| std::fs::read_dir(&covers).map_or(0, |d| d.flatten().filter(|e| e.path().extension().map_or(false, |x| x == ext)).count());
        n("jpg") == games.len() && n("box") == games.len()
    });
}

// ---- Xbox 360: o jogo precisa abrir já ENTRANDO no perfil do jogador (nunca na tela "You are not signed in") ----

const XUID: &str = "E030000059B18391";

fn xenia_setup(data: &PathBuf, roms: &PathBuf, mapped: &str, profile_dirs: &[&str]) {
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

fn slot0(data: &PathBuf) -> String {
    let c = std::fs::read_to_string(data.join("emulators/xenia/xenia-canary.config.toml")).unwrap();
    c.lines().find(|l| l.starts_with("logged_profile_slot_0_xuid")).unwrap_or("").to_string()
}

#[test]
fn e2e_xbox360_game_opens_signed_in_as_the_aurora_user() {
    if skip() {
        return;
    }
    let mut r = start_with("xbox-login", "accept", |d, r| xenia_setup(d, r, XUID, &[XUID]));
    let log = wait_log(&mut r, "exited after", 40);
    assert!(log.contains("launch Dantes Inferno"), "{log}");
    assert!(slot0(&r.data).contains(&format!("\"{XUID}\"")), "o jogo abriu sem entrar no perfil: {}", slot0(&r.data));
}

#[test]
fn e2e_xbox360_never_opens_on_the_sign_in_screen_when_any_profile_exists() {
    if skip() {
        return;
    }
    // o Aurora lembra de um perfil que sumiu da pasta; há outro lá: entra com ele em vez de abrir sem login
    let mut r = start_with("xbox-login-stale", "accept", |d, r| xenia_setup(d, r, "E0300000DEADBEEF", &[XUID]));
    wait_log(&mut r, "exited after", 60);
    assert!(slot0(&r.data).contains(&format!("\"{XUID}\"")), "ficou sem login: {}", slot0(&r.data));
}

// ---- Configurações, pastas, jogos ocultos, conta, Loja, PCSX2 ----

fn cfg_of(r: &Run) -> String {
    std::fs::read_to_string(r.data.join("config.toml")).unwrap_or_default()
}

#[test]
fn e2e_graphics_settings_are_saved() {
    if skip() {
        return;
    }
    let (r, st) = run_script("gfx", "settings,to:resolução,right,right,to:renderizador,right,to:vsync,right,back");
    let c = cfg_of(&r);
    let g = c.split("[gfx_global]").nth(1).expect(&c);
    let v = |k: &str| g.lines().find(|l| l.trim_start().starts_with(k)).map(|l| l.split('=').nth(1).unwrap().trim().to_string()).unwrap_or_default();
    assert_ne!(v("res"), "0", "resolução mudou ao apertar → duas vezes\n{c}\n{st:#?}");
    assert_ne!(v("backend"), "0", "renderizador mudou\n{c}");
    assert_ne!(v("vsync"), "0", "vsync mudou\n{c}");
}

#[test]
fn e2e_the_window_fullscreen_toggle_is_saved() {
    if skip() {
        return;
    }
    let (r, _) = run_script("winfs", "settings,to:Aurora em tela cheia,accept,back");
    assert!(cfg_of(&r).contains("window_fullscreen = true"), "{}", cfg_of(&r));
}

#[test]
fn e2e_removing_a_games_folder_empties_the_library() {
    if skip() {
        return;
    }
    // (sem jogos o roteiro para de andar: por isso se espera o resultado, não o fim do roteiro)
    let r = start_with("rmfolder", "settings,to:Pasta:,accept", library_setup);
    wait_until(20, "a pasta sair da configuração", || cfg_of(&r).contains("rom_dirs = []"));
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
    let b = screens.iter().position(|x| *x == "browser").expect(&format!("{s:#?}"));
    assert_eq!(screens[b + 1], "settings", "B no seletor de pastas volta para Configurações");
    assert_eq!(*screens.last().unwrap(), "home");
}

#[test]
fn e2e_hiding_a_game_and_showing_it_again() {
    if skip() {
        return;
    }
    // X abre as opções, "Ocultar da biblioteca" tira o jogo; em Configurações "Mostrar jogos ocultos" traz de volta
    let (r, s) = run_script("hide", "menu,to:Ocultar,accept,settings,to:ocultos,accept,back");
    let hide = s.iter().find(|x| x.act == "Accept" && x.screen == "home").expect(&format!("{s:#?}"));
    assert_eq!(hide.n, 3, "um jogo a menos na lista: {s:#?}");
    let lib = std::fs::read_to_string(r.data.join("library.json")).unwrap();
    assert!(!lib.contains("\"hidden\": true") && !lib.contains("\"hidden\":true"), "voltou a aparecer: {lib}");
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
        let toml = format!("first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n\n[emu_manual]\npcsx2 = {:?}\n", roms.to_string_lossy(), emu.join("pcsx2-qt.exe").to_string_lossy());
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    wait_log(&mut r, "exited after", 40);
    let ini = std::fs::read_to_string(r.data.join("emulators/pcsx2/inis/PCSX2.ini")).unwrap();
    assert!(ini.contains("SetupWizardIncomplete = false"), "o assistente ia aparecer\n{ini}");
    assert!(ini.contains("BIOS = scph77001-us.bin") && ini.contains("PS2"), "sem BIOS: o PCSX2 mostraria o erro\n{ini}");
}

// ---- Cada emulador: o Aurora o abre com a linha de comando certa e deixa ele pronto (sem janelas) ----

struct Case {
    emu: &'static str,
    exe: &'static str,
    folder: &'static str,
    rom: &'static str,
}

/// Abre um jogo no emulador de mentira e devolve (execução, argumentos recebidos, pasta do emulador).
fn launch_case(name: &str, c: &'static Case, extra: impl FnOnce(&PathBuf, &PathBuf, &PathBuf) + 'static) -> (Run, Vec<String>, PathBuf) {
    // o Aurora fecha emuladores pelo nome do .exe: cada teste usa um nome só seu, para os testes paralelos não se atrapalharem
    let exe = format!("{}_{}", name.replace('-', "_"), c.exe);
    let mut r = start_with(name, "accept", move |data, roms| {
        let emu = data.join("emulators").join(c.emu);
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(&exe)).unwrap();
        std::fs::create_dir_all(roms.join(c.folder)).unwrap();
        if !c.rom.is_empty() {
            std::fs::write(roms.join(c.folder).join(c.rom), b"x").unwrap();
        }
        extra(data, roms, &emu);
        let toml = format!(
            "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n\n[emu_manual]\n{} = {:?}\n",
            roms.to_string_lossy(),
            c.emu,
            emu.join(&exe).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    });
    wait_log(&mut r, "exited after", 40);
    let emu = r.data.join("emulators").join(c.emu);
    // o arquivo pode demorar um instante para aparecer (antivírus examinando o exe de teste)
    let end = Instant::now() + Duration::from_secs(8);
    let mut text = String::new();
    while text.is_empty() && Instant::now() < end {
        text = std::fs::read_to_string(emu.join("args.txt")).unwrap_or_default();
        if text.is_empty() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let args = text.lines().map(str::to_string).collect();
    (r, args, emu)
}

fn has(args: &[String], want: &[&str]) {
    for w in want {
        assert!(args.iter().any(|a| a == w || a.ends_with(w)), "faltou {w:?} nos argumentos: {args:?}");
    }
}

macro_rules! plain_emu {
    ($fn:ident, $emu:expr, $exe:expr, $folder:expr, $rom:expr, $want:expr) => {
        #[test]
        fn $fn() {
            if skip() {
                return;
            }
            static C: Case = Case { emu: $emu, exe: $exe, folder: $folder, rom: $rom };
            let (_r, args, _) = launch_case(stringify!($fn), &C, |_, _, _| {});
            has(&args, &$want);
        }
    };
}

plain_emu!(e2e_emu_mgba_opens_the_game_fullscreen, "mgba", "mGBA.exe", "GBA", "Jogo.gba", ["-f", "Jogo.gba"]);
plain_emu!(e2e_emu_ppsspp_opens_the_game_fullscreen, "ppsspp", "PPSSPPWindows64.exe", "PSP", "Jogo.iso", ["--fullscreen", "Jogo.iso"]);
plain_emu!(e2e_emu_azahar_opens_the_game_fullscreen, "azahar", "azahar.exe", "3DS", "Jogo.3ds", ["-f", "Jogo.3ds"]);
plain_emu!(e2e_emu_melonds_opens_the_game_fullscreen, "melonds", "melonDS.exe", "NDS", "Jogo.nds", ["-f", "Jogo.nds"]);
plain_emu!(e2e_emu_flycast_opens_the_game, "flycast", "flycast.exe", "DREAMCAST", "Jogo.gdi", ["Jogo.gdi"]);
plain_emu!(e2e_emu_eden_opens_the_game_fullscreen, "eden", "eden.exe", "SWITCH", "Jogo.nsp", ["-g", "-f", "Jogo.nsp"]);
#[test]
fn e2e_emu_rpcs3_opens_without_its_own_window() {
    if skip() {
        return;
    }
    static C: Case = Case { emu: "rpcs3", exe: "rpcs3.exe", folder: "PS3", rom: "Jogo.iso" };
    let (_r, args, _) = launch_case("rpcs3-args", &C, rpcs3_with_firmware);
    has(&args, &["--no-gui", "Jogo.iso"]);
}

/// Console "já pronto": firmware instalado, para o teste não baixar 200 MB.
fn rpcs3_with_firmware(_: &PathBuf, _: &PathBuf, emu: &PathBuf) {
    std::fs::create_dir_all(emu.join("dev_flash/vsh/module")).unwrap();
    std::fs::write(emu.join("dev_flash/vsh/module/vsh.self"), b"x").unwrap();
}
plain_emu!(
    e2e_emu_dolphin_answers_its_questions_by_command_line,
    "dolphin", "Dolphin.exe", "GAMECUBE", "Jogo.iso",
    ["Dolphin.Analytics.PermissionAsked=True", "Dolphin.Analytics.Enabled=False", "Dolphin.Interface.ConfirmStop=False", "-b", "-e", "Jogo.iso", "Dolphin.Display.Fullscreen=True"]
);

#[test]
fn e2e_emu_rpcs3_never_shows_its_welcome_and_firmware_boxes() {
    if skip() {
        return;
    }
    static C: Case = Case { emu: "rpcs3", exe: "rpcs3.exe", folder: "PS3", rom: "Jogo.iso" };
    let (_r, _, emu) = launch_case("rpcs3-quiet", &C, rpcs3_with_firmware);
    let ini = std::fs::read_to_string(emu.join("GuiConfigs/CurrentSettings.ini")).unwrap();
    assert!(ini.contains("infoBoxEnabledWelcome=false") || ini.contains("infoBoxEnabledWelcome = false"), "{ini}");
    assert!(ini.contains("infoBoxEnabledInstallPUP=false") || ini.contains("infoBoxEnabledInstallPUP = false"), "{ini}");
}

#[test]
fn e2e_emu_duckstation_gets_the_ps1_bios_from_the_games_folder() {
    if skip() {
        return;
    }
    static C: Case = Case { emu: "duckstation", exe: "duckstation-qt-x64-ReleaseLTCG.exe", folder: "PS1", rom: "Jogo.chd" };
    let (_r, args, emu) = launch_case("duck", &C, |_, roms, emu| {
        std::fs::write(emu.join("portable.txt"), "").unwrap();
        std::fs::create_dir_all(roms.join("BIOS")).unwrap();
        std::fs::write(roms.join("BIOS/scph1001.bin"), vec![0u8; 512 * 1024]).unwrap();
    });
    has(&args, &["-batch", "-fullscreen", "--", "Jogo.chd"]);
    assert!(emu.join("bios/scph1001.bin").is_file(), "a BIOS não foi copiada: o DuckStation mostraria uma janela de erro");
    let ini = std::fs::read_to_string(emu.join("settings.ini")).unwrap();
    assert!(ini.contains("[Pad1]") && ini.contains("SDL-0/"), "controle não configurado\n{ini}");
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
    static C: Case = Case { emu: "vita3k", exe: "Vita3K.exe", folder: "PSVITA", rom: "" };
    let (_r, args, emu) = launch_case("vita", &C, |_, roms, emu| {
        let pref = emu.join("dados");
        std::fs::create_dir_all(pref.join("vs0/vsh")).unwrap(); // firmware já instalado
        std::fs::create_dir_all(pref.join("sa0/data")).unwrap();
        let g = roms.join("PSVITA/GRAVITY RUSH");
        std::fs::create_dir_all(g.join("sce_sys")).unwrap();
        std::fs::write(g.join("eboot.bin"), b"x").unwrap();
        std::fs::write(g.join("sce_sys/param.sfo"), sfo(&[("TITLE_ID", "PCSA00011"), ("TITLE", "GRAVITY RUSH")])).unwrap();
    });
    has(&args, &["--frontend", "sdl", "-F", "GRAVITY RUSH"]);
    let cfg = std::fs::read_to_string(emu.join("config.yml")).unwrap();
    assert!(cfg.contains("initial-setup: true") && cfg.contains("pref-path"), "o assistente do Vita3K ia aparecer\n{cfg}");
}

// ---- Menu em jogo (SELECT+START com o jogo aberto) ----

fn running_game_setup(tag: &'static str) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
    library_setup(data, roms);
    let emu = data.join("emulators").join("mgba");
    std::fs::create_dir_all(&emu).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(format!("{tag}_mGBA.exe"))).unwrap();
    std::fs::write(emu.join("sleep_ms.txt"), "60000").unwrap(); // o "jogo" fica aberto até o Aurora fechar
    let mut t = std::fs::read_to_string(data.join("config.toml")).unwrap();
    t += &format!("[emu_manual]\nmgba = {:?}\n", emu.join(format!("{tag}_mGBA.exe")).to_string_lossy());
    std::fs::write(data.join("config.toml"), t).unwrap();
    }
}

#[test]
fn e2e_in_game_menu_opens_and_closes_the_game() {
    if skip() {
        return;
    }
    // abre o jogo, aperta SELECT+START, escolhe "Fechar o jogo e voltar ao Aurora"
    let mut r = start_with("pause-kill", "accept,hotkey,wait,wait,wait,down,accept", running_game_setup("pk"));
    let log = wait_log(&mut r, "exited after", 40);
    assert!(log.contains("screen pause"), "o menu em jogo não abriu\n{log}");
}

#[test]
fn e2e_in_game_menu_back_returns_to_the_game_without_closing_it() {
    if skip() {
        return;
    }
    let mut r = start_with("pause-back", "accept,hotkey,wait,wait,wait,back", running_game_setup("pb"));
    let log = wait_log(&mut r, "script done", 30);
    assert!(log.contains("screen pause"), "{log}");
    assert!(log.contains("act Back -> home"), "B no menu em jogo deveria voltar ao jogo\n{log}");
    std::thread::sleep(Duration::from_millis(1500));
    let log = std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default();
    assert!(!log.contains("exited after"), "B só volta ao jogo, não fecha: {log}");
}

// ---- Nuvem pelos botões manuais, e "Atualizar biblioteca" ----

fn cloud_setup(auto: bool) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        let cloud = data.parent().unwrap().join("OneDrive");
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::create_dir_all(roms.join("GBA")).unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).gba"), b"rom").unwrap();
        std::fs::write(roms.join("GBA").join("Jogo (USA).sav"), b"LOCAL").unwrap();
        let fake = data.join("fakeemu.exe");
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), &fake).unwrap();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\ncloud_auto = {auto}\ncloud_dir = {:?}\nrom_dirs = [{:?}]\n[emu_manual]\nmgba = {:?}\n",
            cloud.to_string_lossy(), roms.to_string_lossy(), fake.to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
    }
}

#[test]
fn e2e_cloud_buttons_send_and_get_the_saves_by_hand() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-manual", "settings,to:Enviar saves,accept,wait,wait,wait,wait", cloud_setup(false));
    let cloud = r.data.parent().unwrap().join("OneDrive");
    let sav = r.data.parent().unwrap().join("roms/GBA/Jogo (USA).sav");
    wait_until(20, "o save subir pelo botão 'Enviar saves'", || walkdir_find(&cloud, "Jogo (USA).sav").is_some());
    // some o save local; o outro botão traz de volta
    let _ = r.child.kill();
    let _ = r.child.wait();
    std::fs::remove_file(&sav).unwrap();
    r.child = spawn(&r.data, "settings,to:Baixar da nuvem,accept,wait,wait,wait,wait");
    wait_until(20, "o save voltar pelo botão 'Baixar da nuvem'", || std::fs::read(&sav).map_or(false, |b| b == b"LOCAL"));
}

#[test]
fn e2e_automatic_cloud_off_keeps_saves_local() {
    if skip() {
        return;
    }
    let mut r = start_with("cloud-off", "accept", cloud_setup(false));
    wait_log(&mut r, "exited after", 30);
    std::thread::sleep(Duration::from_millis(1500));
    let cloud = r.data.parent().unwrap().join("OneDrive");
    assert!(walkdir_find(&cloud, "Jogo (USA).sav").is_none(), "com a sincronização desligada nada deveria subir sozinho");
}

#[test]
fn e2e_update_library_finds_games_added_while_open() {
    if skip() {
        return;
    }
    let mut r = start_with("rescan", "settings,to:Atualizar biblioteca,wait,wait,wait,wait,accept,wait,wait,wait,wait,wait,wait,back", library_setup);
    let roms = r.data.parent().unwrap().join("roms");
    wait_log(&mut r, "screen settings", 20);
    std::fs::write(roms.join("GBA/Delta (USA).gba"), b"rom").unwrap(); // chegou um jogo novo enquanto o Aurora está aberto
    wait_log(&mut r, "script done", 30);
    wait_until(10, "o jogo novo entrar na biblioteca", || std::fs::read_to_string(r.data.join("library.json")).map_or(false, |l| l.contains("Delta")));
}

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
    static C: Case = Case { emu: "mgba", exe: "mGBA.exe", folder: "GBA", rom: "Jogo.gba" };
    let (_r, _, emu) = launch_case("pad-mgba", &C, |_, _, emu| std::fs::write(emu.join("portable.ini"), "").unwrap());
    let ini = std::fs::read_to_string(emu.join("config.ini")).unwrap();
    assert!(ini.contains("[gba.input.SDLB]") && ini.contains("keyA=0") && ini.contains("keyStart=7"), "botões sem função no mGBA\n{ini}");
    assert!(ini.contains("hat0Up=6") && ini.contains("hat0Left=5"), "o direcional ficaria sem função\n{ini}");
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
    static C: Case = Case { emu: "dolphin", exe: "Dolphin.exe", folder: "GAMECUBE", rom: "Jogo.iso" };
    let (_r, _, emu) = launch_case("pad-dolphin", &C, |_, _, emu| {
        std::fs::write(emu.join("portable.txt"), "").unwrap();
        std::fs::create_dir_all(emu.join("User/Config")).unwrap();
        std::fs::write(emu.join("User/Config/GCPadNew.ini"), "[GCPad1]\nDevice = DInput/0/Keyboard Mouse\nButtons/A = `X`\n").unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("User/Config/GCPadNew.ini")).unwrap();
    assert!(ini.contains("Device = XInput/0/Gamepad") && ini.contains("Buttons/A = `Button A`"), "o Dolphin ficaria no teclado\n{ini}");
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
    static C: Case = Case { emu: "rpcs3", exe: "rpcs3.exe", folder: "PS3", rom: "Jogo.iso" };
    let (_r, _, emu) = launch_case("pad-rpcs3", &C, |d, r, emu| {
        rpcs3_with_firmware(d, r, emu);
        let g = emu.join("config/input_configs/global");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("Default.yml"), "Player 1 Input:\n  Handler: SDL\n  Device: 'PS4 Controller'\n  Config:\n    Left Stick Left: LS X-\n  Buddy Device: \"\"\n").unwrap();
    });
    let y = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml")).unwrap();
    assert!(y.contains("Handler: XInput") && y.contains("Device: 'XInput Pad #1'"), "o controle do PS3 ficaria sem resposta\n{y}");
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
    static C: Case = Case { emu: "rpcs3", exe: "rpcs3.exe", folder: "PS3", rom: "Jogo.iso" };
    // RPCS3 recém-instalado: só existe o gamecontrollerdb.txt, nenhum Default.yml (foi o que deixou o PS3 sem controle)
    let (_r, _, emu) = launch_case("pad-rpcs3-new", &C, |d, r, emu| {
        rpcs3_with_firmware(d, r, emu);
        std::fs::create_dir_all(emu.join("config/input_configs")).unwrap();
        std::fs::write(emu.join("config/input_configs/gamecontrollerdb.txt"), "x").unwrap();
    });
    let y = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml")).expect("o Aurora não criou a configuração do controle");
    assert!(y.contains("Handler: XInput") && y.contains("Cross: A"), "{y}");
}

#[test]
fn e2e_pad_pcsx2_player_one_leaves_the_keyboard_for_the_xbox_controller() {
    if skip() {
        return;
    }
    if !xbox_pad_connected() {
        eprintln!("PULADO: ligue um controle Xbox para este teste");
        return;
    }
    static C: Case = Case { emu: "pcsx2", exe: "pcsx2-qt.exe", folder: "PS2", rom: "Jogo.iso" };
    let (_r, _, emu) = launch_case("pad-pcsx2", &C, |_, _, emu| {
        std::fs::create_dir_all(emu.join("inis")).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("inis/PCSX2.ini"), "[Pad1]\nType = DualShock2\nUp = Keyboard/Up\nCross = Keyboard/K\n").unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("inis/PCSX2.ini")).unwrap();
    assert!(ini.contains("Cross = SDL-0/A") && ini.contains("Up = SDL-0/DPadUp") && !ini.contains("Keyboard/"), "o controle do PS2 ficaria sem resposta\n{ini}");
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
    static C: Case = Case { emu: "mgba", exe: "mGBA.exe", folder: "GBA", rom: "Jogo.gba" };
    let (_r, _, emu) = launch_case("pad-mgba-old", &C, |_, _, emu| {
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("config.ini"), "[gba.input.SDLB]\nkeyL=4\nkeyR=5\nkeyB=1\nkeySelect=6\nkeyA=0\nkeyStart=7\n\n[ports.qt]\nfullscreen=1\n").unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("config.ini")).unwrap();
    for k in ["hat0Up=6", "hat0Right=4", "hat0Down=7", "hat0Left=5", "keyA=0", "keyStart=7", "fullscreen=1"] {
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
    static C: Case = Case { emu: "mgba", exe: "mGBA.exe", folder: "GBA", rom: "Jogo.gba" };
    let mine = "[gba.input.SDLB]\nkeyA=3\nhat0Up=7\n";
    let (_r, _, emu) = launch_case("pad-mgba-mine", &C, move |_, _, emu| {
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("config.ini"), mine).unwrap();
    });
    assert_eq!(std::fs::read_to_string(emu.join("config.ini")).unwrap().trim(), mine.trim(), "o mapeamento do usuário foi alterado");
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
    static C: Case = Case { emu: "pcsx2", exe: "pcsx2-qt.exe", folder: "PS2", rom: "Jogo.iso" };
    let (_r, _, emu) = launch_case("pad-pcsx2-mine", &C, |_, _, emu| {
        std::fs::create_dir_all(emu.join("inis")).unwrap();
        std::fs::write(emu.join("portable.ini"), "").unwrap();
        std::fs::write(emu.join("inis/PCSX2.ini"), "[Pad1]\nType = DualShock2\nUp = SDL-1/DPadUp\nCross = SDL-1/B\n").unwrap();
    });
    let ini = std::fs::read_to_string(emu.join("inis/PCSX2.ini")).unwrap();
    assert!(ini.contains("Cross = SDL-1/B") && ini.contains("Up = SDL-1/DPadUp") && !ini.contains("SDL-0/A"), "o mapeamento do usuário foi alterado\n{ini}");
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
    static C: Case = Case { emu: "rpcs3", exe: "rpcs3.exe", folder: "PS3", rom: "Jogo.iso" };
    let mine = "Player 1 Input:\n  Handler: XInput\n  Device: 'XInput Pad #1'\n  Config:\n    Cross: X\n    Circle: B\n";
    let (_r, _, emu) = launch_case("pad-rpcs3-mine", &C, move |d, r, emu| {
        rpcs3_with_firmware(d, r, emu);
        let g = emu.join("config/input_configs/global");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("Default.yml"), mine).unwrap();
    });
    let y = std::fs::read_to_string(emu.join("config/input_configs/global/Default.yml")).unwrap();
    assert_eq!(y.trim(), mine.trim(), "o mapeamento do usuário foi alterado");
}
