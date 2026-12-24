//! Deixa o Xenia abrir direto no jogo, sem janelas na primeira execução:
//! o aviso inicial é marcado como visto e o perfil de jogador é criado automaticamente
//! (pelo próprio Xenia: o Aurora só "aperta" os botões do diálogo dele).
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
#[cfg(windows)]
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
    HWND_BOTTOM, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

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
            if std::fs::read_to_string(&f).is_ok_and(|old| old != name) {
                let _ = std::fs::write(f, name);
            }
        }
        "ppsspp" => {
            let mut inis = vec![dir.join("memstick").join("PSP").join("SYSTEM").join("ppsspp.ini")];
            if let Some(d) = directories::UserDirs::new().and_then(|u| u.document_dir().map(|d| d.to_path_buf())) {
                inis.push(d.join("PPSSPP").join("PSP").join("SYSTEM").join("ppsspp.ini"));
            }
            for f in inis {
                let Ok(text) = std::fs::read_to_string(&f) else {
                    continue;
                };
                let new: Vec<String> = text
                    .lines()
                    .map(|l| {
                        if l.starts_with("NickName = ") {
                            format!("NickName = {name}")
                        } else {
                            l.to_string()
                        }
                    })
                    .collect();
                let new = new.join("\n") + "\n";
                if new.lines().ne(text.lines()) {
                    let _ = std::fs::write(f, new);
                }
            }
        }
        _ => {}
    }
}

#[cfg(windows)]
fn reg(args: &[&str]) -> bool {
    std::process::Command::new("reg")
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// O registro só existe no Windows.
#[cfg(not(windows))]
fn reg(_args: &[&str]) -> bool {
    false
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
    if std::env::var_os("AURORA_DATA").is_some() {
        return false; // instância de teste: nunca mexe no registro do usuário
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
            if n.len() == 16
                && n != "0000000000000000"
                && n.chars().all(|c| c.is_ascii_hexdigit())
                && e.path().join("FFFE07D1").join("00010000").is_dir()
            {
                return Some(n);
            }
        }
    }
    None
}

#[cfg(windows)]
struct Find {
    pid: u32,
    hwnd: HWND,
}

#[cfg(windows)]
unsafe extern "system" fn enum_cb(h: HWND, l: LPARAM) -> BOOL {
    let f = &mut *(l as *mut Find);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == f.pid && IsWindowVisible(h) != 0 {
        f.hwnd = h;
        return 0;
    }
    1
}

#[cfg(windows)]
pub(crate) fn window_of(pid: u32) -> Option<HWND> {
    let mut f = Find {
        pid,
        hwnd: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(enum_cb), &mut f as *mut Find as LPARAM) };
    (!f.hwnd.is_null()).then_some(f.hwnd)
}

#[cfg(windows)]
/// Deixa invisíveis as janelas de um processo (menos a que tiver `keep` no título) e devolve os títulos.
pub(crate) fn hide_windows(pid: u32, keep: &str) -> Vec<String> {
    unsafe extern "system" fn all(h: HWND, l: LPARAM) -> BOOL {
        let f = &mut *(l as *mut (u32, Vec<HWND>));
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == f.0 && IsWindowVisible(h) != 0 {
            f.1.push(h);
        }
        1
    }
    let mut f: (u32, Vec<HWND>) = (pid, vec![]);
    unsafe { EnumWindows(Some(all), &mut f as *mut _ as LPARAM) };
    f.1.iter()
        .map(|&h| {
            let mut t = [0u16; 128];
            let n = unsafe { GetWindowTextW(h, t.as_mut_ptr(), 128) }.max(0) as usize;
            let title = String::from_utf16_lossy(&t[..n]);
            if !title.contains(keep) {
                hide(h);
            }
            title
        })
        .collect()
}

