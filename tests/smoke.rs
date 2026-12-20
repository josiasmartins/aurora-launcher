//! Teste de fumaça: abre o Aurora.exe de verdade (dados isolados, sem som) e confere que ele
//! sobe, não cai e monta a biblioteca. Abre uma janela por alguns segundos.
//! Pule com AURORA_SKIP_GUI_TESTS=1 (a CI do GitHub não tem placa de vídeo).
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Run {
    child: Child,
    data: PathBuf,
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(self.data.parent().unwrap());
    }
}

fn skip() -> bool {
    std::env::var_os("AURORA_SKIP_GUI_TESTS").is_some()
}

fn start(name: &str, setup: impl FnOnce(&PathBuf, &PathBuf)) -> Run {
    let root = std::env::temp_dir().join(format!("aurora-smoke-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (data, roms) = (root.join("data"), root.join("roms"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&roms).unwrap();
    setup(&data, &roms);
    let child = Command::new(env!("CARGO_BIN_EXE_aurora"))
        .env("AURORA_DATA", &data)
        .env("AURORA_MUTE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("não abriu o Aurora.exe");
    Run { child, data }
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
