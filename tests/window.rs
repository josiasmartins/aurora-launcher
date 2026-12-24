#![cfg(windows)]
//! A janela em tela cheia passa 2 pontos da tela (e o excesso é recortado): do tamanho exato ela pode virar "tela cheia
//! exclusiva" na placa de vídeo, e em alguns notebooks a tela pisca.
mod common;
use common::*;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, GetWindowRgnBox, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---- a janela do JOGO ----

/// Estes abrem janelas em tela cheia: um de cada vez.
static ONE_GAME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Abre um "jogo" com a janela `mode` e devolve (Aurora, janela do jogo). `tag` é único por teste.
fn game(tag: &str, mode: &'static str, extra_config: &'static str) -> (Run, HWND) {
    unsafe { SetProcessDPIAware() };
    let exe = format!("{tag}_mGBA");
    let file = format!("{exe}.exe");
    let mut r = start_with(tag, "accept", move |data, roms| {
        library_setup(data, roms);
        let emu = data.join("emulators").join("mgba");
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_fakeemu"), emu.join(&file)).unwrap();
        std::fs::write(emu.join("window.txt"), mode).unwrap();
        std::fs::write(emu.join("sleep_ms.txt"), "60000").unwrap();
        let mut t = std::fs::read_to_string(data.join("config.toml")).unwrap();
        t = format!(
            "{extra_config}{t}[emu_manual]\nmgba = {:?}\n",
            emu.join(&file).to_string_lossy()
        );
        std::fs::write(data.join("config.toml"), t).unwrap();
    });
    wait_log(&mut r, "launch ", 30);
    let class: Vec<u16> = exe.encode_utf16().chain(Some(0)).collect();
    let mut h: HWND = std::ptr::null_mut();
    wait_until(20, "a janela do jogo", || {
        h = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        !h.is_null()
    });
    (r, h)
}

fn adjusted(r: &Run) -> usize {
    log_of(r).matches("game window kept composed").count()
}

#[test]
fn e2e_game_window_in_fullscreen_gets_the_same_fix() {
    if skip() {
        return;
    }
    let _one = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, h) = game("game-full", "full", "");
    wait_until(20, "a janela do jogo 2 pontos além da tela", || shape(h) == COMPOSED);
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(adjusted(&r), 1, "ajusta uma vez só\n{}", log_of(&r));
}

#[test]
fn e2e_game_window_that_is_not_fullscreen_is_left_alone() {
    if skip() {
        return;
    }
    let _one = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, h) = game("game-small", "small", "");
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(untouched(&shape(h)), "{:?}", shape(h));
    assert_eq!(adjusted(&r), 0, "{}", log_of(&r));
}

#[test]
fn e2e_game_window_that_insists_on_its_size_is_given_up_on() {
    if skip() {
        return;
    }
    let _one = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, _) = game("game-stubborn", "stubborn", "");
    wait_until(20, "as três tentativas", || adjusted(&r) >= 3);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(adjusted(&r), 3, "não fica brigando com o emulador\n{}", log_of(&r));
}

#[test]
fn e2e_game_emulator_main_window_never_stays_over_the_game() {
    if skip() {
        return;
    }
    let _one = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let (r, game_window) = game("game-withmain", "withmain", "");
    let class: Vec<u16> = "game-withmain_mGBA-main".encode_utf16().chain(Some(0)).collect();
    let mut main: HWND = std::ptr::null_mut();
    wait_until(20, "a janela principal do emulador de mentira", || {
        main = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        !main.is_null()
    });
    let below = || {
        let mut w = game_window;
        loop {
            w = unsafe { GetWindow(w, GW_HWNDNEXT) };
            if w.is_null() || w == main {
                return w == main;
            }
        }
    };
    wait_until(20, "a janela do emulador atrás do jogo", below);
    assert!(
        log_of(&r).contains("emulator window moved behind the game"),
        "{}",
        log_of(&r)
    );
}

/// A janela principal ("Aurora") do processo `pid`.
fn window_of(pid: u32) -> Option<HWND> {
    struct Find(u32, HWND);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
        let f = &mut *(l as *mut Find);
        let (mut pid, mut title) = (0u32, [0u16; 16]);
        GetWindowThreadProcessId(h, &mut pid);
        let n = GetWindowTextW(h, title.as_mut_ptr(), 16) as usize;
        if pid == f.0 && IsWindowVisible(h) != 0 && String::from_utf16_lossy(&title[..n]) == "Aurora" {
            f.1 = h;
            return 0;
        }
        1
    }
    let mut f = Find(pid, std::ptr::null_mut());
    unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
    (!f.1.is_null()).then_some(f.1)
}

#[derive(Debug, PartialEq)]
struct Shape {
    /// (largura, altura) da janela menos as do monitor
    past: (i32, i32),
    at_monitor_origin: bool,
    /// recorte da janela, em relação ao monitor: (largura, altura) a mais; None = sem recorte
    clip_past: Option<(i32, i32)>,
}

fn shape(h: HWND) -> Shape {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetWindowRect(h, &mut r);
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcMonitor;
        let (mw, mh) = (m.right - m.left, m.bottom - m.top);
        let mut clip: RECT = std::mem::zeroed();
        // 0 = a janela não tem região de recorte
        let has = GetWindowRgnBox(h, &mut clip) != 0;
        Shape {
            past: (r.right - r.left - mw, r.bottom - r.top - mh),
            at_monitor_origin: (r.left, r.top) == (m.left, m.top),
            clip_past: has.then_some((clip.right - clip.left - mw, clip.bottom - clip.top - mh)),
        }
    }
}

