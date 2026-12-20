use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub rom_dirs: Vec<PathBuf>,
    /// Emuladores detectados automaticamente (id -> exe).
    pub emu_found: HashMap<String, String>,
    /// Emuladores escolhidos manualmente (id -> exe).
    pub emu_manual: HashMap<String, String>,
    pub fullscreen_games: bool,
    pub window_fullscreen: bool,
    pub first_run_done: bool,
    pub gfx_global: crate::gfx::Gfx,
    pub gfx_saved: crate::gfx::Saved,
    pub cloud_dir: Option<PathBuf>,
    pub cloud_auto: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            rom_dirs: vec![],
            emu_found: HashMap::new(),
            emu_manual: HashMap::new(),
            fullscreen_games: true,
            window_fullscreen: false,
            first_run_done: false,
            gfx_global: Default::default(),
            gfx_saved: HashMap::new(),
            cloud_dir: None,
            cloud_auto: true,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(crate::paths::config_file())
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = toml::to_string_pretty(self) {
            let _ = std::fs::write(crate::paths::config_file(), s);
        }
    }
    /// Caminho do emulador (manual tem prioridade) se existir em disco.
    pub fn emu_path(&self, id: &str) -> Option<PathBuf> {
        for m in [&self.emu_manual, &self.emu_found] {
            if let Some(p) = m.get(id) {
                let p = PathBuf::from(p);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    }
}
