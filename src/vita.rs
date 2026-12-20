//! PS Vita com o Vita3K: jogos extraídos do console (.vpk, .zip ou pasta) e o firmware oficial da Sony.
//! Pacotes .pkg da loja (criptografados) não são tratados.
use std::path::{Path, PathBuf};
use std::process::Command;

const LIST: &str = "http://fus01.psp2.update.playstation.net/update/psp2/list/us/psp2-updatelist.xml";
const HOST: &str = "http://dus01.psp2.update.playstation.net/update/psp2/image/";

pub struct Meta {
    pub title_id: String,
    pub title: Option<String>,
    pub icon: Option<Vec<u8>>,
}

fn from_sfo(sfo: &[u8], icon: Option<Vec<u8>>) -> Option<Meta> {
    let title_id = crate::library::sfo_get(sfo, "TITLE_ID")?.trim().to_string();
    if title_id.len() != 9 || !title_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let title = crate::library::sfo_get(sfo, "TITLE").map(|t| t.replace(['®', '™'], "").replace('\n', " ").trim().to_string()).filter(|t| !t.is_empty());
    Some(Meta { title_id, title, icon })
}

fn entry(archive: &Path, name: &str) -> Option<Vec<u8>> {
    let o = crate::archives::tar().arg("-xOf").arg(archive).arg(name).output().ok()?;
    (o.status.success() && !o.stdout.is_empty()).then_some(o.stdout)
}

/// Lê o código, o nome e o ícone de um jogo (.vpk, .zip ou pasta extraída).
pub fn read(path: &Path) -> Option<Meta> {
    if path.is_dir() {
        let sce = path.join("sce_sys");
        if !path.join("eboot.bin").is_file() {
            return None;
        }
        return from_sfo(&std::fs::read(sce.join("param.sfo")).ok()?, std::fs::read(sce.join("icon0.png")).ok());
    }
    let list = crate::archives::tar().arg("-tf").arg(path).output().ok()?;
    let names = String::from_utf8_lossy(&list.stdout);
    let sfo = names.lines().filter(|n| n.to_lowercase().ends_with("sce_sys/param.sfo")).min_by_key(|n| n.len())?;
    let icon = format!("{}icon0.png", &sfo[..sfo.len() - "param.sfo".len()]);
    from_sfo(&entry(path, sfo)?, entry(path, &icon))
}

/// Pasta de dados do Vita3K (a do usuário, se ele escolheu uma; senão, "dados" ao lado do emulador).
fn pref_dir(exe: &Path) -> PathBuf {
    let beside = exe.parent().unwrap_or(Path::new("."));
    let cfg = std::fs::read_to_string(beside.join("config.yml")).unwrap_or_default();
    cfg.lines()
        .find_map(|l| l.strip_prefix("pref-path:"))
        .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
        .filter(|v| !v.is_empty())
        .map_or_else(|| beside.join("dados"), |v| beside.join(v))
}

fn set_key(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {value}");
    let prefix = format!("{key}:");
    let mut found = false;
    let mut out: Vec<String> = text.lines().map(|l| if l.starts_with(&prefix) { found = true; line.clone() } else { l.to_string() }).collect();
    if !found {
        out.push(line);
    }
    out.join("\n") + "\n"
}

/// Sem assistente de primeira execução e com os dados numa pasta conhecida.
pub fn prepare(exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    let file = dir.join("config.yml");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let mut new = set_key(&text, "initial-setup", "true");
    new = set_key(&new, "discord-rich-presence", "false");
    let pref = pref_dir(exe);
    let _ = std::fs::create_dir_all(&pref);
    new = set_key(&new, "pref-path", &format!("\"{}/\"", pref.to_string_lossy().replace('\\', "/").trim_end_matches('/')));
    if new != text {
        let _ = std::fs::write(&file, new);
    }
}

pub fn firmware_missing(exe: &Path) -> bool {
    let p = pref_dir(exe);
    !p.join("vs0").join("vsh").is_dir() || !p.join("sa0").join("data").is_dir()
}

