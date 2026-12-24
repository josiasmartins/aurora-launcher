//! A Loja no Linux: de onde vem a versão Linux oficial de cada emulador e como instalar um AppImage.
//! Quem não publica versão Linux (Dolphin, bsnes, Project64) usa o pacote do Windows, aberto pelo Wine.
use std::path::Path;

/// (repositório, trechos que o arquivo tem de ter, trechos que não pode ter)
pub type Source = (&'static str, &'static [&'static str], &'static [&'static str]);

pub fn source(id: &str) -> Option<Source> {
    Some(match id {
        "kytyps5" => ("KytyPS5/KytyPS5", &["linux-x86_64"], &[]),
        "eden" => ("eden-emu/eden", &["eden-linux-v", "amd64-gcc-standard"], &[]),
        "rpcs3" => ("RPCS3/rpcs3-binaries-linux", &["linux64"], &[]),
        "pcsx2" => ("PCSX2/pcsx2", &["linux-appimage-x64"], &[]),
        "duckstation" => ("stenzek/duckstation", &["duckstation-x64.appimage"], &[]),
        "ppsspp" => ("hrydgard/ppsspp", &["anylinux-x86_64"], &[]),
        "vita3k" => ("Vita3K/Vita3K", &["x86_64.appimage"], &[]),
        "shadps4" => ("shadps4-emu/shadPS4", &["linux-sdl"], &[]),
        "xenia" => ("xenia-canary/xenia-canary-releases", &["xenia_canary_linux"], &[]),
        "azahar" => ("azahar-emu/azahar", &["azahar.appimage"], &[]),
        "melonds" => ("melonDS-emu/melonDS", &["appimage-x86_64"], &[]),
        "mgba" => ("mgba-emu/mgba", &["appimage-x64"], &[]),
        "mesen" => ("SourMesen/Mesen2", &["linux_x64"], &[]),
        "flycast" => ("flyinghead/flycast", &["x86_64"], &[]),
        "blastem" => ("retrodev.com/blastem", &["blastem64"], &[]),
        _ => return None,
    })
}

/// Formatos de pacote que o Aurora sabe instalar no Linux.
pub fn is_package(name: &str) -> bool {
    let l = name.to_lowercase();
    [".appimage", ".zip", ".7z", ".tar.gz", ".tar.xz", ".tar_.xz"]
        .iter()
        .any(|e| l.ends_with(e))
}

pub fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

/// Coloca o AppImage na pasta do emulador (o da versão anterior sai; configurações e saves ficam).
pub fn place_appimage(downloaded: &Path, url: &str, dir: &Path) -> Result<(), String> {
    let name = url.rsplit('/').next().unwrap_or("emulador.AppImage");
    let name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c))
        .collect();
    for old in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        if old.file_name().to_string_lossy().to_lowercase().ends_with(".appimage") {
            std::fs::remove_file(old.path()).map_err(|e| e.to_string())?;
        }
    }
    let target = dir.join(name);
    std::fs::rename(downloaded, &target).map_err(|e| e.to_string())?;
    make_executable(&target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_store_emulator_has_a_linux_way_to_install() {
        let wine: Vec<&str> = crate::store::PKGS
            .iter()
            .map(|p| p.id)
            .filter(|id| source(id).is_none())
            .collect();
        assert_eq!(wine, crate::emulators::WINE_ONLY);
    }

    #[test]
    fn an_appimage_replaces_the_old_one_and_keeps_the_settings() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("aurora-appimage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Velho-1.0.AppImage"), "velho").unwrap();
        std::fs::write(dir.join("config.ini"), "meu").unwrap();
        let dl = dir.join("baixado.tmp");
        std::fs::write(&dl, "novo").unwrap();
        place_appimage(&dl, "https://exemplo.org/v2/Emu-2.0.AppImage", &dir).unwrap();
        let new = dir.join("Emu-2.0.AppImage");
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "novo");
        assert_ne!(std::fs::metadata(&new).unwrap().permissions().mode() & 0o111, 0);
        assert!(!dir.join("Velho-1.0.AppImage").exists());
        assert_eq!(std::fs::read_to_string(dir.join("config.ini")).unwrap(), "meu");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Rede real: cada emulador com versão Linux precisa resolver um pacote que o Aurora sabe instalar.
    #[test]
    #[ignore]
    fn every_linux_package_resolves() {
        for p in crate::store::PKGS.iter().filter(|p| source(p.id).is_some()) {
            let r = crate::store::fetch_release(p).unwrap_or_else(|e| panic!("{}: {e}", p.id));
            println!("{:12} {} {} MB {}", p.id, r.tag, r.size / 1_000_000, r.url);
            assert!(is_package(&r.url), "{}: {}", p.id, r.url);
        }
    }

    /// Rede real: baixa e instala de verdade o emulador de AURORA_TEST_PKG numa pasta temporária.
    #[test]
    #[ignore]
    fn real_linux_install() {
        let tmp = std::env::temp_dir().join("aurora-store-linux");
        std::env::set_var("AURORA_DATA", &tmp);
        let id = std::env::var("AURORA_TEST_PKG").unwrap();
        let p = crate::store::PKGS.iter().find(|p| p.id == id).unwrap();
        let rel = crate::store::fetch_release(p).unwrap();
        let exe = crate::store::install(p, &rel, &Default::default(), &|| {}).unwrap();
        println!("{id}: {} -> {}", rel.tag, exe.display());
        assert!(exe.exists() && crate::store::is_managed(&exe));
    }
}
