//! Deixa o Xenia abrir direto no jogo, sem janelas na primeira execução:
//! o aviso inicial é marcado como visto e o perfil de jogador é criado automaticamente
//! (pelo próprio Xenia: o Aurora só "aperta" os botões do diálogo dele).
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SetCursorPos};

/// Nome padrão enquanto o usuário não escolhe um em Configurações.
pub const DEFAULT_NAME: &str = "Aurora";

/// Regras de gamertag do Xbox 360 (servem para os demais emuladores): até 15, letras, números e
/// espaços simples, começando por letra. Vazio se não sobrar nada válido.
pub fn clean_name(s: &str) -> String {
    let mut o = String::new();
    for c in s.trim().chars() {
        if (c.is_ascii_alphabetic()) || (!o.is_empty() && (c.is_ascii_digit() || (c == ' ' && !o.ends_with(' ')))) {
            if o.is_empty() {
                o.push(c.to_ascii_uppercase());
            } else {
                o.push(c);
            }
        }
    }
    o.chars().take(15).collect::<String>().trim_end().to_string()
}

/// Leva o nome da conta do Aurora aos emuladores que guardam um nome de usuário em arquivo texto.
pub fn apply_name(emu: &str, exe: &Path, name: &str) {
    let Some(dir) = exe.parent() else { return };
    match emu {
        "rpcs3" => {
            let f = dir.join("dev_hdd0").join("home").join("00000001").join("localusername");
            if std::fs::read_to_string(&f).map_or(false, |old| old != name) {
                let _ = std::fs::write(f, name);
            }
        }
        "ppsspp" => {
            let mut inis = vec![dir.join("memstick").join("PSP").join("SYSTEM").join("ppsspp.ini")];
            if let Some(d) = directories::UserDirs::new().and_then(|u| u.document_dir().map(|d| d.to_path_buf())) {
                inis.push(d.join("PPSSPP").join("PSP").join("SYSTEM").join("ppsspp.ini"));
            }
            for f in inis {
                let Ok(text) = std::fs::read_to_string(&f) else { continue };
                let new: Vec<String> = text.lines().map(|l| if l.starts_with("NickName = ") { format!("NickName = {name}") } else { l.to_string() }).collect();
                let new = new.join("\n") + "\n";
                if new.lines().ne(text.lines()) {
                    let _ = std::fs::write(f, new);
                }
            }
        }
        _ => {}
    }
}

fn reg(args: &[&str]) -> bool {
    std::process::Command::new("reg").args(args).creation_flags(0x0800_0000).output().map_or(false, |o| o.status.success())
}

/// Chamar antes de abrir o Xenia. Devolve true se o aviso inicial foi dispensado agora (primeira vez).
pub fn prepare(exe: &Path) -> bool {
    // instalação da Loja: saves e perfil ficam na própria pasta do emulador
    if crate::store::is_managed(exe) {
        if let Some(dir) = exe.parent() {
            let p = dir.join("portable.txt");
            if !p.exists() {
                let _ = std::fs::write(p, "");
            }
        }
    }
    const KEY: &str = r"HKCU\Software\Xenia";
    if reg(&["query", KEY, "/v", "XEFLAGS"]) {
        return false;
    }
    reg(&["add", KEY, "/v", "XEFLAGS", "/t", "REG_QWORD", "/d", "1", "/f"])
}

fn content_dirs(exe: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = exe.parent().map(|d| d.join("content")).into_iter().collect();
    if let Some(u) = directories::UserDirs::new() {
        if let Some(d) = u.document_dir() {
            v.push(d.join("Xenia").join("content"));
        }
    }
    v
}

/// Primeiro perfil existente (pasta com 16 dígitos hexadecimais).
pub fn first_profile(exe: &Path) -> Option<String> {
    for c in content_dirs(exe) {
        for e in std::fs::read_dir(c).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.len() == 16 && n != "0000000000000000" && n.chars().all(|c| c.is_ascii_hexdigit()) && e.path().join("FFFE07D1").join("00010000").is_dir() {
                return Some(n);
            }
        }
    }
    None
}

fn focused(pid: u32) -> bool {
    let mut p = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut p) };
    p == pid
}