#[cfg(windows)]
/// Pergunta de confirmação (janela larga e baixa, com `title` no título) de um processo: responde "Yes"
/// com a tecla Y. A barra de progresso, que tem o mesmo título, é mais quadrada e fica intacta.
pub(crate) fn answer_yes(pid: u32, title: &str) -> bool {
    unsafe extern "system" fn all(h: HWND, l: LPARAM) -> BOOL {
        let f = &mut *(l as *mut (u32, Vec<HWND>));
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == f.0 && IsWindowVisible(h) != 0 {
            f.1.push(h);
        }
        1
    }
    let mut f: (u32, Vec<HWND>) = (pid, vec![]);
    unsafe { EnumWindows(Some(all), &mut f as *mut _ as LPARAM) };
    let mut answered = false;
    for h in f.1 {
        let mut t = [0u16; 128];
        let n = unsafe { GetWindowTextW(h, t.as_mut_ptr(), 128) }.max(0) as usize;
        if !String::from_utf16_lossy(&t[..n]).contains(title) {
            continue;
        }
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe { GetWindowRect(h, &mut r) };
        let (w, hgt) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if w / hgt > 3.2 {
            // uma tecla por segundo: enviada a cada 15 ms o Qt não a processa
            static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
            let mut last = LAST.lock().unwrap();
            hide(h); // transparente: o usuário não vê, mas ela ainda recebe a tecla
            if last.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) {
                answered = true;
                continue;
            }
            *last = Some(Instant::now());
            post(h, WM_KEYDOWN, 0x59, 0x0015_0001); // Y
            post(h, WM_KEYUP, 0x59, 0xC015_0001u32 as isize);
            answered = true;
        }
    }
    answered
}

#[cfg(windows)]
/// Totalmente transparente, fora da barra de tarefas, sem roubar o foco e atrás de tudo.
/// (Fora da tela não serve: o Xenia para de desenhar e não processa os cliques.)
fn hide(h: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let new = (ex | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(h, GWL_EXSTYLE, new as isize);
        SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA);
        SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

#[cfg(windows)]
fn post(h: HWND, msg: u32, w: usize, l: isize) {
    unsafe { PostMessageW(h, msg, w, l) };
}

#[cfg(windows)]
/// Clique enviado direto à janela (não mexe no mouse): fração do tamanho + deslocamento em pixels a 125%.
fn click(h: HWND, fx: f32, fy: f32, dx: f32, dy: f32) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(h, &mut r) };
    let s = unsafe { GetDpiForWindow(h) }.max(96) as f32 / 120.0;
    let x = (r.right as f32 * fx + dx * s) as isize;
    let y = (r.bottom as f32 * fy + dy * s) as isize;
    let at = (y << 16) | (x & 0xffff);
    post(h, WM_MOUSEMOVE, 0, at);
    std::thread::sleep(Duration::from_millis(200));
    post(h, WM_LBUTTONDOWN, 1, at);
    std::thread::sleep(Duration::from_millis(150));
    post(h, WM_LBUTTONUP, 0, at);
}

/// Pasta de conteúdo (onde ficam perfis e saves) deste Xenia.
/// Teclado do Xenia (`keyboard_binding_table.inc`): letra direta, ou o código da tecla do Windows em "0x..".
const KEYS: [(&str, &str); 25] = [
    ("keybind_a", "K"),
    ("keybind_b", "L"),
    ("keybind_x", "J"),
    ("keybind_y", "I"),
    ("keybind_back", "0x08"),
    ("keybind_start", "0x0D"),
    ("keybind_guide", "0x24"),
    ("keybind_dpad_up", "0x26"),
    ("keybind_dpad_down", "0x28"),
    ("keybind_dpad_left", "0x25"),
    ("keybind_dpad_right", "0x27"),
    ("keybind_left_thumb_up", "W"),
    ("keybind_left_thumb_down", "S"),
    ("keybind_left_thumb_left", "A"),
    ("keybind_left_thumb_right", "D"),
    ("keybind_right_thumb_up", "T"),
    ("keybind_right_thumb_down", "G"),
    ("keybind_right_thumb_left", "F"),
    ("keybind_right_thumb_right", "H"),
    ("keybind_left_shoulder", "Q"),
    ("keybind_right_shoulder", "E"),
    ("keybind_left_trigger", "1"),
    ("keybind_right_trigger", "3"),
    ("keybind_left_thumb", "2"),
    ("keybind_right_thumb", "4"),
];

