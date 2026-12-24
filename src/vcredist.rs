//! Microsoft Visual C++: quase todo emulador precisa dele. Sem ele o Windows mostra a caixa "VCRUNTIME140.dll não foi
//! encontrado", então o Aurora confere antes de abrir, baixa o instalador oficial da Microsoft, confere a assinatura e
//! instala em silêncio.
use crate::store::{agent, Progress};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// Endereço permanente da Microsoft para o instalador mais novo (Visual C++ v14, 64 bits), o que a documentação dela
/// indica. O antigo `vs/17` parou numa versão anterior.
const URL: &str = "https://aka.ms/vc14/vc_redist.x64.exe";
const DLLS: [&str; 3] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];

/// Trocas para os testes: só valem num Aurora guiado por roteiro, nunca no uso normal.
fn test_var(name: &str) -> Option<String> {
    std::env::var_os("AURORA_SCRIPT")?;
    std::env::var(name).ok()
}

fn system_dir() -> PathBuf {
    if let Some(d) = test_var("AURORA_SYSTEM32") {
        return d.into();
    }
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32")
}

/// Falta alguma DLL do Visual C++ tanto no Windows quanto ao lado do emulador?
fn missing_in(system: &Path, emu_dir: Option<&Path>) -> bool {
    DLLS.iter()
        .any(|d| !system.join(d).is_file() && !emu_dir.is_some_and(|e| e.join(d).is_file()))
}

pub fn missing(emu_dir: Option<&Path>) -> bool {
    if cfg!(not(windows)) {
        return false;
    }
    missing_in(&system_dir(), emu_dir)
}

/// Baixa, confere e instala. `tick` atualiza a tela; a fase vai em `prog` (0 baixando, 1 conferindo, 2 instalando).
pub fn install(prog: &Progress, tick: &dyn Fn()) -> Result<(), String> {
    let dir = crate::paths::data_dir().join("runtime");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("vc_redist.x64.exe");
    let fake = test_var("AURORA_VCREDIST_URL");
    let done = download(fake.as_deref().unwrap_or(URL), &file, prog, tick).and_then(|_| {
        prog.phase.store(1, Ordering::Relaxed);
        tick();
        if fake.is_none() {
            signed_by_microsoft(&file)?;
        }
        prog.phase.store(2, Ordering::Relaxed);
        tick();
        let code = if fake.is_some() {
            std::process::Command::new(&file)
                .args(["/install", "/quiet", "/norestart"])
                .status()
                .map_err(|e| e.to_string())?
                .code()
                .unwrap_or(-1) as u32
        } else {
            run_elevated(&file, "/install /quiet /norestart")?
        };
        exit_result(code)
    });
    let _ = std::fs::remove_file(&file);
    done
}

fn download(url: &str, to: &Path, prog: &Progress, tick: &dyn Fn()) -> Result<(), String> {
    prog.phase.store(0, Ordering::Relaxed);
    let offline = |e: &dyn std::fmt::Display| format!("Sem conexão para baixar. Confira a internet ({e})");
    let resp = agent().get(url).call().map_err(|e| offline(&e))?;
    let total: u64 = resp.header("Content-Length").and_then(|s| s.parse().ok()).unwrap_or(0);
    prog.total.store(total, Ordering::Relaxed);
    let mut rd = resp.into_reader();
    let mut out = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut got = 0u64;
    loop {
        let n = rd.read(&mut buf).map_err(|e| offline(&e))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        prog.done.store(got, Ordering::Relaxed);
        tick();
    }
    if got == 0 || (total > 0 && got != total) {
        return Err("O download veio incompleto. Tente de novo.".into());
    }
    Ok(())
}

#[cfg(windows)]
/// Só executa como administrador um arquivo com assinatura válida da Microsoft.
pub(crate) fn signed_by_microsoft(file: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // o caminho vai por variável de ambiente: nada dele é interpretado como comando
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$s = Get-AuthenticodeSignature -LiteralPath $env:AURORA_SIGFILE; \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
        ])
        .env("AURORA_SIGFILE", file)
        .env_remove("PSModulePath")
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("Não consegui conferir o arquivo ({e})"))?;
    let line = String::from_utf8_lossy(&out.stdout);
    if line.trim().starts_with("Valid|") && line.contains("O=Microsoft Corporation") {
        Ok(())
    } else {
        crate::paths::dbg(&format!("vcredist signature: {}", line.trim()));
        Err("O arquivo baixado não é da Microsoft; nada foi instalado.".into())
    }
}

