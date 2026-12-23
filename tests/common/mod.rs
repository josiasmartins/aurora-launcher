//! Código de apoio dos testes de ponta a ponta: abre o Aurora.exe de verdade com dados isolados.
#![allow(dead_code)]
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use std::path::PathBuf;

/// No máximo 8 Auroras abertos ao mesmo tempo: com dezenas de janelas juntas o computador engasga e os testes dão falso alarme.
pub static SLOTS: (std::sync::Mutex<usize>, std::sync::Condvar) = (std::sync::Mutex::new(0), std::sync::Condvar::new());

pub struct Slot;

impl Slot {
    pub fn take() -> Slot {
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

pub struct Run {
    pub child: Child,
    pub data: PathBuf,
    pub _slot: Slot,
}

impl Drop for Run {
    fn drop(&mut self) {
        // fecha o Aurora e o "jogo" que ele abriu
        let _ = Command::new("taskkill")
            .args(["/PID", &self.child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(self.data.parent().unwrap());
    }
}

pub fn skip() -> bool {
    std::env::var_os("AURORA_SKIP_GUI_TESTS").is_some()
}

pub fn start(name: &str, setup: impl FnOnce(&PathBuf, &PathBuf)) -> Run {
    start_with(name, "", setup)
}

pub fn start_with(name: &str, script: &str, setup: impl FnOnce(&PathBuf, &PathBuf)) -> Run {
    let root = std::env::temp_dir().join(format!("aurora-smoke-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let slot = Slot::take();
    let (data, roms) = (root.join("data"), root.join("roms"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&roms).unwrap();
    setup(&data, &roms);
    let child = spawn(&data, script);
    Run {
        child,
        data,
        _slot: slot,
    }
}

/// Como `start_with`, mas o `setup` devolve variáveis de ambiente para o Aurora (pastas e servidores de mentira).
pub fn start_env(name: &str, script: &str, setup: impl FnOnce(&PathBuf, &PathBuf) -> Vec<(String, String)>) -> Run {
    let root = std::env::temp_dir().join(format!("aurora-smoke-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let slot = Slot::take();
    let (data, roms) = (root.join("data"), root.join("roms"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&roms).unwrap();
    let env = setup(&data, &roms);
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let child = spawn_env(&data, script, &env);
    Run {
        child,
        data,
        _slot: slot,
    }
}

pub fn spawn(data: &PathBuf, script: &str) -> Child {
    spawn_env(data, script, &[])
}

/// Como `spawn`, com variáveis de ambiente a mais (ex.: `AURORA_PADS`, que finge controles ligados).
pub fn spawn_env(data: &PathBuf, script: &str, extra: &[(&str, &str)]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_aurora"))
        .envs(extra.iter().copied())
        .env("AURORA_DATA", data)
        .env("AURORA_MUTE", "1")
        .envs(if script.is_empty() {
            vec![]
        } else {
            vec![("AURORA_SCRIPT", script), ("AURORA_NOSPLASH", "1"), ("AURORA_LOG", "1")]
        })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("não abriu o Aurora.exe")
}

pub fn alive_for(r: &mut Run, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if r.child.try_wait().unwrap().is_some() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

pub fn wait_log(r: &mut Run, needle: &str, secs: u64) -> String {
    let log = r.data.join("debug.log");
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let t = std::fs::read_to_string(&log).unwrap_or_default();
        if t.contains(needle) {
            return t;
        }
        assert!(
            r.child.try_wait().unwrap().is_none(),
            "o Aurora fechou antes de '{needle}':\n{t}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!(
        "'{needle}' não apareceu em {secs} s:\n{}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
}

pub fn wait_until(secs: u64, what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    panic!("{what}: não aconteceu em {secs} s");
}

pub fn walkdir_find(root: &PathBuf, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = walkdir_find(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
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
pub struct Step {
    pub act: String,
    pub screen: String,
    pub tab: String,
    pub sel: String,
    pub n: usize,
    pub item: String,
}

pub fn steps(log: &str) -> Vec<Step> {
    log.lines()
        .filter_map(|l| {
            let l = l.strip_prefix("act ")?;
            let (act, rest) = l.split_once(" -> ")?;
            let mut f = rest.split(" | ");
            let screen = f.next()?.to_string();
            let mut s = Step {
                act: act.into(),
                screen,
                ..Default::default()
            };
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

/// Passada como `setup` do `start`, que entrega `&PathBuf`.
#[allow(clippy::ptr_arg)]
pub fn library_setup(data: &PathBuf, roms: &PathBuf) {
    for (dir, name) in [
        ("GBA", "Alpha (USA).gba"),
        ("GBA", "Beta (USA).gba"),
        ("GBA", "Gamma (USA).gba"),
        ("PS2", "Zeta.iso"),
    ] {
        std::fs::create_dir_all(roms.join(dir)).unwrap();
        std::fs::write(roms.join(dir).join(name), b"rom").unwrap();
    }
    let toml = format!(
        "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n",
        roms.to_string_lossy()
    );
    std::fs::write(data.join("config.toml"), toml).unwrap();
}

/// `run_script` com controles de mentira ligados (`AURORA_PADS`, ex.: "xbox,sdl:DualSense").
pub fn run_script_pads(name: &str, script: &str, pads: &str) -> (Run, Vec<Step>) {
    let root = std::env::temp_dir().join(format!("aurora-smoke-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let slot = Slot::take();
    let (data, roms) = (root.join("data"), root.join("roms"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&roms).unwrap();
    library_setup(&data, &roms);
    let child = spawn_env(&data, script, &[("AURORA_PADS", pads)]);
    let mut r = Run {
        child,
        data,
        _slot: slot,
    };
    let log = wait_log(&mut r, "script done", 30);
    (r, steps(&log))
}

/// Abre com a biblioteca de teste, roda o roteiro até o fim e devolve (execução, passos registrados).
pub fn run_script(name: &str, script: &str) -> (Run, Vec<Step>) {
    let mut r = start_with(name, script, library_setup);
    let log = wait_log(&mut r, "script done", 30);
    (r, steps(&log))
}

// ---- Cada emulador: o Aurora o abre com a linha de comando certa e deixa ele pronto (sem janelas) ----

pub struct Case {
    pub emu: &'static str,
    pub exe: &'static str,
    pub folder: &'static str,
    pub rom: &'static str,
}

/// Abre um jogo no emulador de mentira e devolve (execução, argumentos recebidos, pasta do emulador).
pub fn launch_case(
    name: &str,
    c: &'static Case,
    extra: impl FnOnce(&PathBuf, &PathBuf, &PathBuf) + 'static,
) -> (Run, Vec<String>, PathBuf) {
    launch_case_env(name, c, &[], extra)
}

/// Como `launch_case`, com variáveis de ambiente para o Aurora (e o emulador que ele abrir).
#[allow(dead_code)]
pub fn launch_case_env(
    name: &str,
    c: &'static Case,
    env: &[(&str, &str)],
    extra: impl FnOnce(&PathBuf, &PathBuf, &PathBuf) + 'static,
) -> (Run, Vec<String>, PathBuf) {
    // o Aurora fecha emuladores pelo nome do .exe: cada teste usa um nome só seu, para os testes paralelos não se atrapalharem
    let exe = format!("{}_{}", name.replace('-', "_"), c.exe);
    let env: Vec<(String, String)> = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let mut r = start_env(name, "accept", move |data, roms| {
        let emu = data.join("emulators").join(c.emu);
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(&exe)).unwrap();
        std::fs::create_dir_all(roms.join(c.folder)).unwrap();
        if !c.rom.is_empty() {
            std::fs::write(roms.join(c.folder).join(c.rom), b"x").unwrap();
        }
        extra(data, roms, &emu);
        // opções a mais que o teste queira na configuração (antes da seção [emu_manual])
        let more = std::fs::read_to_string(data.join("extra.toml")).unwrap_or_default();
        let toml = format!(
            "first_run_done = true\naccount_asked = true\nrom_dirs = [{:?}]\n{more}\n[emu_manual]\n{} = {:?}\n",
            roms.to_string_lossy(),
            c.emu,
            emu.join(&exe).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), toml).unwrap();
        env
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

/// Console "já pronto": firmware instalado, para o teste não baixar 200 MB.
#[allow(clippy::ptr_arg)]
pub fn rpcs3_with_firmware(_: &PathBuf, _: &PathBuf, emu: &PathBuf) {
    std::fs::create_dir_all(emu.join("dev_flash/vsh/module")).unwrap();
    std::fs::write(emu.join("dev_flash/vsh/module/vsh.self"), b"x").unwrap();
}
