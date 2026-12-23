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
    /// Painel de FPS, CPU, GPU e memória por cima do jogo.
    pub show_stats: bool,
    /// Capas dos jogos desenhadas como caixas em 3D.
    pub cover_3d: bool,
    /// Música do jogo (PSP, PS3 e 3DS) tocando enquanto ele está selecionado.
    pub game_music: bool,
    pub window_fullscreen: bool,
    /// Ajusta a janela do jogo em tela cheia para não piscar em alguns notebooks.
    pub steady_games: bool,
    pub first_run_done: bool,
    pub gfx_global: crate::gfx::Gfx,
    pub gfx_saved: crate::gfx::Saved,
    pub cloud_dir: Option<PathBuf>,
    pub cloud_auto: bool,
    /// Perfis criados no Aurora (nomes).
    pub players: Vec<String>,
    /// Perfil escolhido por controle (posição 0 = jogador 1); vazio = nenhum.
    pub slot_player: Vec<String>,
    /// Já pedimos a criação do usuário na primeira abertura.
    pub account_asked: bool,
    /// "Como usar o Aurora" já foi visto.
    pub tour_done: bool,
    /// Versão instalada/conhecida por emulador, para os avisos de atualização.
    pub known_versions: HashMap<String, String>,
    /// Perfis do Xenia já criados (nome -> XUID).
    pub xenia_profiles: HashMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            rom_dirs: vec![],
            emu_found: HashMap::new(),
            emu_manual: HashMap::new(),
            fullscreen_games: true,
            show_stats: false,
            cover_3d: false,
            game_music: false,
            window_fullscreen: true,
            steady_games: true,
            first_run_done: false,
            gfx_global: Default::default(),
            gfx_saved: HashMap::new(),
            cloud_dir: None,
            cloud_auto: true,
            players: vec![],
            slot_player: vec![],
            account_asked: false,
            tour_done: false,
            known_versions: HashMap::new(),
            xenia_profiles: HashMap::new(),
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
    pub fn player(&self, slot: usize) -> Option<&str> {
        self.slot_player.get(slot).map(String::as_str).filter(|n| !n.is_empty())
    }
    pub fn set_player(&mut self, slot: usize, name: &str) {
        if self.slot_player.len() < crate::controllers::MAX {
            self.slot_player.resize(crate::controllers::MAX, String::new());
        }
        // o mesmo perfil não pode estar em dois controles
        for n in self.slot_player.iter_mut() {
            if !name.is_empty() && n == name {
                n.clear();
            }
        }
        self.slot_player[slot] = name.to_string();
        if !name.is_empty() && !self.players.iter().any(|p| p == name) {
            self.players.push(name.to_string());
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
