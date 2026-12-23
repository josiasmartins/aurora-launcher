//! Tabela de sistemas suportados (prioridade: Switch, PS4, PS3, PS2, PSP, Xbox 360).

pub struct System {
    pub id: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    /// Extensões de arquivo (minúsculas) reconhecidas.
    pub exts: &'static [&'static str],
    /// Nomes de pasta que indicam o sistema.
    pub aliases: &'static [&'static str],
    /// Nomes de pasta no repositório libretro-thumbnails.
    pub thumbs: &'static [&'static str],
    pub color: [u8; 3],
    /// Emuladores em ordem de preferência.
    pub emus: &'static [&'static str],
}

pub static SYSTEMS: &[System] = &[
    System {
        id: "switch",
        name: "Nintendo Switch",
        short: "SWITCH",
        exts: &["nsp", "xci", "nro"],
        aliases: &["switch", "nsw", "yuzu", "ryujinx", "eden"],
        thumbs: &["Nintendo - Nintendo Switch", "Nintendo - Switch"],
        color: [230, 40, 60],
        emus: &["eden"],
    },
    System {
        id: "ps5",
        name: "PlayStation 5",
        short: "PS5",
        exts: &[],
        aliases: &["ps5", "playstation 5", "playstation5", "kytyps5"],
        thumbs: &["Sony - PlayStation 5"],
        color: [235, 235, 245],
        emus: &["kytyps5"],
    },
    System {
        id: "ps4",
        name: "PlayStation 4",
        short: "PS4",
        exts: &[],
        aliases: &["ps4", "playstation 4", "playstation4", "shadps4"],
        thumbs: &["Sony - PlayStation 4"],
        color: [30, 110, 240],
        emus: &["shadps4"],
    },
    System {
        id: "ps3",
        name: "PlayStation 3",
        short: "PS3",
        exts: &["iso"],
        aliases: &["ps3", "playstation 3", "playstation3", "rpcs3"],
        thumbs: &["Sony - PlayStation 3"],
        color: [90, 100, 230],
        emus: &["rpcs3"],
    },
    System {
        id: "ps2",
        name: "PlayStation 2",
        short: "PS2",
        exts: &["iso", "chd", "cso", "zso"],
        aliases: &["ps2", "playstation 2", "playstation2", "pcsx2"],
        thumbs: &["Sony - PlayStation 2"],
        color: [50, 90, 200],
        emus: &["pcsx2"],
    },
    System {
        id: "psp",
        name: "PlayStation Portable",
        short: "PSP",
        exts: &["iso", "cso", "pbp"],
        aliases: &["psp", "playstation portable", "ppsspp"],
        thumbs: &["Sony - PlayStation Portable"],
        color: [40, 170, 230],
        emus: &["ppsspp"],
    },
    System {
        id: "psvita",
        name: "PlayStation Vita",
        short: "VITA",
        exts: &[],
        aliases: &["psvita", "ps vita", "vita", "vita3k"],
        thumbs: &["Sony - PlayStation Vita"],
        color: [30, 90, 180],
        emus: &["vita3k"],
    },
    System {
        id: "x360",
        name: "Xbox 360",
        short: "X360",
        exts: &["xex", "iso"],
        aliases: &["xbox 360", "xbox360", "x360", "xenia"],
        thumbs: &["Microsoft - Xbox 360"],
        color: [60, 200, 70],
        emus: &["xenia"],
    },
    System {
        id: "ps1",
        name: "PlayStation",
        short: "PS1",
        exts: &["cue", "chd"],
        aliases: &["ps1", "psx", "psone", "playstation 1", "duckstation"],
        thumbs: &["Sony - PlayStation"],
        color: [150, 150, 170],
        emus: &["duckstation"],
    },
    System {
        id: "gc",
        name: "GameCube",
        short: "GC",
        exts: &["gcm", "rvz", "gcz", "iso"],
        aliases: &["gc", "gamecube", "ngc", "dolphin"],
        thumbs: &["Nintendo - GameCube"],
        color: [120, 90, 220],
        emus: &["dolphin"],
    },
    System {
        id: "wii",
        name: "Wii",
        short: "WII",
        exts: &["wbfs", "rvz", "wad", "iso"],
        aliases: &["wii"],
        thumbs: &["Nintendo - Wii"],
        color: [90, 190, 230],
        emus: &["dolphin"],
    },
    System {
        id: "3ds",
        name: "Nintendo 3DS",
        short: "3DS",
        exts: &["3ds", "cci", "cxi"],
        aliases: &["3ds", "citra", "azahar", "lime3ds"],
        thumbs: &["Nintendo - Nintendo 3DS"],
        color: [220, 60, 70],
        emus: &["azahar"],
    },
    System {
        id: "nds",
        name: "Nintendo DS",
        short: "NDS",
        exts: &["nds"],
        aliases: &["nds", "nintendo ds", "melonds"],
        thumbs: &["Nintendo - Nintendo DS"],
        color: [170, 170, 190],
        emus: &["melonds"],
    },
    System {
        id: "gba",
        name: "Game Boy Advance",
        short: "GBA",
        exts: &["gba"],
        aliases: &["gba", "game boy advance", "gameboy advance"],
        thumbs: &["Nintendo - Game Boy Advance"],
        color: [130, 90, 200],
        emus: &["mgba"],
    },
    System {
        id: "nes",
        name: "Nintendinho (NES)",
        short: "NES",
        exts: &["nes", "unf", "unif", "fds"],
        aliases: &[
            "nes",
            "famicom",
            "nintendinho",
            "nintendo entertainment system",
            "mesen",
        ],
        thumbs: &["Nintendo - Nintendo Entertainment System"],
        color: [210, 60, 50],
        emus: &["mesen"],
    },
    System {
        id: "snes",
        name: "Super Nintendo",
        short: "SNES",
        exts: &["sfc", "smc", "swc", "fig"],
        aliases: &["snes", "super nintendo", "super famicom", "super nes", "sfc", "bsnes"],
        thumbs: &["Nintendo - Super Nintendo Entertainment System"],
        color: [150, 90, 220],
        emus: &["bsnes"],
    },
    System {
        id: "n64",
        name: "Nintendo 64",
        short: "N64",
        exts: &["z64", "n64", "v64"],
        aliases: &["n64", "nintendo 64", "nintendo64", "project64"],
        thumbs: &["Nintendo - Nintendo 64"],
        color: [0, 150, 90],
        emus: &["project64"],
    },
    System {
        id: "megadrive",
        name: "Mega Drive",
        short: "MD",
        exts: &["md", "gen", "smd", "32x"],
        aliases: &["mega drive", "megadrive", "genesis", "sega genesis", "md", "blastem"],
        thumbs: &["Sega - Mega Drive - Genesis"],
        color: [30, 110, 230],
        emus: &["blastem"],
    },
    System {
        id: "dc",
        name: "Dreamcast",
        short: "DC",
        exts: &["gdi", "cdi"],
        aliases: &["dreamcast", "dc", "flycast"],
        thumbs: &["Sega - Dreamcast"],
        color: [240, 140, 40],
        emus: &["flycast"],
    },
];

pub fn by_id(id: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|s| s.id == id)
}

/// Sistemas que aceitam a extensão.
pub fn candidates(ext: &str) -> Vec<&'static System> {
    SYSTEMS.iter().filter(|s| s.exts.contains(&ext)).collect()
}

/// Descobre o sistema pelas pastas do caminho (mais interna primeiro).
pub fn hint_from_path(path: &std::path::Path) -> Option<&'static System> {
    let comps: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    for comp in comps.iter().rev().skip(1) {
        for s in SYSTEMS {
            for a in s.aliases {
                let hit = if a.len() <= 3 {
                    comp == a
                } else {
                    comp == a || comp.contains(a)
                };
                if hit {
                    return Some(s);
                }
            }
        }
    }
    None
}

impl PartialEq for System {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
