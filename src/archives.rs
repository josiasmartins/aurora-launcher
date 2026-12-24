//! Jogos baixados em .zip/.7z: descompacta sozinho, ao lado do arquivo (que é mantido).
//! Só em pastas de um console (ex.: D:\PS1) e só quando o conteúdo é de jogo: nada de programas.
use crate::systems;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

/// Arquivos que são um jogo por si só (um pacote precisa ter pelo menos um).
const GAME: &[&str] = &[
    "cue", "chd", "iso", "gcm", "rvz", "gcz", "wbfs", "nsp", "xci", "cso", "pbp", "gba", "3ds", "cci", "nds", "sfc",
    "smc", "n64", "z64", "v64", "nes", "gdi", "cdi",
];
/// Acompanhantes aceitos. Qualquer outra extensão faz o pacote ser ignorado.
const EXTRA: &[&str] = &[
    "bin", "raw", "sub", "sbi", "ccd", "img", "m3u", "txt", "nfo", "jpg", "png",
];
const TEMP: &str = ".aurora-tmp";

fn ext(p: &str) -> String {
    Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn safe_contents(names: &[&str]) -> bool {
    let files: Vec<&&str> = names.iter().filter(|n| !n.ends_with('/')).collect();
    let inside = |n: &str| !n.contains(':') && !n.starts_with(['/', '\\']) && !n.split(['/', '\\']).any(|p| p == "..");
    !files.is_empty()
        && files
            .iter()
            .all(|n| inside(n) && (GAME.contains(&ext(n).as_str()) || EXTRA.contains(&ext(n).as_str())))
        && files.iter().any(|n| GAME.contains(&ext(n).as_str()))
}

#[cfg(windows)]
pub(crate) fn tar() -> Command {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into());
    let mut c = Command::new(root.join("System32").join("tar.exe"));
    c.creation_flags(0x0800_0000); // sem janela
    c
}

/// No Linux o `tar` comum não abre .zip; o `bsdtar` (libarchive) abre, com os mesmos argumentos.
#[cfg(not(windows))]
pub(crate) fn tar() -> Command {
    Command::new("bsdtar")
}

fn is_7z(p: &Path) -> bool {
    ext(&p.to_string_lossy()) == "7z"
}

/// Extrai para `dest`, sobrescrevendo o que tiver o mesmo nome. O .7z é lido pelo próprio Aurora, porque o
/// tar.exe de várias versões do Windows não abre LZMA; o .zip continua com o tar do Windows. Os dois
/// recusam caminhos que sairiam de `dest`.
pub(crate) fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    if is_7z(archive) {
        return sevenz_rust2::decompress_file(archive, dest).map_err(|e| e.to_string());
    }
    let o = tar()
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&o.stderr);
    Err(err.lines().next().unwrap_or("").to_string())
}

