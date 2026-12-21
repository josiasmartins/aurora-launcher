//! Emulador de mentira para os testes de ponta a ponta: "joga" por um instante e grava um save ao lado do jogo.
//! Uso: fakeemu <qualquer argumento> <arquivo do jogo>. Escreve "<jogo>.sav" (conteúdo de FAKE_SAVE) e sai.
fn main() {
    let rom = std::env::args().skip(1).map(std::path::PathBuf::from).find(|p| p.is_file());
    if let Some(rom) = rom {
        let content = std::env::var("FAKE_SAVE").unwrap_or_else(|_| "SAVE".into());
        let _ = std::fs::write(rom.with_extension("sav"), content);
    }
    std::thread::sleep(std::time::Duration::from_millis(1600));
}