fn key(vk: u16, scan: u16, flags: u32) {
    let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

fn mouse(flags: u32) {
    let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
}

/// Clica num ponto da janela em foco: fração do tamanho + deslocamento em pixels a 125% de escala
/// (os diálogos do Xenia não aceitam teclado, só mouse ou controle). Devolve o cursor ao lugar.
fn click(pid: u32, fx: f32, fy: f32, dx: f32, dy: f32) -> bool {
    if !focused(pid) {
        return false;
    }
    unsafe {
        let h = GetForegroundWindow();
        let mut r: RECT = std::mem::zeroed();
        let mut o = POINT { x: 0, y: 0 };
        let mut old = POINT { x: 0, y: 0 };
        if GetClientRect(h, &mut r) == 0 || ClientToScreen(h, &mut o) == 0 {
            return false;
        }
        let s = GetDpiForWindow(h).max(96) as f32 / 120.0;
        GetCursorPos(&mut old);
        SetCursorPos(o.x + (r.right as f32 * fx + dx * s) as i32, o.y + (r.bottom as f32 * fy + dy * s) as i32);
        std::thread::sleep(Duration::from_millis(150));
        mouse(MOUSEEVENTF_LEFTDOWN);
        std::thread::sleep(Duration::from_millis(100));
        mouse(MOUSEEVENTF_LEFTUP);
        std::thread::sleep(Duration::from_millis(100));
        SetCursorPos(old.x, old.y);
    }
    true
}

/// Pasta de conteúdo (onde ficam perfis e saves) deste Xenia.
pub fn content_root(exe: &Path) -> Option<PathBuf> {
    let local = exe.parent()?.join("content");
    let portable = exe.parent()?.join("portable.txt").exists() || exe.parent()?.join("xenia-canary.config.toml").exists();
    if local.is_dir() || portable {
        return Some(local);
    }
    directories::UserDirs::new()?.document_dir().map(|d| d.join("Xenia").join("content"))
}

fn profile_in(content: &Path) -> Option<String> {
    for e in std::fs::read_dir(content).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.len() == 16 && n != "0000000000000000" && n.chars().all(|c| c.is_ascii_hexdigit()) && e.path().join("FFFE07D1").join("00010000").is_dir() {
            return Some(n);
        }
    }
    None
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &t)?;
        } else {
            std::fs::copy(e.path(), t)?;
        }
    }
    Ok(())
}

/// Cria um perfil com este nome e o copia para `target`. O Xenia só oferece "criar perfil" quando não
/// há nenhum, então isso roda numa cópia vazia e temporária dele. Devolve o XUID. Bloqueia.
pub fn create_profile(exe: &Path, name: &str, target: &Path) -> Option<String> {
    let tmp = std::env::temp_dir().join("aurora-xenia-perfil");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).ok()?;
    let copy = tmp.join("xenia_canary.exe");
    std::fs::copy(exe, &copy).ok()?;
    std::fs::write(tmp.join("portable.txt"), "").ok()?;
    let xuid = drive_dialog(&copy, name, &tmp.join("content"));
    let done = xuid.and_then(|x| copy_tree(&tmp.join("content").join(&x), &target.join(&x)).ok().map(|_| x));
    let _ = std::fs::remove_dir_all(&tmp);
    done
}

/// Preenche o diálogo "No Profiles Found". Só clica e digita enquanto a janela do Xenia está em foco.
fn drive_dialog(exe: &Path, name: &str, content: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.current_dir(exe.parent()?).arg("--fullscreen=true");
    let mut child = cmd.spawn().ok()?;
    let pid = child.id();
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    let ok = (|| {
        let t0 = Instant::now();
        while !focused(pid) {
            if t0.elapsed() > Duration::from_secs(25) {
                return false;
            }
            wait(100);
        }
        wait(3500);
        // "Create Profile": o diálogo fica em 35% x 40% da janela
        if !click(pid, 0.35, 0.4, 57.0, 132.0) {
            return false;
        }
        wait(1000);
        for c in name.encode_utf16() {
            if !focused(pid) {
                return false;
            }
            key(0, c, KEYEVENTF_UNICODE);
            key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
            wait(40);
        }
        wait(400);
        // "Create": a janela "Create Profile" é centralizada
        if !click(pid, 0.5, 0.5, -115.0, 39.0) {
            return false;
        }
        for _ in 0..50 {
            if profile_in(content).is_some() {
                wait(1500); // deixa o Xenia terminar de gravar
                return true;
            }
            wait(100);
        }
        false
    })();
    let _ = child.kill();
    let _ = child.wait();
    ok.then(|| profile_in(content)).flatten()
}

/// Deixa conectados exatamente estes perfis (posição = controle 1 a 4) na configuração do Xenia.
pub fn set_logged(exe: &Path, slots: &[Option<String>; 4]) {
    let Some(cfg) = exe.parent().map(|d| d.join("xenia-canary.config.toml")) else { return };
    let Ok(text) = std::fs::read_to_string(&cfg) else { return };
    let new: Vec<String> = text
        .lines()
        .map(|l| {
            for (i, x) in slots.iter().enumerate() {
                let key = format!("logged_profile_slot_{i}_xuid");
                if l.starts_with(&key) {
                    return format!("{key} = \"{}\"", x.as_deref().unwrap_or(""));
                }
            }
            l.to_string()
        })
        .collect();
    let _ = std::fs::write(cfg, new.join("\n") + "\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(clean_name("  9joao  silva_! "), "Joao silva");
        assert_eq!(clean_name("123"), "");
        assert_eq!(clean_name("abcdefghijklmnopqrst").len(), 15);
    }

    /// Cria dois perfis num Xenia de verdade (apontado por AURORA_XENIA_TEST), gravando numa pasta temporária.
    #[test]
    #[ignore]
    fn real_profiles() {
        let exe = PathBuf::from(std::env::var("AURORA_XENIA_TEST").unwrap());
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware() };
        prepare(Path::new("C:\\nao-gerenciado\\xenia.exe"));
        let out = std::env::temp_dir().join("aurora-perfis-teste");
        let _ = std::fs::remove_dir_all(&out);
        let a = create_profile(&exe, "Aurora", &out).expect("perfil 1");
        let b = create_profile(&exe, "Visitante", &out).expect("perfil 2");
        assert_ne!(a, b);
        println!("perfis {a} {b}");
    }
}
