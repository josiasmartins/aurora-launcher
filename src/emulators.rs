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
    /// Argumentos; {rom} e {core} são substituídos. `{fs}` marca args só de tela cheia.
    pub args: &'static [&'static str],
    pub fs_args: &'static [&'static str],
}

pub static EMUS: &[Emu] = &[
    Emu {
        id: "ryujinx",
        name: "Ryujinx",
        prefixes: &["ryujinx"],
        args: &["{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "eden",
        name: "Eden",
        prefixes: &["eden"],
        args: &["-g", "{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "yuzu",
        name: "Yuzu",
        prefixes: &["yuzu"],
        args: &["-g", "{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "suyu",
        name: "Suyu",
        prefixes: &["suyu"],
        args: &["-g", "{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "citron",
        name: "Citron",
        prefixes: &["citron"],
        args: &["-g", "{rom}"],
        fs_args: &["-f"],
    },
    Emu {
        id: "sudachi",
        name: "Sudachi",
        prefixes: &["sudachi"],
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
        id: "flycast",
        name: "Flycast",
        prefixes: &["flycast"],
        args: &["{rom}"],
        fs_args: &[],
    },
    Emu {
        id: "retroarch",
        name: "RetroArch",
        prefixes: &["retroarch"],
        args: &["{fs}", "-L", "{core}", "{rom}"],
        fs_args: &["-f"],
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
            if !found.contains_key(emu.id) && exe_matches(emu, &name) {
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
pub fn build_command(exe: &Path, emu: &Emu, sys: &System, rom_arg: &Path, fullscreen: bool) -> Result<Command, String> {
    let mut core_path = String::new();
    if emu.id == "retroarch" {
        let dir = exe.parent().unwrap_or(Path::new(".")).join("cores");
        let core = sys
            .cores
            .iter()
            .map(|c| dir.join(format!("{c}_libretro.dll")))
            .find(|p| p.exists())
            .ok_or_else(|| format!("Nenhum core do RetroArch para {} em {}", sys.name, dir.display()))?;
        core_path = core.to_string_lossy().to_string();
    }
    let mut cmd = Command::new(exe);
    if emu.id == "vita3k" {
        cmd.args(crate::vita::launch_args(exe, rom_arg, fullscreen));
    }
    for a in emu.args {
        match *a {
            "{rom}" => {
                cmd.arg(rom_arg);
            }
            "{core}" => {
                cmd.arg(&core_path);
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
    Ok(cmd)
}
