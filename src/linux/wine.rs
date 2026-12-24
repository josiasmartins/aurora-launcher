//! Camada de compatibilidade para os emuladores que só existem para Windows. A Aurora baixa o Wine sozinha
//! (versão fixa e conferida por hash), usa um "Windows" só dela e nunca deixa o Wine mostrar uma janela própria.
use crate::store::{agent, Progress};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

/// Kron4ek/Wine-Builds: Wine pronto para qualquer distribuição; a versão "wow64" roda programas de 32 bits
/// (o Project64) sem precisar de bibliotecas de 32 bits no sistema.
const NAME: &str = "wine-11.23-amd64-wow64";
const URL: &str = "https://github.com/Kron4ek/Wine-Builds/releases/download/11.23/wine-11.23-amd64-wow64.tar.xz";
const SHA256: &str = "9f5cda8a0f5f8ca0e08337fd133952ae49f0eddf9f63a6879ccec47cdfcc294d";

fn home() -> PathBuf {
    crate::paths::data_dir().join("wine")
}

/// O Wine baixado pela Aurora; se não houver, o do sistema.
pub fn find() -> Option<PathBuf> {
    let ours = home().join(NAME).join("bin").join("wine");
    if ours.is_file() {
        return Some(ours);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join("wine"))
        .find(|p| p.is_file())
}

/// Confere o hash e desempacota `archive` em `dir`.
fn unpack_checked(archive: &Path, sha256: &str, dir: &Path) -> Result<(), String> {
    let mut file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha256 {
        return Err("o Wine baixado veio corrompido (hash não confere)".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::archives::unpack(archive, dir).map_err(|e| format!("falha ao extrair o Wine: {e}"))
}

/// Garante que há um Wine; baixa se preciso, com o mesmo progresso da Loja.
pub fn ensure(prog: &Progress, tick: &dyn Fn()) -> Result<(), String> {
    if find().is_some() {
        return Ok(());
    }
    let dir = home();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("wine.tar.xz");
    let result = (|| {
        prog.phase.store(0, Ordering::Relaxed);
        prog.done.store(0, Ordering::Relaxed);
        let resp = agent()
            .get(URL)
            .call()
            .map_err(|e| format!("falha ao baixar o Wine ({e})"))?;
        let total = resp.header("Content-Length").and_then(|s| s.parse().ok()).unwrap_or(0);
        prog.total.store(total, Ordering::Relaxed);
        let mut input = resp.into_reader();
        let mut out = std::fs::File::create(&file).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = input
                .read(&mut buf)
                .map_err(|e| format!("download interrompido ({e})"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            prog.done.fetch_add(n as u64, Ordering::Relaxed);
            tick();
        }
        drop(out);
        prog.phase.store(2, Ordering::Relaxed);
        tick();
        // extrai ao lado e só então renomeia: uma extração pela metade nunca vale como instalada
        let tmp = dir.join("novo");
        let _ = std::fs::remove_dir_all(&tmp);
        unpack_checked(&file, SHA256, &tmp)?;
        let _ = std::fs::remove_dir_all(dir.join(NAME));
        std::fs::rename(tmp.join(NAME), dir.join(NAME)).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&tmp);
        Ok(())
    })();
    let _ = std::fs::remove_file(&file);
    result
}

/// Um caminho do Linux como o programa do Windows o enxerga (o Wine mostra o disco todo como Z:).
pub fn windows_path(p: &Path) -> String {
    if p.is_absolute() {
        format!("Z:{}", p.to_string_lossy().replace('/', "\\"))
    } else {
        p.to_string_lossy().into_owned()
    }
}

/// `exe` (um programa do Windows) aberto pelo Wine, com os argumentos já convertidos.
pub fn command(exe: &Path, args: &[std::ffi::OsString]) -> Result<Command, String> {
    let wine = find().ok_or("o Wine não está instalado; reinstale o emulador pela Loja")?;
    let mut cmd = Command::new(wine);
    cmd.env("WINEPREFIX", home().join("prefix"))
        .env("WINEDEBUG", "-all")
        // sem as janelas de "instalar Mono/Gecko" do Wine
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
        .arg(exe);
    for a in args {
        let p = Path::new(a);
        if p.is_absolute() && p.exists() {
            cmd.arg(windows_path(p));
        } else {
            cmd.arg(a);
        }
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_programs_get_windows_paths() {
        assert_eq!(
            windows_path(Path::new("/home/a/jogo (USA).z64")),
            "Z:\\home\\a\\jogo (USA).z64"
        );
        assert_eq!(windows_path(Path::new("--fullscreen")), "--fullscreen");
    }

    #[test]
    fn a_wine_download_with_the_wrong_hash_is_refused() {
        let dir = std::env::temp_dir().join(format!("aurora-wine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("w.tar.xz");
        std::fs::write(&file, b"outra coisa").unwrap();
        let err = unpack_checked(&file, SHA256, &dir.join("out")).unwrap_err();
        assert!(err.contains("hash"), "{err}");
        assert!(!dir.join("out").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
