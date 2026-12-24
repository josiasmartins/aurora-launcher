use crate::systems::System;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

pub struct Emu {
    pub id: &'static str,
    pub name: &'static str,
    /// Prefixos (minúsculos) do nome do executável.
    pub prefixes: &'static [&'static str],
    /// Argumentos; {rom} é substituído. `{fs}` marca args só de tela cheia.
    pub args: &'static [&'static str],
    pub fs_args: &'static [&'static str],
}

pub static EMUS: &[Emu] = &[
    Emu {
        id: "kytyps5",
        name: "KytyPS5 (PS5, experimental)",
        prefixes: &["kyty_emulator"],
        // o launcher do projeto chama o emulador assim: --game <pasta do jogo>, com o tamanho da tela
        args: &["--screen-width", "1920", "--screen-height", "1080", "--game", "{rom}"],
        fs_args: &["--fullscreen"],
    },
    Emu {
        id: "eden",
        name: "Eden",
        prefixes: &["eden"],
        args: &["-g", "{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "shadps4",
        name: "shadPS4",
        prefixes: &["shadps4"],
        args: &["-g", "{rom}"],
        fs_args: &["-f", "true"],
    },
    Emu {
        id: "rpcs3",
        name: "RPCS3",
        prefixes: &["rpcs3"],
        args: &["--no-gui", "{rom}"],
        fs_args: &[],
    },
    Emu {
        id: "pcsx2",
        name: "PCSX2",
        prefixes: &["pcsx2"],
        args: &["-batch", "{fs}", "--", "{rom}"],
        fs_args: &["-fullscreen"],
    },
    Emu {
        id: "ppsspp",
        name: "PPSSPP",
        prefixes: &["ppsspp"],
        args: &["{rom}"],
        fs_args: &["--fullscreen"],
    },
    Emu {
        id: "xenia",
        name: "Xenia",
        prefixes: &["xenia"],
        args: &["{rom}"],
        fs_args: &["--fullscreen=true"],
    },
    Emu {
        id: "vita3k",
        name: "Vita3K",
        prefixes: &["vita3k"],
        args: &[],
        fs_args: &[],
    },
    Emu {
        id: "dolphin",
        name: "Dolphin",
        prefixes: &["dolphin"], // -C responde de antemão o que o Dolphin perguntaria numa janela
        args: &[
            "-C",
            "Dolphin.Analytics.PermissionAsked=True",
            "-C",
            "Dolphin.Analytics.Enabled=False",
            "-C",
            "Dolphin.Interface.ConfirmStop=False",
            "-C",
            "Dolphin.Interface.UsePanicHandlers=False",
            "-b",
            "-e",
            "{rom}",
        ],
        fs_args: &[
            "-C",
            "Dolphin.Display.Fullscreen=True",
            "-C",
            "Graphics.Settings.BorderlessFullscreen=True",
        ],
    },
    Emu {
        id: "duckstation",
        name: "DuckStation",
        prefixes: &["duckstation"],
        args: &["-batch", "{fs}", "--", "{rom}"],
        fs_args: &["-fullscreen"],
    },
    Emu {
        id: "azahar",
        name: "Azahar (3DS)",
        prefixes: &["azahar", "lime3ds", "citra"],
        args: &["{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "melonds",
        name: "melonDS",
        prefixes: &["melonds"],
        args: &["{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "mgba",
        name: "mGBA",
        prefixes: &["mgba"],
        args: &["{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "mesen",
        name: "Mesen (NES)",
        prefixes: &["mesen"],
        args: &["{rom}"],
        fs_args: &["--fullscreen"],
    },
    Emu {
        id: "bsnes",
        name: "bsnes (Super Nintendo)",
        prefixes: &["bsnes"],
        args: &["{rom}"],
        fs_args: &["--fullscreen"],
    },
    Emu {
        id: "project64",
        name: "Project64 (Nintendo 64)",
        prefixes: &["project64"],
        args: &["{rom}"],
        // a tela cheia é uma opção do arquivo dele (project64.rs); na linha de comando o jogo tem de ser o último
        fs_args: &[],
    },
    Emu {
        id: "blastem",
        name: "BlastEm (Mega Drive)",
        prefixes: &["blastem"],
        args: &["{rom}"],
        // -f alterna a tela cheia (o Aurora deixa "fullscreen off" no arquivo de configuração)
        fs_args: &["-f"],
    },
    Emu {
        id: "flycast",
        name: "Flycast",
        prefixes: &["flycast"],
        args: &["{rom}"],
        fs_args: &[],
    },
];

pub fn by_id(id: &str) -> Option<&'static Emu> {
    EMUS.iter().find(|e| e.id == id)
}

const BAD_WORDS: &[&str] = &[
    "unins",
    "crash",
    "updater",
    "update",
    "tool",
    "headless",
    "helper",
    "cmd",
    "setup",
    "installer",
    "vc_redist",
];
const SKIP_DIRS: &[&str] = &[
    "windows",
    "$recycle.bin",
    "system volume information",
    "winsxs",
    "system32",
    "windowsapps",
    "programdata",
    "steamapps",
    "node_modules",
    ".git",
    "dev_hdd0",
    "dev_flash",
    "dev_flash2",
    "dev_hdd1",
    "shaders",
    "cache",
    "savestates",
    "screenshots",
    "sdmc",
    "nand",
    "dump",
    "textures",
    "memcards",
    "covers",
    "packages",
    "temp",
    "microsoft",
];

/// Sem versão Linux oficial: usa o programa do Windows pelo Wine.
#[cfg(not(windows))]
pub(crate) const WINE_ONLY: [&str; 3] = ["dolphin", "bsnes", "project64"];

#[cfg(not(windows))]
pub(crate) fn exe_matches(emu: &Emu, fname: &str) -> bool {
    let l = fname.to_lowercase();
    // programa sem extensão (pacote do sistema) ou AppImage
    let program = l.ends_with(".appimage") || !l.contains('.') || (l.ends_with(".exe") && WINE_ONLY.contains(&emu.id));
    // "dolphin" sozinho é o gerenciador de arquivos do KDE; o emulador é "dolphin-emu"
    if emu.id == "dolphin" && l == "dolphin" {
        return false;
    }
    program && emu.prefixes.iter().any(|p| l.starts_with(p)) && !BAD_WORDS.iter().any(|b| l.contains(b))
}

#[cfg(windows)]
pub(crate) fn exe_matches(emu: &Emu, fname: &str) -> bool {
    let l = fname.to_lowercase();
    l.ends_with(".exe") && emu.prefixes.iter().any(|p| l.starts_with(p)) && !BAD_WORDS.iter().any(|b| l.contains(b))
}

fn walk(root: &Path, depth: usize, found: &mut HashMap<String, String>) {
    let it = WalkDir::new(root)
        .max_depth(depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_dir() && e.depth() > 0 {
                let n = e.file_name().to_string_lossy().to_lowercase();
                !SKIP_DIRS.contains(&n.as_str())
            } else {
                true
            }
        });
    for e in it.flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        for emu in EMUS {
            // no Linux o mesmo pacote traz a versão simples e a Qt: fica a Qt
            let better =
                cfg!(not(windows)) && name.ends_with("-qt") && found.get(emu.id).is_some_and(|p| !p.ends_with("-qt"));
            if (!found.contains_key(emu.id) || better) && exe_matches(emu, &name) {
                found.insert(emu.id.to_string(), e.path().to_string_lossy().to_string());
            }
        }
    }
}

/// Procura emuladores instalados em locais comuns (rodar fora da UI thread).
pub fn detect(extra: &[PathBuf]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for d in extra {
        walk(d, 5, &mut found);
    }
    let mut roots: Vec<(PathBuf, usize)> = vec![];
    #[cfg(not(windows))]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        roots.extend(std::env::split_paths(&path).map(|p| (p, 1)));
        roots.push((PathBuf::from("/usr/games"), 1));
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            roots.push((home.join("Applications"), 2));
        }
    }
    if let Some(u) = directories::UserDirs::new() {
        let home = u.home_dir().to_path_buf();
        for sub in [
            "Desktop",
            "Downloads",
            "Documents",
            "Emulators",
            "Emuladores",
            "Games",
            "Jogos",
            "AppData\\Local",
            "AppData\\Roaming",
        ] {
            roots.push((home.join(sub), 4));
        }
    }
    for pf in ["C:\\Program Files", "C:\\Program Files (x86)"] {
        roots.push((PathBuf::from(pf), 3));
    }
    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if root.exists() {
            roots.push((root, 4));
        }
    }
    for (r, d) in roots {
        if r.exists() {
            walk(&r, d, &mut found);
        }
    }
    found
}

/// Monta o comando para abrir `rom_arg` em `exe`.
pub fn build_command(
    exe: &Path,
    emu: &Emu,
    _sys: &System,
    rom_arg: &Path,
    fullscreen: bool,
) -> Result<Command, String> {
    let mut cmd = Command::new(exe);
    if emu.id == "vita3k" {
        cmd.args(crate::vita::launch_args(exe, rom_arg, fullscreen));
    }
    for a in emu.args {
        match *a {
            "{rom}" => {
                cmd.arg(rom_arg);
            }
            "{fs}" => {
                if fullscreen {
                    cmd.args(emu.fs_args);
                }
            }
            other => {
                cmd.arg(other);
            }
        }
    }
    // Emuladores sem {fs} no template recebem os argumentos de tela cheia no início.
    if fullscreen && !emu.args.contains(&"{fs}") && !emu.fs_args.is_empty() {
        let mut full = Command::new(exe);
        full.args(emu.fs_args);
        for a in cmd.get_args() {
            full.arg(a);
        }
        cmd = full;
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(not(windows))]
    if exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        let args: Vec<_> = cmd.get_args().map(|a| a.to_os_string()).collect();
        return crate::wine::command(exe, &args);
    }
    Ok(cmd)
}
