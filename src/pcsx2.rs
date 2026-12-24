//! PCSX2: deixa o emulador pronto antes do primeiro jogo, para o assistente de configuração ("Welcome to PCSX2!")
//! nunca aparecer. Pula o assistente, desliga a busca de atualização e aponta para a BIOS que já está no PC.
use std::path::{Path, PathBuf};

/// BIOS de PS2: arquivos .bin de 4 MB. Prefere a americana, depois qualquer outra.
pub(crate) fn find_bios(dir: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bin"))
                && p.metadata().is_ok_and(|m| m.len() >= 3 * 1024 * 1024)
        })
        .collect();
    v.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        (!n.contains("-us") && !n.contains("usa"), n)
    });
    v.into_iter().next()
}

/// Pastas "BIOS" ao lado das ROMs (D:\PS2\games -> D:\PS2\BIOS) e dentro delas.
fn bios_dirs(rom_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    for r in rom_dirs {
        let r = r.clone();
        for base in [
            Some(r.clone()),
            r.parent().map(Path::to_path_buf),
            r.parent().and_then(Path::parent).map(Path::to_path_buf),
        ]
        .into_iter()
        .flatten()
        {
            for n in ["BIOS", "bios", "Bios"] {
                let d = base.join(n);
                if d.is_dir() && !out.contains(&d) {
                    out.push(d);
                }
            }
        }
    }
    // a pasta de jogos pode ser o disco inteiro (D:\): procura "BIOS" também nas subpastas (D:\PS2\BIOS)
    for r in rom_dirs {
        let walk = walkdir::WalkDir::new(r).max_depth(3).into_iter().filter_entry(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            !(n.starts_with('$')
                || n == "windows"
                || n == "program files"
                || n == "program files (x86)"
                || n == "system volume information")
        });
        for e in walk.flatten() {
            if e.file_type().is_dir()
                && e.file_name().to_string_lossy().eq_ignore_ascii_case("bios")
                && !out.contains(&e.path().to_path_buf())
                && find_bios(e.path()).is_some()
            {
                out.push(e.path().to_path_buf());
            }
        }
    }
    out
}

/// Os atalhos que o próprio PCSX2 cria na primeira vez (salvar e carregar estado, menu...). Como a Aurora entrega o
/// arquivo pronto, é ela quem precisa escrevê-los.
const HOTKEYS: [(&str, &str); 9] = [
    ("ToggleFullscreen", "Keyboard/Alt & Keyboard/Return"),
    ("LoadStateFromSlot", "Keyboard/F3"),
    ("SaveStateToSlot", "Keyboard/F1"),
    ("NextSaveStateSlot", "Keyboard/F2"),
    ("PreviousSaveStateSlot", "Keyboard/Shift & Keyboard/F2"),
    ("OpenPauseMenu", "Keyboard/Escape"),
    ("TogglePause", "Keyboard/Space"),
    ("ToggleTurbo", "Keyboard/Tab"),
    ("Screenshot", "Keyboard/F8"),
];

pub(crate) fn configure(text: &str, bios: Option<(&Path, &str)>) -> String {
    let mut l: Vec<String> = text.lines().map(str::to_string).collect();
    // sem SettingsVersion o PCSX2 recusa o arquivo, apaga tudo e abre o assistente de configuração
    if !l
        .iter()
        .any(|x| x.split('=').next().map(str::trim) == Some("SettingsVersion"))
    {
        crate::duck::set(&mut l, "UI", "SettingsVersion", "1");
        if !l.iter().any(|x| x.trim() == "[Hotkeys]") {
            for (k, v) in HOTKEYS {
                crate::duck::set(&mut l, "Hotkeys", k, v);
            }
        }
    }
    crate::duck::set(&mut l, "UI", "SetupWizardIncomplete", "false");
    crate::duck::set(&mut l, "UI", "ConfirmShutdown", "false");
    // sem isto a janela principal (a lista de jogos) fica aberta por cima do jogo em tela cheia
    crate::duck::set(&mut l, "UI", "HideMainWindowWhenRunning", "true");
    crate::duck::set(&mut l, "AutoUpdater", "CheckAtStartup", "false");
    if let Some((dir, file)) = bios {
        crate::duck::set(&mut l, "Folders", "Bios", &dir.to_string_lossy());
        crate::duck::set(&mut l, "Filenames", "BIOS", file);
    }
    l.join("\n") + "\n"
}