/// Sistema e pacote de fontes, só do servidor da Sony.
fn firmware_urls(xml: &str) -> Vec<String> {
    ["rel_", "sd_"]
        .iter()
        .filter_map(|kind| {
            xml.split(['<', '>']).map(str::trim).find(|u| {
                u.strip_prefix(HOST).map_or(false, |rest| rest.split('/').nth(1).map_or(false, |d| d.starts_with(kind))) && u.contains("PSP2UPDAT.PUP")
            })
        })
        .map(str::to_string)
        .collect()
}

/// Baixa o firmware oficial e instala pela linha de comando do Vita3K (não abre janela).
pub fn install_firmware(exe: &Path, work: &Path) -> Result<(), String> {
    let ag = ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(900)).build();
    let net = |_| "PS Vita: sem conexão com o servidor da Sony".to_string();
    let xml = ag.get(LIST).call().map_err(net)?.into_string().map_err(|_| "PS Vita: lista de firmware ilegível".to_string())?;
    let urls = firmware_urls(&xml);
    if urls.len() != 2 {
        return Err("PS Vita: a Sony mudou a lista de firmware".into());
    }
    crate::firmware::progress_begin(2);
    for url in urls {
        let pup = work.join("PSP2UPDAT.PUP");
        let resp = ag.get(&url).call().map_err(net)?;
        let ok = std::fs::File::create(&pup).and_then(|mut f| crate::firmware::copy_with_progress(resp, &mut f)).is_ok();
        let done = ok
            && Command::new(exe)
                .args(["--frontend", "sdl", "--firmware"])
                .arg(&pup)
                .current_dir(exe.parent().unwrap_or(Path::new(".")))
                .status()
                .map_or(false, |s| s.success());
        let _ = std::fs::remove_file(&pup);
        crate::firmware::progress_next();
        if !done {
            return Err("PS Vita: a instalação do firmware falhou".into());
        }
    }
    if firmware_missing(exe) {
        return Err("PS Vita: o firmware não ficou instalado".into());
    }
    Ok(())
}

/// Motivo da falha lido do log do Vita3K, em português (None se o log não explica).
pub fn failure_reason(exe: &Path) -> Option<String> {
    let log = std::fs::read_to_string(exe.parent()?.join("vita3k.log")).ok()?;
    reason_from_log(&log)
}

pub(crate) fn reason_from_log(log: &str) -> Option<String> {
    if log.contains("Vitamin dump") {
        return Some("Esse jogo é um \"dump Vitamin\", formato que o Vita3K não aceita. Refaça a extração com NoNpDrm ou FAGDec (VitaShell).".into());
    }
    if log.contains("needs an installed app") {
        return Some("O Vita3K não conseguiu instalar esse jogo. Veja o arquivo vita3k.log na pasta dele.".into());
    }
    None
}

/// O Vita3K recusou instalar o arquivo (dump Vitamin): extrai o jogo direto na pasta de apps do
/// emulador, como faria a instalação, e deixa abrir pelo código. Devolve false se não houver o que fazer.
pub fn install_by_extract(exe: &Path, game: &Path) -> bool {
    let Some(m) = read(game) else { return false };
    if !game.is_file() {
        return false; // pasta já extraída não passa por instalação
    }
    let app = pref_dir(exe).join("ux0").join("app").join(&m.title_id);
    if app.join("eboot.bin").is_file() {
        return false; // já tentado: não repete
    }
    if std::fs::create_dir_all(&app).is_err() {
        return false;
    }
    let ok = crate::archives::tar().arg("-xf").arg(game).arg("-C").arg(&app).output().map_or(false, |o| o.status.success());
    if !ok || !app.join("eboot.bin").is_file() {
        let _ = std::fs::remove_dir_all(&app);
        return false;
    }
    true
}

