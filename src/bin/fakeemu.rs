//! Emulador de mentira para os testes de ponta a ponta: registra como foi aberto, "joga" por um instante e grava um save.
//! Escreve "args.txt" (um argumento por linha) ao lado do próprio exe e "<jogo>.sav" (conteúdo de FAKE_SAVE) ao lado do jogo.
/// "ontop.txt" ao lado do exe: abre uma janela em tela cheia, sempre por cima, que volta ao topo a cada 300 ms.
/// É o que o bsnes faz em tela cheia; o menu do Aurora tem que continuar visível por cima dela.
#[cfg(windows)]
fn always_on_top_window() {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let class: Vec<u16> = "FakeEmuTopmost\0".encode_utf16().collect();
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(DefWindowProcW);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let hwnd: HWND = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        let mut msg: MSG = std::mem::zeroed();
        let mut last = std::time::Instant::now();
        loop {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if last.elapsed().as_millis() >= 300 {
                last = std::time::Instant::now();
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// "window.txt" ao lado do exe abre uma janela de jogo (a classe é o nome do exe, para o teste achá-la):
/// "full" = tela cheia; "small" = em janela; "stubborn" = tela cheia que volta ao tamanho dela a cada 100 ms.
#[cfg(windows)]
fn game_window(mode: String, class: String) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        SetProcessDPIAware();
        let class: Vec<u16> = class.encode_utf16().chain(Some(0)).collect();
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(DefWindowProcW);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let (w, h) = match mode.as_str() {
            "small" => (640, 480),
            _ => (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)),
        };
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        let mut msg: MSG = std::mem::zeroed();
        loop {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if mode == "stubborn" {
                SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

fn main() {
    #[cfg(windows)]
    if let Some(exe) = std::env::current_exe().ok() {
        if let Ok(mode) = std::fs::read_to_string(exe.with_file_name("window.txt")) {
            let class = exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            std::thread::spawn(move || game_window(mode.trim().to_string(), class));
        }
    }
    #[cfg(windows)]
    if std::env::current_exe()
        .ok()
        .is_some_and(|e| e.with_file_name("ontop.txt").exists())
    {
        std::thread::spawn(always_on_top_window);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        let _ = std::fs::write(dir.join("args.txt"), args.join("\n"));
    }
    // fazendo de instalador do Visual C++ (testes): "instala" as DLLs na pasta de sistema de mentira
    if args.first().is_some_and(|a| a == "/install") {
        let code: i32 = std::env::var("FAKE_VCREDIST_EXIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if let (0, Some(sys)) = (code, std::env::var_os("AURORA_SYSTEM32")) {
            for dll in ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"] {
                let _ = std::fs::write(std::path::Path::new(&sys).join(dll), b"x");
            }
        }
        std::process::exit(code);
    }
    let rom = args.iter().map(std::path::PathBuf::from).find(|p| p.is_file());
    if let Some(rom) = rom {
        let content = std::env::var("FAKE_SAVE").unwrap_or_else(|_| "SAVE".into());
        let _ = std::fs::write(rom.with_extension("sav"), content);
    }
    // "sleep_ms.txt" ao lado do exe (um número) deixa o "jogo" aberto por mais tempo, para testar o menu em jogo.
    // O antivírus pode segurar o arquivo por um instante: tenta algumas vezes antes de desistir.
    let file = std::env::current_exe().ok().map(|e| e.with_file_name("sleep_ms.txt"));
    let mut ms = 1600u64;
    if let Some(f) = file.filter(|f| f.exists()) {
        for _ in 0..40 {
            if let Some(v) = std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse().ok()) {
                ms = v;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(ms));
}