/// Nomes dentro do pacote (pastas terminam em "/"). `None` se não der para ler.
fn entry_names(archive: &Path) -> Option<Vec<String>> {
    if is_7z(archive) {
        let a = sevenz_rust2::Archive::open(archive).ok()?;
        return Some(
            a.files
                .iter()
                .map(|f| match f.is_directory() {
                    true => format!("{}/", f.name()),
                    false => f.name().to_string(),
                })
                .collect(),
        );
    }
    let list = tar().arg("-tf").arg(archive).output().ok()?;
    list.status.success().then(|| {
        String::from_utf8_lossy(&list.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    })
}

fn extract(archive: &Path) {
    let Some(stem) = archive.file_stem() else { return };
    let dest = archive.with_file_name(stem);
    if dest.exists() {
        return; // já descompactado
    }
    // arquivo com senha ou corrompido não é listado: fica como está
    let Some(names) = entry_names(archive) else { return };
    if !safe_contents(&names.iter().map(String::as_str).collect::<Vec<_>>()) {
        return;
    }
    let mut tmp = dest.clone().into_os_string();
    tmp.push(TEMP);
    let tmp = PathBuf::from(tmp);
    if tmp.exists() || std::fs::create_dir(&tmp).is_err() {
        return;
    }
    if unpack(archive, &tmp).is_err() || std::fs::rename(&tmp, &dest).is_err() {
        let _ = std::fs::remove_dir_all(&tmp); // pasta criada aqui mesmo, incompleta
    }
}

pub fn extract_all(dirs: &[PathBuf]) {
    for root in dirs {
        let walk = WalkDir::new(root).max_depth(4).into_iter().filter_entry(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            e.depth() == 0
                || !(n.starts_with('$') || n.ends_with(TEMP) || crate::library::SKIP_DIRS.contains(&n.as_str()))
        });
        for e in walk.flatten().filter(|e| e.file_type().is_file()) {
            let p = e.path();
            if matches!(ext(&p.to_string_lossy()).as_str(), "zip" | "7z") && systems::hint_from_path(p).is_some() {
                extract(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_game_packages() {
        assert!(safe_contents(&["Jogo (Track 01).bin", "Jogo.cue"]));
        assert!(!safe_contents(&["Jogo.cue", "setup.exe"]));
        assert!(!safe_contents(&["../fora.iso"]));
        assert!(!safe_contents(&["C:/x.iso"]));
        assert!(!safe_contents(&["leia.txt"]));
    }

    #[test]
    fn extracts_into_sibling_folder() {
        let base = std::env::temp_dir().join(format!("aurora-zip-{}", std::process::id()));
        let ps1 = base.join("PS1");
        std::fs::create_dir_all(&ps1).unwrap();
        std::fs::write(ps1.join("a.cue"), "FILE").unwrap();
        assert!(tar()
            .args(["-a", "-cf", "Jogo.zip", "a.cue"])
            .current_dir(&ps1)
            .status()
            .unwrap()
            .success());
        std::fs::remove_file(ps1.join("a.cue")).unwrap();
        extract_all(std::slice::from_ref(&base));
        assert!(ps1.join("Jogo").join("a.cue").is_file());
        assert!(ps1.join("Jogo.zip").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Cria um .7z com o método pedido (o tar desta máquina de testes tem LZMA; o do usuário pode não ter).
    fn make_7z(dir: &Path, out: &str, method: &str, files: &[&str]) {
        assert!(tar()
            .args(["--format", "7zip", "--options"])
            .arg(format!("7zip:compression={method}"))
            .args(["-cf", out])
            .args(files)
            .current_dir(dir)
            .status()
            .unwrap()
            .success());
    }

    #[test]
    fn unpacks_every_7z_method_and_keeps_the_user_files() {
        let base = std::env::temp_dir().join(format!("aurora-7z-{}", std::process::id()));
        for method in ["lzma1", "lzma2", "deflate", "bzip2", "ppmd", "store"] {
            let src = base.join(method).join("src");
            let dest = base.join(method).join("dest");
            std::fs::create_dir_all(src.join("emu").join("bios")).unwrap();
            std::fs::create_dir_all(dest.join("emu")).unwrap();
            let new = "versão nova ".repeat(2000);
            std::fs::write(src.join("emu").join("emu.exe"), &new).unwrap();
            std::fs::write(src.join("emu").join("bios").join("leia.txt"), "ok").unwrap();
            std::fs::write(dest.join("emu").join("emu.exe"), "antiga").unwrap();
            std::fs::write(dest.join("emu").join("config.ini"), "do usuário").unwrap();
            make_7z(&src, "../pacote.7z", method, &["emu"]);
            unpack(&base.join(method).join("pacote.7z"), &dest).unwrap_or_else(|e| panic!("{method}: {e}"));
            let read = |p: &str| std::fs::read_to_string(dest.join("emu").join(p)).unwrap();
            assert_eq!(read("emu.exe"), new, "{method}");
            assert_eq!(read("bios/leia.txt"), "ok", "{method}");
            assert_eq!(read("config.ini"), "do usuário", "{method}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_broken_7z_is_an_error_and_a_game_7z_is_extracted() {
        let base = std::env::temp_dir().join(format!("aurora-7zg-{}", std::process::id()));
        let ps1 = base.join("PS1");
        std::fs::create_dir_all(&ps1).unwrap();
        std::fs::write(ps1.join("a.cue"), "FILE").unwrap();
        make_7z(&ps1, "Jogo.7z", "lzma2", &["a.cue"]);
        std::fs::remove_file(ps1.join("a.cue")).unwrap();
        std::fs::write(ps1.join("Ruim.7z"), "isto não é um 7z").unwrap();
        assert!(unpack(&ps1.join("Ruim.7z"), &ps1).is_err());
        extract_all(std::slice::from_ref(&base));
        assert!(ps1.join("Jogo").join("a.cue").is_file());
        assert!(!ps1.join("Ruim").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Descompacta de verdade a pasta indicada em AURORA_ROMS e lista o que a biblioteca passa a ver.
    #[test]
    #[ignore]
    fn real_folder() {
        let dir = PathBuf::from(std::env::var("AURORA_ROMS").unwrap());
        for g in crate::library::scan(&[dir], &[]) {
            println!("jogo: {} [{}] {}", g.title, g.system, g.path.display());
        }
    }
}