/// Argumentos para abrir o jogo: já instalado abre pelo código; senão o Vita3K instala e abre.
pub fn launch_args(exe: &Path, game: &Path, fullscreen: bool) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = vec!["--frontend".into(), "sdl".into()];
    if fullscreen {
        a.push("-F".into());
    }
    match read(game) {
        Some(m) if pref_dir(exe).join("ux0").join("app").join(&m.title_id).join("eboot.bin").is_file() => {
            a.push("-r".into());
            a.push(m.title_id.into());
        }
        _ => a.push(game.into()),
    }
    a
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sfo(pairs: &[(&str, &str)]) -> Vec<u8> {
        let (mut keys, mut data, mut table) = (vec![], vec![], vec![]);
        for (k, v) in pairs {
            table.extend((keys.len() as u16).to_le_bytes());
            table.extend(0x0204u16.to_le_bytes());
            table.extend((v.len() as u32 + 1).to_le_bytes());
            table.extend((v.len() as u32 + 1).to_le_bytes());
            table.extend((data.len() as u32).to_le_bytes());
            keys.extend(k.bytes().chain([0]));
            data.extend(v.bytes().chain([0]));
        }
        let key_at = 20 + table.len() as u32;
        let mut out = b"\0PSF".to_vec();
        for n in [0x101, key_at, key_at + keys.len() as u32, pairs.len() as u32] {
            out.extend((n as u32).to_le_bytes());
        }
        out.extend(table);
        out.extend(keys);
        out.extend(data);
        out
    }

    #[test]
    fn explains_vitamin_dump() {
        let log = "[C] [get_archive_contents_path]: A Vitamin dump was detected, aborting installation...\n[E] [main]: The SDL frontend needs an installed app to run";
        assert!(reason_from_log(log).unwrap().contains("Vitamin"));
        assert!(reason_from_log("tudo certo").is_none());
    }

    #[test]
    fn reads_folder_and_vpk() {
        let base = std::env::temp_dir().join(format!("aurora-vita-{}", std::process::id()));
        let app = base.join("PCSA99999");
        std::fs::create_dir_all(app.join("sce_sys")).unwrap();
        std::fs::write(app.join("eboot.bin"), "x").unwrap();
        std::fs::write(app.join("sce_sys").join("param.sfo"), sfo(&[("TITLE", "Jogo de Teste"), ("TITLE_ID", "PCSA99999")])).unwrap();
        let m = read(&app).unwrap();
        assert_eq!((m.title_id.as_str(), m.title.as_deref()), ("PCSA99999", Some("Jogo de Teste")));
        let vpk = base.join("t.vpk");
        assert!(crate::archives::tar().args(["--format", "zip", "-cf"]).arg(&vpk).arg("-C").arg(&app).args(["eboot.bin", "sce_sys"]).status().unwrap().success());
        assert_eq!(read(&vpk).unwrap().title_id, "PCSA99999");
        // instalação por extração (quando o Vita3K recusa o arquivo)
        let emu = base.join("emu");
        std::fs::create_dir_all(&emu).unwrap();
        std::fs::write(emu.join("config.yml"), format!("pref-path: {}/\n", base.join("dados").display().to_string().replace('\\', "/"))).unwrap();
        let exe = emu.join("Vita3K.exe");
        assert!(install_by_extract(&exe, &vpk));
        assert!(base.join("dados/ux0/app/PCSA99999/eboot.bin").is_file());
        assert!(!install_by_extract(&exe, &vpk), "não repete");
        assert!(launch_args(&exe, &vpk, true).iter().any(|a| a == "-r"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn config_and_sony_urls() {
        assert_eq!(set_key("a: 1\ninitial-setup: false\n", "initial-setup", "true"), "a: 1\ninitial-setup: true\n");
        let xml = format!("<image>{HOST}2022/rel_x/PSP2UPDAT.PUP?dest=us</image><image>{HOST}2022/sd_y/PSP2UPDAT.PUP</image><image>http://evil/rel_/PSP2UPDAT.PUP</image>");
        assert_eq!(firmware_urls(&xml).len(), 2);
    }
}

#[cfg(test)]
mod real {
    /// AURORA_VITA3K = Vita3K.exe numa cópia de teste.
    #[test]
    #[ignore]
    fn firmware() {
        let exe = std::path::PathBuf::from(std::env::var("AURORA_VITA3K").unwrap());
        super::prepare(&exe);
        assert!(super::firmware_missing(&exe));
        let t = std::time::Instant::now();
        super::install_firmware(&exe, &std::env::temp_dir()).unwrap();
        println!("firmware do Vita instalado em {:?}", t.elapsed());
    }
}