/// Janela normal: nem do tamanho da tela, nem esticada, nem recortada (pode até ser maior que a tela, com zoom do Windows).
fn untouched(s: &Shape) -> bool {
    s.clip_past.is_none() && s.past != (0, 0) && s.past != COMPOSED.past
}

/// Tela cheia corrigida: 2 pontos a mais para baixo, recortados de volta ao tamanho do monitor.
const COMPOSED: Shape = Shape {
    past: (0, 2),
    at_monitor_origin: true,
    clip_past: Some((0, 0)),
};

fn run(name: &str, fullscreen: bool) -> (Run, HWND) {
    let script = vec!["wait"; 60].join(",");
    let mut r = start_with(name, &script, |data, _| {
        std::fs::write(
            data.join("config.toml"),
            format!("first_run_done = true\naccount_asked = true\nwindow_fullscreen = {fullscreen}\n"),
        )
        .unwrap();
    });
    let pid = r.child.id();
    let mut found = None;
    wait_until(30, "a janela do Aurora", || {
        found = window_of(pid);
        found.is_some()
    });
    assert!(alive_for(&mut r, 3));
    (r, found.unwrap())
}

#[test]
fn e2e_window_in_fullscreen_is_taller_than_the_screen_and_clipped_to_it() {
    if skip() {
        return;
    }
    // sem jogos o roteiro só anda com isto: as esperas fazem os quadros andarem
    std::env::set_var("AURORA_SCRIPT_NOWAIT", "1");
    let (mut r, h) = run("win-full", true);
    wait_until(20, "a janela 2 pontos além da tela", || shape(h) == COMPOSED);
    assert!(alive_for(&mut r, 3));
    assert_eq!(shape(h), COMPOSED, "o winit desfez o ajuste");
    assert_eq!(
        unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_BORDER,
        0,
        "sem borda: nenhuma linha visível"
    );
}

fn log_of(r: &Run) -> String {
    std::fs::read_to_string(r.data.join("debug.log")).unwrap_or_default()
}

fn applied(r: &Run) -> usize {
    log_of(r).matches("fullscreen kept composed").count()
}

#[test]
fn e2e_window_mode_is_left_alone() {
    if skip() {
        return;
    }
    let (mut r, h) = run("win-windowed", false);
    assert!(alive_for(&mut r, 2));
    assert_eq!(applied(&r), 0, "em janela nada é mexido\n{}", log_of(&r));
    let s = shape(h);
    assert!(untouched(&s), "continua em janela, sem recorte: {s:?}");
}

#[test]
fn e2e_window_is_adjusted_again_after_leaving_and_entering_fullscreen() {
    if skip() {
        return;
    }
    let pause = |n: usize| vec!["wait"; n].join(",");
    // Configurações > "Aurora em tela cheia": desliga (janela) e liga de novo
    let script = format!(
        "{},settings,to:Aurora em tela cheia,accept,{},accept,{}",
        pause(12),
        pause(16),
        pause(40)
    );
    let mut r = start_with("win-toggle", &script, |data, _| {
        std::fs::write(
            data.join("config.toml"),
            "first_run_done = true\naccount_asked = true\nwindow_fullscreen = true\n",
        )
        .unwrap();
    });
    wait_until(60, "o ajuste aplicado de novo depois de voltar à tela cheia", || {
        applied(&r) >= 2
    });
    assert!(alive_for(&mut r, 2));
    let h = window_of(r.child.id()).expect("janela");
    assert_eq!(shape(h), COMPOSED, "{}", log_of(&r));
}

/// Uma pasta do Explorer chamada "Aurora" tem o mesmo título: a correção tem que ir para a janela do próprio Aurora.
#[test]
fn e2e_window_of_another_program_with_the_same_title_is_not_touched() {
    if skip() {
        return;
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    // janela invisível, "sempre por cima" (vem primeiro na procura por título), deste processo de teste
    let decoy = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            wide("STATIC").as_ptr(),
            wide("Aurora").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!decoy.is_null());
    let before = unsafe { GetWindowLongW(decoy, GWL_STYLE) };
    let (mut r, h) = run("win-decoy", true);
    wait_until(20, "o ajuste na janela do Aurora, não na outra", || {
        shape(h) == COMPOSED
    });
    assert!(alive_for(&mut r, 1));
    assert_eq!(
        unsafe { GetWindowLongW(decoy, GWL_STYLE) },
        before,
        "mexeu na janela de outro"
    );
    unsafe { DestroyWindow(decoy) };
}

/// Ao sair da tela cheia o recorte tem que sair junto, senão a janela ficaria cortada.
#[test]
fn e2e_window_leaving_fullscreen_drops_the_clipping() {
    if skip() {
        return;
    }
    let pause = |n: usize| vec!["wait"; n].join(",");
    let script = format!("{},settings,to:Aurora em tela cheia,accept,{}", pause(12), pause(60));
    let mut r = start_with("win-leave", &script, |data, _| {
        std::fs::write(
            data.join("config.toml"),
            "first_run_done = true\naccount_asked = true\nwindow_fullscreen = true\n",
        )
        .unwrap();
    });
    let pid = r.child.id();
    wait_until(60, "a janela fora da tela cheia e sem recorte", || {
        applied(&r) >= 1
            && window_of(pid).is_some_and(|h| {
                let s = shape(h);
                untouched(&s)
            })
    });
    assert!(alive_for(&mut r, 2));
}
