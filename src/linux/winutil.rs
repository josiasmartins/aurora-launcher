//! Versão Linux do `winutil`: processos pelo /proc e controle pelo gilrs (evdev), que lê o controle mesmo com
//! o emulador em primeiro plano. Janelas e teclado pelo X11 (`x11.rs`).
use crate::x11::{x, ADD, REMOVE, X};
use gilrs::{Axis, Button, Gilrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use x11rb::protocol::xproto::Window;

/// Estado de um controle, nos mesmos bits do XInput usados pelo resto do programa.
#[derive(Clone, Copy, Default)]
struct Pad {
    connected: bool,
    buttons: u16,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
    lt: bool,
    rt: bool,
}

const BITS: [(Button, u16); 15] = [
    (Button::DPadUp, 0x0001),
    (Button::DPadDown, 0x0002),
    (Button::DPadLeft, 0x0004),
    (Button::DPadRight, 0x0008),
    (Button::Start, 0x0010),
    (Button::Select, 0x0020),
    (Button::LeftThumb, 0x0040),
    (Button::RightThumb, 0x0080),
    (Button::LeftTrigger, 0x0100),
    (Button::RightTrigger, 0x0200),
    (Button::Mode, 0x0400),
    (Button::South, 0x1000),
    (Button::East, 0x2000),
    (Button::West, 0x4000),
    (Button::North, 0x8000),
];

fn pads() -> [Pad; 4] {
    static STATE: OnceLock<Arc<Mutex<[Pad; 4]>>> = OnceLock::new();
    let state = STATE.get_or_init(|| {
        let shared = Arc::new(Mutex::new([Pad::default(); 4]));
        let out = shared.clone();
        std::thread::spawn(move || {
            let Ok(mut g) = Gilrs::new() else { return };
            loop {
                while g.next_event().is_some() {}
                let mut now = [Pad::default(); 4];
                for (slot, (_, p)) in now.iter_mut().zip(g.gamepads()) {
                    let axis = |a| (p.value(a) * 32767.0) as i16;
                    *slot = Pad {
                        connected: true,
                        buttons: BITS.iter().filter(|(b, _)| p.is_pressed(*b)).fold(0, |m, (_, v)| m | v),
                        lx: axis(Axis::LeftStickX),
                        ly: axis(Axis::LeftStickY),
                        rx: axis(Axis::RightStickX),
                        ry: axis(Axis::RightStickY),
                        lt: p.is_pressed(Button::LeftTrigger2),
                        rt: p.is_pressed(Button::RightTrigger2),
                    };
                }
                *out.lock().unwrap_or_else(|e| e.into_inner()) = now;
                std::thread::sleep(Duration::from_millis(8));
            }
        });
        shared
    });
    *state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Qual controle (0 a 3) está ligado.
pub fn first_pad() -> Option<u32> {
    pads().iter().position(|p| p.connected).map(|i| i as u32)
}

pub fn xinput_buttons() -> u16 {
    pads().iter().fold(0, |m, p| m | p.buttons)
}

pub fn xinput_state() -> (u16, i16, i16) {
    let all = pads();
    let first = all.iter().find(|p| p.connected).copied().unwrap_or_default();
    (all.iter().fold(0, |m, p| m | p.buttons), first.lx, first.ly)
}

pub fn xinput_poll(conn: &mut [bool; 4], _rescan: bool) -> u32 {
    let mut m = 0u32;
    for (c, p) in conn.iter_mut().zip(pads()) {
        *c = p.connected;
        m |= p.buttons as u32;
        let dirs = [p.ly > 18000, p.ly < -18000, p.lx < -18000, p.lx > 18000, p.lt, p.rt];
        for (i, on) in dirs.iter().enumerate() {
            if *on {
                m |= 0x10000 << i;
            }
        }
    }
    m
}

pub fn xinput_active(conn: &[bool; 4]) -> bool {
    let out = |v: i16| v.unsigned_abs() > 9000;
    conn.iter()
        .zip(pads())
        .any(|(c, p)| *c && (p.buttons != 0 || p.lt || p.rt || out(p.lx) || out(p.ly) || out(p.rx) || out(p.ry)))
}

/// (pid, pid do pai, nome do executável) de cada processo.
fn processes() -> Vec<(u32, u32, String)> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return vec![];
    };
    dir.flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
            // "pid (nome) estado pai ..."; Z = já terminou, só falta o pai recolher
            let mut rest = stat.get(stat.rfind(')')? + 2..)?.split(' ');
            if rest.next()? == "Z" {
                return None;
            }
            let parent = rest.next()?.parse().ok()?;
            let cmd = std::fs::read(e.path().join("cmdline")).ok()?;
            let exe = String::from_utf8_lossy(cmd.split(|&b| b == 0).next()?).into_owned();
            let name = exe.rsplit('/').next()?.to_string();
            Some((pid, parent, name))
        })
        .collect()
}

fn kill(pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    let _ = std::process::Command::new("kill")
        .arg("-KILL")
        .args(pids.iter().map(u32::to_string))
        .output();
}

/// O processo e todos os descendentes dele.
fn tree(root: u32) -> Vec<u32> {
    let all = processes();
    let mut found = vec![root];
    let mut i = 0;
    while i < found.len() {
        let parent = found[i];
        found.extend(all.iter().filter(|p| p.1 == parent).map(|p| p.0));
        i += 1;
    }
    found
}

pub fn kill_tree(pid: u32) {
    std::thread::spawn(move || kill(&tree(pid)));
}

pub fn process_running(exe_name: &str) -> bool {
    processes().iter().any(|p| p.2.eq_ignore_ascii_case(exe_name))
}

