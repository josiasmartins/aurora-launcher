//! O que o emulador precisa além do jogo, quando existe fonte legítima:
//! PS1 = OpenBIOS (livre, MIT, do PCSX-Redux); PS3 = firmware oficial publicado pela Sony.
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

const OPENBIOS_URL: &str = "https://mirrors.mit.edu/libreboot/stable/25.06/roms/playstation/openbios.bin";
const OPENBIOS_SHA256: &str = "9ed533a9d2d8d1cf9de68870ee7ad13f650cd1348e4f5ebbc7fd157c4f963533";
const PS3_LIST: &str = "http://fus01.ps3.update.playstation.net/update/ps3/list/us/ps3-updatelist.txt";
const BAR: &str = "Firmware Installer";
const PS3_HOST: &str = "http://dus01.ps3.update.playstation.net/update/ps3/image/";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(900)).user_agent("Aurora-Launcher/1.0").build()
}

/// Grava a OpenBIOS na pasta de BIOS do DuckStation. Só aceita o arquivo exato (conferido pela soma).
pub fn openbios(bios_dir: &Path) -> Result<(), String> {
    let mut buf = vec![];
    agent()
        .get(OPENBIOS_URL)
        .call()
        .map_err(|_| "PS1: sem conexão para baixar a OpenBIOS".to_string())?
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut buf)
        .map_err(|_| "PS1: o download da OpenBIOS falhou".to_string())?;
    if format!("{:x}", Sha256::digest(&buf)) != OPENBIOS_SHA256 {
        return Err("PS1: a OpenBIOS baixada não confere e foi descartada".into());
    }
    std::fs::create_dir_all(bios_dir).and_then(|_| std::fs::write(bios_dir.join("openbios.bin"), &buf)).map_err(|e| format!("PS1: {e}"))
}

pub fn ps3_missing(exe: &Path) -> bool {
    exe.parent().map_or(false, |d| !d.join("dev_flash").join("vsh").join("module").join("vsh.self").is_file())
}

/// Endereço do pacote completo na lista oficial (só aceita o servidor da Sony).
fn pup_url(list: &str) -> Option<&str> {
    list.split([';', '\n']).filter_map(|f| f.trim().strip_prefix("CDN=")).find(|u| u.starts_with(PS3_HOST) && u.ends_with("/PS3UPDAT.PUP"))
}

/// Baixa o firmware e o instala no RPCS3, mostrando apenas a barra de progresso. O RPCS3 confere a integridade do pacote.
pub fn ps3_install(exe: &Path, work: &Path) -> Result<(), String> {
    let net = |_| "PS3: sem conexão com o servidor da Sony".to_string();
    let ag = agent();
    let list = ag.get(PS3_LIST).call().map_err(net)?.into_string().map_err(|_| "PS3: lista de firmware ilegível".to_string())?;
    let url = pup_url(&list).ok_or("PS3: a Sony mudou a lista de firmware")?;
    let pup = work.join("PS3UPDAT.PUP");
    let resp = ag.get(url).call().map_err(net)?;
    let size: u64 = resp.header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let got = std::fs::File::create(&pup)
        .and_then(|mut f| std::io::copy(&mut resp.into_reader().take(600_000_000), &mut f))
        .map_err(|_| "PS3: o download do firmware falhou".to_string())?;
    let result = if got == 0 || (size > 0 && got != size) {
        Err("PS3: o firmware chegou incompleto".to_string())
    } else {
        run_installer(exe, &pup)
    };
    let _ = std::fs::remove_file(&pup);
    result
}

/// RPCS3 sem a tela de boas-vindas nem o aviso de "firmware instalado".
pub fn quiet_gui(exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    let gui = dir.join("GuiConfigs").join("CurrentSettings.ini");
    let text = std::fs::read_to_string(&gui).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for key in ["infoBoxEnabledWelcome", "infoBoxEnabledInstallPUP"] {
        crate::duck::set(&mut lines, "main_window", key, "false");
    }
    let new = lines.join("\n") + "\n";
    if new != text {
        let _ = std::fs::create_dir_all(dir.join("GuiConfigs"));
        let _ = std::fs::write(&gui, new);
    }
}

fn run_installer(exe: &Path, pup: &Path) -> Result<(), String> {
    let dir = exe.parent().ok_or("PS3: pasta do RPCS3 inválida")?;
    quiet_gui(exe);

    let mut child = std::process::Command::new(exe).arg("--installfw").arg(pup).current_dir(dir).spawn().map_err(|e| format!("PS3: {e}"))?;
    let pid = child.id();
    let start = Instant::now();
    let mut done_since = None;
    while start.elapsed() < Duration::from_secs(300) && matches!(child.try_wait(), Ok(None)) {
        // a barra de instalação fica visível (escondida, o RPCS3 para); o resto dele não aparece
        let installing = crate::xenia::hide_windows(pid, BAR).iter().any(|t| t.contains(BAR));
        if !installing && !ps3_missing(exe) {
            // instalado e sem a barra de progresso: espera um instante para terminar de gravar
            if done_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(1) {
                break;
            }
        } else {
            done_since = None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let _ = child.kill();
    let _ = child.wait();
    if ps3_missing(exe) {
        Err("PS3: o RPCS3 não conseguiu instalar o firmware".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sony_urls() {
        let ok = format!("Dest=84;CDN={PS3_HOST}us/2026/PS3UPDAT.PUP;CDN_Timeout=30;");
        assert!(pup_url(&ok).is_some());
        assert!(pup_url("CDN=http://evil.example/PS3UPDAT.PUP;").is_none());
    }

    /// AURORA_RPCS3 = rpcs3.exe numa cópia sem firmware.
    #[test]
    #[ignore]
    fn real_firmware() {
        let exe = std::path::PathBuf::from(std::env::var("AURORA_RPCS3").unwrap());
        let work = std::env::temp_dir();
        assert!(ps3_missing(&exe));
        let t = Instant::now();
        ps3_install(&exe, &work).unwrap();
        println!("firmware instalado em {:?}", t.elapsed());
        let dir = work.join(format!("aurora-ob-{}", std::process::id()));
        openbios(&dir).unwrap();
        println!("openbios ok: {}", dir.join("openbios.bin").metadata().unwrap().len());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