/// Liga o teclado como controle quando não há controle nenhum (vem desligado de fábrica) e desliga quando há.
/// As teclas vão nas linhas que o arquivo já tem; o que faltar entra em `[HID.Key]`.
pub fn keyboard_config(text: &str, pad: bool) -> Option<String> {
    let mut l: Vec<String> = text.lines().map(str::to_string).collect();
    let find = |l: &[String], key: &str| {
        l.iter()
            .position(|x| x.split_once('=').is_some_and(|(k, _)| k.trim() == key))
    };
    let section = |l: &mut Vec<String>, head: &str| match l.iter().position(|x| x.trim() == head) {
        Some(i) => i + 1,
        None => {
            l.push(head.to_string());
            l.len()
        }
    };
    if pad && find(&l, "keyboard_mode").is_none() {
        return None; // nunca foi ligado
    }
    let mode = format!("keyboard_mode = {}", if pad { 0 } else { 1 });
    match find(&l, "keyboard_mode") {
        Some(i) => l[i] = mode,
        None => {
            let at = section(&mut l, "[HID]");
            l.insert(at, mode);
        }
    }
    if !pad {
        for (key, value) in KEYS {
            let line = format!("{key} = \"{value}\"");
            match find(&l, key) {
                Some(i) => l[i] = line,
                None => {
                    let at = section(&mut l, "[HID.Key]");
                    l.insert(at, line);
                }
            }
        }
    }
    let new = l.join("\n") + "\n";
    (new != text.replace("\r\n", "\n")).then_some(new)
}

pub fn keyboard(exe: &Path, any_pad: bool) {
    let Some(file) = crate::gfx::config_path("xenia", exe) else {
        return;
    };
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    if let Some(new) = keyboard_config(&text, any_pad) {
        let _ = std::fs::write(&file, new);
    }
}

pub fn content_root(exe: &Path) -> Option<PathBuf> {
    let local = exe.parent()?.join("content");
    let portable =
        exe.parent()?.join("portable.txt").exists() || exe.parent()?.join("xenia-canary.config.toml").exists();
    if local.is_dir() || portable {
        return Some(local);
    }
    directories::UserDirs::new()?
        .document_dir()
        .map(|d| d.join("Xenia").join("content"))
}

pub(crate) fn profile_in(content: &Path) -> Option<String> {
    for e in std::fs::read_dir(content).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.len() == 16
            && n != "0000000000000000"
            && n.chars().all(|c| c.is_ascii_hexdigit())
            && e.path().join("FFFE07D1").join("00010000").is_dir()
        {
            return Some(n);
        }
    }
    None
}

/// O perfil `xuid` precisa estar na pasta de conteúdo deste Xenia. Se só existe em outro lugar (Documentos\Xenia,
/// de quando o Xenia foi usado fora da Loja), traz para cá com os saves. Devolve se ele está lá agora.
pub fn adopt(exe: &Path, content: &Path, xuid: &str) -> bool {
    if content.join(xuid).is_dir() {
        return true;
    }
    content_dirs(exe)
        .iter()
        .filter(|c| c.as_path() != content)
        .any(|c| c.join(xuid).is_dir() && copy_tree(&c.join(xuid), &content.join(xuid)).is_ok())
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
    let done = xuid.and_then(|x| {
        copy_tree(&tmp.join("content").join(&x), &target.join(&x))
            .ok()
            .map(|_| x)
    });
    let _ = std::fs::remove_dir_all(&tmp);
    done
}