pub fn close_by_name(name: &str) {
    let pids: Vec<u32> = processes()
        .iter()
        .filter(|p| p.2.eq_ignore_ascii_case(name))
        .map(|p| p.0)
        .collect();
    kill(&pids);
}

/// A janela do Aurora (a deste processo).
fn own() -> Option<(&'static X, Window)> {
    let x = x()?;
    let me = std::process::id();
    let w = x.stacking().into_iter().rev().find(|&w| x.pid_of(w) == me)?;
    Some((x, w))
}

/// Janelas visíveis do processo e dos filhos dele (um AppImage ou o Wine abrem o jogo num filho).
fn game_windows(x: &X, pid: u32) -> Vec<Window> {
    let family = tree(pid);
    x.stacking()
        .into_iter()
        .filter(|&w| family.contains(&x.pid_of(w)) && x.visible(w))
        .collect()
}

const FULLSCREEN: &str = "_NET_WM_STATE_FULLSCREEN";
const ABOVE: &str = "_NET_WM_STATE_ABOVE";
const BELOW: &str = "_NET_WM_STATE_BELOW";

/// Nenhum programa de emulador aparece: com a janela do jogo cobrindo a tela, as outras do mesmo programa vão para
/// trás de tudo. Só muda a ordem: nada é fechado.
pub fn watch_game_windows(pid: u32, alive: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while alive.load(Ordering::SeqCst) {
            if let Some(x) = x() {
                let all = game_windows(x, pid);
                if let Some(&game) = all.iter().rev().find(|&&w| x.covers_screen(w)) {
                    for &w in all.iter().filter(|&&w| w != game && !x.has_state(w, BELOW)) {
                        x.set_state(w, ADD, BELOW);
                        x.activate(game);
                        crate::paths::dbg("emulator window moved behind the game");
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Alguns emuladores abrem em janela mesmo pedindo tela cheia: espera a janela e pede a tela cheia.
pub fn ensure_fullscreen(pid: u32) {
    std::thread::spawn(move || {
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(500));
            let Some(x) = x() else { return };
            if let Some(&w) = game_windows(x, pid).last() {
                std::thread::sleep(Duration::from_secs(3));
                if !x.covers_screen(w) {
                    x.set_state(w, ADD, FULLSCREEN);
                }
                return;
            }
        }
    });
}

pub fn keep_fullscreen_composed(_fullscreen: bool) -> bool {
    false // o problema da tela piscando é do driver do Windows
}

pub fn bring_to_front() {
    if let Some((x, w)) = own() {
        x.activate(w);
    }
}

pub fn show_over_everything() {
    if let Some((x, w)) = own() {
        x.set_state(w, ADD, ABOVE);
        x.activate(w);
        std::thread::sleep(Duration::from_millis(80));
    }
    crate::paths::dbg(&format!("menu em jogo: janela por cima de tudo = {}", is_topmost()));
}

pub fn keep_on_top() {
    if let Some((x, w)) = own() {
        if x.active() != Some(w) || !menu_visible() {
            x.set_state(w, ADD, ABOVE);
            x.activate(w);
        }
    }
}

pub fn menu_visible() -> bool {
    let Some((x, me)) = own() else { return false };
    let (cx, cy) = (x.width / 2, x.height / 2);
    let top = x.stacking().into_iter().rev().find(|&w| {
        x.visible(w)
            && x.rect(w)
                .is_some_and(|(l, t, wd, h)| l <= cx && cx < l + wd && t <= cy && cy < t + h)
    });
    top == Some(me)
}

pub fn release_topmost() {
    if let Some((x, w)) = own() {
        x.set_state(w, REMOVE, ABOVE);
        std::thread::sleep(Duration::from_millis(80));
    }
    crate::paths::dbg(&format!("janela do Aurora por cima de tudo = {}", is_topmost()));
}

pub fn is_topmost() -> bool {
    own().is_some_and(|(x, w)| x.has_state(w, ABOVE))
}

pub fn minimize() {
    if let Some((x, w)) = own() {
        x.iconify(w);
    }
}

/// Backspace + Enter (como Select + Start) ou Ctrl+Alt+Q.
pub fn menu_hotkey_down() -> bool {
    let Some(x) = x() else { return false };
    let k = x.keys_down(&[0xff08, 0xff0d, 0xffe3, 0xffe9, 0x71]);
    (k[0] && k[1]) || (k[2] && k[3] && k[4])
}

/// Com controle não há ponteiro, como num console.
pub fn park_pointer() {
    let Some(x) = x() else { return };
    if x.active().is_some_and(|w| x.covers_screen(w)) {
        x.warp_to_corner();
    }
}

pub fn foreground_pid() -> u32 {
    x().and_then(|x| Some(x.pid_of(x.active()?))).unwrap_or(0)
}

/// Código de tecla do Windows (o que o resto do programa usa) para o nome da tecla no X11.
fn keysym(vk: u16) -> u32 {
    match vk {
        0x08 => 0xff08,
        0x0d => 0xff0d,
        0x1b => 0xff1b,
        0x20 => 0x20,
        0x25 => 0xff51,
        0x26 => 0xff52,
        0x27 => 0xff53,
        0x28 => 0xff54,
        0x41..=0x5a => vk as u32 + 0x20, // letras minúsculas
        _ => vk as u32,
    }
}

pub fn send_key(vk: u16, down: bool) {
    if let Some(x) = x() {
        x.fake_key(keysym(vk), down);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_program_is_found_and_closed_with_its_children() {
        let mut c = std::process::Command::new("sh")
            .args(["-c", "sleep 30; true"])
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(process_running("sh"));
        let family = tree(c.id());
        assert!(family.len() >= 2, "{family:?}");
        kill_tree(c.id());
        assert!(!c.wait().unwrap().success());
    }
}