#[cfg(windows)]
/// Roda o instalador pedindo permissão de administrador (a única pergunta do Windows) e espera terminar.
fn run_elevated(file: &Path, args: &str) -> Result<u32, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_HIDE};
    let wide = |s: &std::ffi::OsStr| -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide().chain(Some(0)).collect()
    };
    let (verb, path, params) = (wide("runas".as_ref()), wide(file.as_os_str()), wide(args.as_ref()));
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.hwnd = unsafe { GetForegroundWindow() };
    info.lpVerb = verb.as_ptr();
    info.lpFile = path.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 || info.hProcess.is_null() {
        return Ok(CANCELLED);
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(code)
}

const CANCELLED: u32 = 1223;

/// 0 = instalado; 3010 = instalado, pede reinício depois; 1638 = já havia uma versão mais nova.
fn exit_result(code: u32) -> Result<(), String> {
    match code {
        0 | 3010 | 1638 => Ok(()),
        CANCELLED | 1602 => Err("A instalação foi cancelada. Tente de novo e escolha Sim no aviso do Windows.".into()),
        other => Err(format!("O instalador da Microsoft não terminou (código {other}).")),
    }
}

#[cfg(not(windows))]
pub(crate) fn signed_by_microsoft(_file: &Path) -> Result<(), String> {
    Err("o Visual C++ é só do Windows".into())
}

#[cfg(not(windows))]
fn run_elevated(_file: &Path, _args: &str) -> Result<u32, String> {
    Err("o Visual C++ é só do Windows".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn it_is_missing_only_when_neither_windows_nor_the_emulator_has_the_dll() {
        let root = std::env::temp_dir().join(format!("aurora-vc-{}", std::process::id()));
        let (sys, emu) = (root.join("System32"), root.join("emu"));
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::create_dir_all(&emu).unwrap();
        assert!(missing_in(&sys, Some(&emu)), "Windows limpo");
        for d in &DLLS[..2] {
            std::fs::write(sys.join(d), b"x").unwrap();
        }
        assert!(missing_in(&sys, Some(&emu)), "falta o msvcp140");
        std::fs::write(emu.join(DLLS[2]), b"x").unwrap();
        assert!(!missing_in(&sys, Some(&emu)), "o emulador traz a que faltava");
        assert!(missing_in(&sys, None));
        std::fs::write(sys.join(DLLS[2]), b"x").unwrap();
        assert!(!missing_in(&sys, None));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn installer_exit_codes_become_clear_messages() {
        for ok in [0, 3010, 1638] {
            assert!(exit_result(ok).is_ok(), "{ok}");
        }
        assert!(exit_result(1223).unwrap_err().contains("escolha Sim"));
        assert!(exit_result(1602).unwrap_err().contains("cancelada"));
        assert!(exit_result(5).unwrap_err().contains("código 5"));
    }

    #[test]
    fn only_a_microsoft_signed_file_is_accepted() {
        let sys = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        assert!(signed_by_microsoft(&sys.join("kernel32.dll")).is_ok());
        let fake = std::env::temp_dir().join(format!("aurora-unsigned-{}.exe", std::process::id()));
        std::fs::write(&fake, b"MZ nada assinado").unwrap();
        assert!(signed_by_microsoft(&fake).unwrap_err().contains("não é da Microsoft"));
        let _ = std::fs::remove_file(fake);
    }

    /// Baixa o instalador de verdade da Microsoft e confere a assinatura (não instala nada):
    /// `cargo test --release --bin aurora real_microsoft_installer -- --ignored`
    #[test]
    #[ignore]
    fn real_microsoft_installer_downloads_and_is_signed() {
        let file = std::env::temp_dir().join(format!("aurora-vcredist-{}.exe", std::process::id()));
        download(URL, &file, &Progress::default(), &|| {}).unwrap();
        let size = std::fs::metadata(&file).unwrap().len();
        let signed = signed_by_microsoft(&file);
        let _ = std::fs::remove_file(&file);
        assert!(size > 10_000_000, "{size}");
        signed.unwrap();
    }
}