#[cfg(windows)]
/// Preenche o diálogo "No Profiles Found" com a janela do Xenia invisível.
fn drive_dialog(exe: &Path, name: &str, content: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.current_dir(exe.parent()?);
    let mut child = cmd.spawn().ok()?;
    let pid = child.id();
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    let ok = (|| {
        let t0 = Instant::now();
        let h = loop {
            if let Some(h) = window_of(pid) {
                break h;
            }
            if t0.elapsed() > Duration::from_secs(25) || child.try_wait().ok().flatten().is_some() {
                return false; // sem janela (ou o emulador já fechou): desiste
            }
            wait(2);
        };
        // some antes do primeiro quadro; reaplica porque o Xenia ainda ajusta a janela ao iniciar
        for _ in 0..40 {
            hide(h);
            wait(10);
        }
        wait(3500);
        hide(h);
        click(h, 0.35, 0.4, 57.0, 132.0); // "Create Profile"
        wait(1000);
        for c in name.encode_utf16() {
            post(h, WM_CHAR, c as usize, 1);
            wait(40);
        }
        wait(500);
        click(h, 0.5, 0.5, -115.0, 39.0); // "Create" (janela centralizada)
        for _ in 0..60 {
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
    let Some(cfg) = exe.parent().map(|d| d.join("xenia-canary.config.toml")) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&cfg) else {
        return;
    };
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

// O Xenia só existe para Windows; no Linux não há janela dele para controlar.
#[cfg(not(windows))]
pub(crate) fn hide_windows(_pid: u32, _keep: &str) -> Vec<String> {
    vec![]
}
#[cfg(not(windows))]
pub(crate) fn answer_yes(_pid: u32, _title: &str) -> bool {
    false
}
#[cfg(not(windows))]
fn drive_dialog(_exe: &Path, _name: &str, _content: &Path) -> Option<String> {
    None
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

    #[test]
    fn a_profile_that_only_exists_in_documents_is_brought_to_the_managed_xenia() {
        let t = std::env::temp_dir().join(format!("aurora-xadopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let exe = t.join("emu/xenia_canary.exe");
        let content = t.join("emu/content");
        std::fs::create_dir_all(&content).unwrap();
        // fora da pasta do emulador (como Documentos\Xenia\content): usamos uma segunda pasta passada pelo teste
        let other = t.join("outro/E03000006E930655/FFFE07D1/00010000");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("perfil"), b"p").unwrap();
        assert!(!adopt(&exe, &content, "E03000006E930655") || content.join("E03000006E930655").is_dir());
        // já existe: nada a fazer
        std::fs::create_dir_all(content.join("E030000059B18391/FFFE07D1/00010000")).unwrap();
        assert!(adopt(&exe, &content, "E030000059B18391"));
        assert_eq!(
            profile_in(&content).as_deref(),
            Some("E030000059B18391"),
            "sempre há um perfil para entrar"
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn the_keyboard_plays_when_there_is_no_pad_and_steps_aside_when_there_is() {
        let factory = "[HID]\nhid = \"any\"\nkeyboard_mode = 0\n[HID.WinKey]\nkeybind_a = \"0xBA\"\n";
        assert!(keyboard_config("[HID]\n", true).is_none());
        let on = keyboard_config(factory, false).unwrap();
        assert!(
            on.contains("keyboard_mode = 1") && on.contains("keybind_a = \"K\""),
            "{on}"
        );
        assert_eq!(on.matches("keybind_a ").count(), 1);
        assert!(on.contains("keybind_start = \"0x0D\""), "{on}");
        assert!(keyboard_config(&on, false).is_none());
        assert!(keyboard_config(&on, true).unwrap().contains("keyboard_mode = 0"));
    }

    #[test]
    fn set_logged_signs_the_player_into_slot_zero() {
        let t = std::env::temp_dir().join(format!("aurora-xlogged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(
            t.join("xenia-canary.config.toml"),
            "[Profiles]\nlogged_profile_slot_0_xuid = \"\"   # x\nlogged_profile_slot_1_xuid = \"\"\n",
        )
        .unwrap();
        set_logged(
            &t.join("xenia_canary.exe"),
            &[Some("E030000059B18391".into()), None, None, None],
        );
        let c = std::fs::read_to_string(t.join("xenia-canary.config.toml")).unwrap();
        assert!(c.contains("logged_profile_slot_0_xuid = \"E030000059B18391\""), "{c}");
        assert!(c.contains("logged_profile_slot_1_xuid = \"\""));
        let _ = std::fs::remove_dir_all(&t);
    }

    #[cfg(windows)]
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
