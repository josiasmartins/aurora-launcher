//! Emulador de mentira para os testes de ponta a ponta: registra como foi aberto, "joga" por um instante e grava um save.
//! Escreve "args.txt" (um argumento por linha) ao lado do próprio exe e "<jogo>.sav" (conteúdo de FAKE_SAVE) ao lado do jogo.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        let _ = std::fs::write(dir.join("args.txt"), args.join("\n"));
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