/// Botões do DualShock 2 -> controle Xbox (primeiro controle SDL), do mesmo jeito que o PCSX2 faz no "mapeamento automático".
const PAD: [(&str, &str); 28] = [
    ("Up", "SDL-0/DPadUp"),
    ("Right", "SDL-0/DPadRight"),
    ("Down", "SDL-0/DPadDown"),
    ("Left", "SDL-0/DPadLeft"),
    ("Triangle", "SDL-0/Y"),
    ("Circle", "SDL-0/B"),
    ("Cross", "SDL-0/A"),
    ("Square", "SDL-0/X"),
    ("Select", "SDL-0/Back"),
    ("Start", "SDL-0/Start"),
    ("L1", "SDL-0/LeftShoulder"),
    ("L2", "SDL-0/+LeftTrigger"),
    ("R1", "SDL-0/RightShoulder"),
    ("R2", "SDL-0/+RightTrigger"),
    ("L3", "SDL-0/LeftStick"),
    ("R3", "SDL-0/RightStick"),
    ("LUp", "SDL-0/-LeftY"),
    ("LRight", "SDL-0/+LeftX"),
    ("LDown", "SDL-0/+LeftY"),
    ("LLeft", "SDL-0/-LeftX"),
    ("RUp", "SDL-0/-RightY"),
    ("RRight", "SDL-0/+RightX"),
    ("RDown", "SDL-0/+RightY"),
    ("RLeft", "SDL-0/-RightX"),
    ("Type", "DualShock2"),
    ("Analog", "SDL-0/Guide"),
    ("LargeMotor", "SDL-0/LargeMotor"),
    ("SmallMotor", "SDL-0/SmallMotor"),
];

/// De fábrica o Jogador 1 do PCSX2 só responde ao teclado. Liga ao controle Xbox, a menos que o usuário já tenha
/// mapeado um controle (então nada muda). None = não precisa mexer.
pub(crate) fn bind_pad(text: &str) -> Option<String> {
    let mut l: Vec<String> = text.lines().map(str::to_string).collect();
    let mut in_pad = false;
    // "Up" pode aparecer duas vezes (controle e teclado): basta uma delas ser de controle
    let mut has_pad = false;
    for x in &l {
        if x.starts_with('[') {
            in_pad = x.trim() == "[Pad1]";
        } else if in_pad && x.split('=').next().map(str::trim) == Some("Up") {
            has_pad |= x
                .split_once('=')
                .is_some_and(|(_, v)| !v.trim().starts_with("Keyboard/"));
        }
    }
    // O PCSX2 escreve o sinal do eixo depois da barra (`SDL-0/+LeftTrigger`). Com o sinal na frente ele recusa
    // ("Invalid binding") e gatilhos e analógicos ficam mortos: conserta o que o Aurora 1.4.23 deixou assim.
    let repaired = fix_axis_signs(&mut l);
    let keys: Vec<(&str, &str)> = crate::keyboard::PS.iter().map(|k| (k.0, k.2)).collect();
    if has_pad {
        // já tem controle (ou outro mapeamento do usuário): só garante o teclado ao lado
        let added = crate::keyboard::add_to_ini(&mut l, "Pad1", &keys);
        return (repaired || added).then(|| l.join("\n") + "\n");
    }
    for (k, v) in PAD {
        crate::duck::set(&mut l, "Pad1", k, v);
    }
    crate::keyboard::add_to_ini(&mut l, "Pad1", &keys);
    crate::duck::set(&mut l, "InputSources", "SDL", "true");
    Some(l.join("\n") + "\n")
}

/// `L2 = +SDL-0/LeftTrigger` -> `L2 = SDL-0/+LeftTrigger` no [Pad1]. Devolve true se mudou algo.
fn fix_axis_signs(l: &mut [String]) -> bool {
    let mut in_pad = false;
    let mut changed = false;
    for x in l.iter_mut() {
        if x.starts_with('[') {
            in_pad = x.trim() == "[Pad1]";
            continue;
        }
        let Some((k, v)) = x.split_once('=') else { continue };
        let v = v.trim();
        let Some(rest) = v.strip_prefix(['+', '-']) else {
            continue;
        };
        if in_pad && rest.starts_with("SDL-") && rest.contains('/') {
            let (dev, name) = rest.split_once('/').unwrap();
            *x = format!("{} = {}/{}{}", k.trim(), dev, &v[..1], name);
            changed = true;
        }
    }
    changed
}

/// O arquivo de configuração que este PCSX2 usa (mesmo que ainda não exista).
fn ini_path(exe: &Path) -> Option<PathBuf> {
    crate::gfx::config_path("pcsx2", exe).or_else(|| {
        let d = exe.parent()?;
        Some(if d.join("portable.ini").exists() || d.join("portable.txt").exists() {
            d.join("inis/PCSX2.ini")
        } else {
            directories::UserDirs::new()?
                .document_dir()?
                .join("PCSX2/inis/PCSX2.ini")
        })
    })
}

/// A pasta `bios` do próprio PCSX2.
pub(crate) fn bios_folder(exe: &Path) -> Option<PathBuf> {
    Some(ini_path(exe)?.parent()?.parent()?.join("bios"))
}

/// Pasta de BIOS que o PCSX2 já está configurado para usar.
fn configured_bios(ini: &str, data: &Path) -> Option<PathBuf> {
    let folders = ini.split("[Folders]").nth(1)?.split("\n[").next()?;
    folders.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "Bios" && !v.trim().is_empty()).then(|| data.join(v.trim()))
    })
}

/// Antes de abrir um jogo de PS2. Devolve false se não há BIOS: aí o PCSX2 não pode ser aberto, porque ele mesmo
/// mostraria o assistente ou um erro. Quem pede a BIOS é a Aurora.
pub(crate) fn prepare(exe: &Path, rom_dirs: &[PathBuf]) -> bool {
    let Some(ini) = ini_path(exe) else {
        return false;
    };
    let old = std::fs::read_to_string(&ini).unwrap_or_default();
    let data = ini.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    let bios = configured_bios(&old, data)
        .into_iter()
        .chain([data.join("bios")])
        .chain(bios_dirs(rom_dirs))
        .find_map(|d| find_bios(&d).map(|f| (d, f)));
    let bios_ref = bios.as_ref().map(|(d, f)| {
        (
            d.as_path(),
            f.file_name().unwrap_or_default().to_string_lossy().to_string(),
        )
    });
    let mut new = configure(&old, bios_ref.as_ref().map(|(d, f)| (*d, f.as_str())));
    if crate::gfx::xinput_connected() {
        if let Some(n) = bind_pad(&new) {
            new = n;
        }
    }
    if new.trim() != old.trim() {
        if let Some(p) = ini.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(&ini, new);
    }
    bios.is_some()
}

/// Tamanho mínimo de um arquivo para ser uma BIOS de PS2.
pub(crate) fn looks_like_bios(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bin"))
        && p.metadata().is_ok_and(|m| m.len() >= 3 * 1024 * 1024)
}

/// Copia a BIOS que o usuário escolheu para a pasta do PCSX2 (o arquivo original fica onde está).
pub(crate) fn import_bios(exe: &Path, file: &Path) -> Result<(), String> {
    let dir = bios_folder(exe).ok_or("pasta do PCSX2 não encontrada")?;
    let name = file.file_name().ok_or("arquivo inválido")?;
    let dest = dir.join(name);
    if looks_like_bios(&dest) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::copy(file, &dest))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setup_wizard_is_skipped() {
        let first_run = "[UI]\nTheme = darkfusionblue\nSetupWizardIncomplete = true\n\n[Folders]\nBios = bios\n\n[Filenames]\nBIOS = \n";
        let out = configure(first_run, Some((Path::new("D:\\PS2\\BIOS"), "scph77001-us.bin")));
        assert!(
            out.contains("SetupWizardIncomplete = false") && !out.contains("SetupWizardIncomplete = true"),
            "{out}"
        );
        assert!(
            out.contains("Bios = D:\\PS2\\BIOS") && out.contains("BIOS = scph77001-us.bin"),
            "{out}"
        );
        assert!(out.contains("CheckAtStartup = false") && out.contains("Theme = darkfusionblue"));
        assert_eq!(
            configure(&out, Some((Path::new("D:\\PS2\\BIOS"), "scph77001-us.bin"))).trim(),
            out.trim(),
            "aplicar duas vezes não muda nada"
        );
    }

    #[test]
    fn it_finds_the_bios_when_the_games_folder_is_the_whole_drive() {
        let t = std::env::temp_dir().join(format!("aurora-ps2drive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("PS2/BIOS")).unwrap();
        std::fs::create_dir_all(t.join("PS2/games")).unwrap();
        std::fs::create_dir_all(t.join("PSVITA/BIOS")).unwrap(); // sem .bin de PS2: ignorada
        std::fs::write(t.join("PS2/BIOS/scph77001-us.bin"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        let dirs = bios_dirs(std::slice::from_ref(&t));
        assert_eq!(dirs, vec![t.join("PS2/BIOS")], "{dirs:?}");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn preparing_a_portable_pcsx2_points_it_to_the_bios_on_the_drive() {
        let t = std::env::temp_dir().join(format!("aurora-ps2prep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("emu")).unwrap();
        std::fs::create_dir_all(t.join("disk/PS2/BIOS")).unwrap();
        std::fs::create_dir_all(t.join("emu/inis")).unwrap();
        std::fs::write(t.join("emu/inis/PCSX2.ini"), b"[UI]\nSetupWizardIncomplete = true\n").unwrap(); // existe: o Aurora usa este e nunca o do Documentos
        std::fs::write(t.join("emu/portable.ini"), b"").unwrap();
        std::fs::write(t.join("emu/pcsx2-qt.exe"), b"x").unwrap();
        std::fs::write(t.join("disk/PS2/BIOS/scph77001-us.bin"), vec![0u8; 4 * 1024 * 1024]).unwrap();
        assert!(prepare(&t.join("emu/pcsx2-qt.exe"), &[t.join("disk")]));
        let ini = std::fs::read_to_string(t.join("emu/inis/PCSX2.ini")).unwrap();
        assert!(
            ini.contains("scph77001-us.bin") && ini.contains("PS2") && ini.contains("SetupWizardIncomplete = false"),
            "{ini}"
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn the_keyboard_only_player_one_is_bound_to_the_xbox_controller() {
        let ini = "[Pad1]\nType = DualShock2\nUp = Keyboard/Up\nCross = Keyboard/K\n\n[InputSources]\nSDL = false\n";
        let out = bind_pad(ini).unwrap();
        assert!(
            out.contains("Up = SDL-0/DPadUp")
                && out.contains("Cross = SDL-0/A")
                && out.contains("R2 = SDL-0/+RightTrigger"),
            "{out}"
        );
        assert!(
            out.contains("SDL = true") && out.contains("Up = Keyboard/Up") && out.contains("Cross = Keyboard/K"),
            "{out}"
        );
        assert!(bind_pad(&out).is_none(), "aplicar de novo não muda nada");
        let user = bind_pad("[Pad1]\nUp = SDL-1/DPadUp\n").expect("ganha o teclado");
        assert!(
            user.contains("Up = SDL-1/DPadUp") && !user.contains("SDL-0/") && user.contains("Up = Keyboard/Up"),
            "o controle do usuário fica como está: {user}"
        );
        assert!(bind_pad(&user).is_none());
        assert!(bind_pad("").is_some(), "ini novo, sem [Pad1]: também recebe o controle");
    }

    /// Gramática de um mapeamento do PCSX2 (conferida no emulog do PCSX2 2.8.2, que recusa o resto com
    /// "Invalid binding"): `Keyboard/Tecla` ou `SDL-n/Nome`, com o sinal do eixo DEPOIS da barra.
    fn valid_binding(v: &str) -> bool {
        let Some((dev, name)) = v.trim().split_once('/') else {
            return false;
        };
        let dev_ok = dev == "Keyboard"
            || dev
                .strip_prefix("SDL-")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let name = name.strip_prefix(['+', '-']).unwrap_or(name);
        dev_ok && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric())
    }

    #[test]
    fn every_pad_binding_aurora_writes_is_valid_for_pcsx2() {
        for (k, v) in PAD.iter().filter(|(k, _)| *k != "Type") {
            assert!(
                valid_binding(v),
                "{k} = {v}: o PCSX2 recusaria ('Invalid binding') e o botão ficaria morto"
            );
        }
        assert!(
            !valid_binding("+SDL-0/LeftTrigger") && !valid_binding("-SDL-0/LeftY"),
            "sinal na frente é inválido"
        );
        assert!(valid_binding("SDL-0/+LeftTrigger") && valid_binding("SDL-0/-LeftY") && valid_binding("SDL-0/DPadUp"));
    }

    #[test]
    fn a_file_the_old_aurora_wrote_with_the_sign_in_front_is_repaired() {
        // o que estava de verdade no PCSX2.ini do usuário (1.4.23): botões certos, gatilhos e analógicos recusados
        let ini = "[Pad1]\nType = DualShock2\nUp = SDL-0/DPadUp\nCross = SDL-0/FaceSouth\nL2 = +SDL-0/LeftTrigger\n\
                   R2 = +SDL-0/RightTrigger\nLUp = -SDL-0/LeftY\nLRight = +SDL-0/LeftX\nRLeft = -SDL-0/RightX\n\n[Pad2]\nType = None\n";
        let out = bind_pad(ini).expect("tem de consertar mesmo com o controle já mapeado");
        for ok in [
            "L2 = SDL-0/+LeftTrigger",
            "R2 = SDL-0/+RightTrigger",
            "LUp = SDL-0/-LeftY",
            "LRight = SDL-0/+LeftX",
            "RLeft = SDL-0/-RightX",
        ] {
            assert!(out.contains(ok), "faltou {ok}\n{out}");
        }
        assert!(
            out.contains("Cross = SDL-0/FaceSouth") && out.contains("Up = SDL-0/DPadUp"),
            "o resto fica como está\n{out}"
        );
        for l in out.lines().filter(|l| l.contains("SDL-")) {
            assert!(valid_binding(l.split_once('=').unwrap().1), "{l}");
        }
        assert!(bind_pad(&out).is_none(), "depois de consertado, nada mais muda");
    }

    #[test]
    fn an_empty_or_missing_file_also_gets_configured() {
        let out = configure("", None);
        assert!(out.contains("[UI]") && out.contains("SetupWizardIncomplete = false"));
        assert!(
            out.contains("SettingsVersion = 1"),
            "sem isto o PCSX2 descarta o arquivo e abre o assistente\n{out}"
        );
        assert!(out.contains("SaveStateToSlot = Keyboard/F1"), "{out}");
        let kept = configure("[UI]\nSettingsVersion = 2\n", None);
        assert!(
            kept.contains("SettingsVersion = 2") && !kept.contains("SettingsVersion = 1"),
            "{kept}"
        );
        assert!(
            !kept.contains("[Hotkeys]"),
            "quem já tem arquivo não ganha atalhos novos\n{kept}"
        );
    }

    #[test]
    fn without_a_bios_pcsx2_is_not_ready_until_the_user_gives_one() {
        let t = std::env::temp_dir().join(format!("aurora-ps2nobios-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("emu")).unwrap();
        std::fs::create_dir_all(t.join("disk")).unwrap();
        std::fs::write(t.join("emu/portable.ini"), b"").unwrap();
        std::fs::write(t.join("emu/pcsx2-qt.exe"), b"x").unwrap();
        let (exe, roms) = (t.join("emu/pcsx2-qt.exe"), [t.join("disk")]);
        assert!(!prepare(&exe, &roms));
        std::fs::write(t.join("pequeno.bin"), vec![0u8; 512 * 1024]).unwrap();
        assert!(!looks_like_bios(&t.join("pequeno.bin")), "BIOS de PS1 não serve");
        let mine = t.join("minha.bin");
        std::fs::write(&mine, vec![0u8; 4 * 1024 * 1024]).unwrap();
        import_bios(&exe, &mine).unwrap();
        assert!(mine.is_file(), "o original continua onde estava");
        assert!(prepare(&exe, &roms));
        let ini = std::fs::read_to_string(t.join("emu/inis/PCSX2.ini")).unwrap();
        assert!(ini.contains("BIOS = minha.bin"), "{ini}");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn it_finds_the_us_bios_next_to_the_games() {
        let t = std::env::temp_dir().join(format!("aurora-ps2bios-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("BIOS")).unwrap();
        std::fs::create_dir_all(t.join("games")).unwrap();
        for n in ["scph10000-jp.bin", "scph77001-us.bin"] {
            std::fs::write(t.join("BIOS").join(n), vec![0u8; 4 * 1024 * 1024]).unwrap();
        }
        std::fs::write(t.join("BIOS").join("scph77001-us.nvm"), b"x").unwrap();
        let dirs = bios_dirs(&[t.join("games")]);
        assert_eq!(dirs[0], t.join("BIOS"));
        let f = find_bios(&dirs[0]).unwrap();
        assert!(f.ends_with("scph77001-us.bin"), "{f:?}");
        let _ = std::fs::remove_dir_all(&t);
    }
}
