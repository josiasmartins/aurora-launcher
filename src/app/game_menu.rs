//! Menu do jogo (X) e menu em jogo (SELECT+START).
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum MI {
    Play,
    Details,
    Fav,
    GfxMode,
    GfxUltra,
    GfxScale,
    GfxBackend,
    GfxVsync,
    System,
    Cover,
    Hide,
    Cloud,
    CloudUp,
    CloudDown,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PI {
    Resume,
    Kill,
    Backup,
}

impl App {
    // ---------------- menu do jogo ----------------
    pub(crate) fn open_game_menu(&mut self) {
        if let Some(i) = self.selected() {
            self.menu_game = i;
            self.menu_sel = 0;
            self.screen = Screen::GameMenu;
        }
    }

    pub(crate) fn menu_items(&self) -> Vec<(MI, String, String)> {
        let g = &self.games[self.menu_game];
        let mut v = vec![
            (MI::Play, "Jogar".to_string(), String::new()),
            (MI::Details, "Detalhes do jogo".into(), "Sinopse, gênero, ano".into()),
            (
                MI::Fav,
                "Favorito".into(),
                if g.favorite { "Sim".into() } else { "Não".into() },
            ),
        ];
        match g.gfx {
            None => v.push((
                MI::GfxMode,
                "Gráficos deste jogo".into(),
                "Usar o global (Configurações)".to_string(),
            )),
            Some(x) => {
                v.push((MI::GfxMode, "Gráficos deste jogo".into(), "Personalizado".into()));
                v.push((MI::GfxUltra, "   Modo ultra desempenho".into(), x.ultra_label().into()));
                v.push((MI::GfxScale, "   Resolução".into(), x.scale_label()));
                v.push((MI::GfxBackend, "   Renderizador".into(), x.backend_label().into()));
                v.push((MI::GfxVsync, "   VSync".into(), x.vsync_label().into()));
            }
        }
        v.push((
            MI::Cloud,
            "Sincronizar saves na nuvem (automático)".into(),
            if g.cloud_on() {
                "Ligado".into()
            } else {
                "Desligado".into()
            },
        ));
        if g.cloud_on() {
            v.push((MI::CloudUp, "   Enviar saves agora".into(), String::new()));
            v.push((MI::CloudDown, "   Baixar saves da nuvem".into(), String::new()));
        }
        v.push((
            MI::System,
            "Sistema (corrigir se estiver errado)".into(),
            g.sys().name.into(),
        ));
        v.push((MI::Cover, "Buscar a capa novamente".into(), String::new()));
        v.push((MI::Hide, "Ocultar da biblioteca".into(), String::new()));
        v.push((MI::Close, "Voltar".into(), String::new()));
        v
    }

    pub(crate) fn apply_menu(&mut self, ctx: &Context, a: Act) {
        let items = self.menu_items();
        let n = items.len();
        let d = match a {
            Act::Left => -1,
            Act::Right | Act::Accept => 1,
            _ => 0,
        };
        match a {
            Act::Up => self.menu_sel = (self.menu_sel + n - 1) % n,
            Act::Down => self.menu_sel = (self.menu_sel + 1) % n,
            Act::Back | Act::Menu | Act::Settings => self.screen = Screen::Home,
            Act::Left | Act::Right | Act::Accept => {
                let gi = self.menu_game;
                let Some((item, _, _)) = items.get(self.menu_sel).cloned() else {
                    return;
                };
                let glob = self.cfg.gfx_global;
                match item {
                    MI::Play => {
                        self.screen = Screen::Home;
                        self.launch(ctx, gi);
                    }
                    MI::Details => self.open_details(ctx, gi),
                    MI::Fav => {
                        let id = self.games[gi].id.clone();
                        self.games[gi].favorite = !self.games[gi].favorite;
                        library::save(&self.games);
                        self.rebuild_view(Some(id));
                    }
                    MI::GfxMode => {
                        self.games[gi].gfx = if self.games[gi].gfx.is_some() { None } else { Some(glob) };
                        library::save(&self.games);
                    }
                    MI::GfxUltra | MI::GfxScale | MI::GfxBackend | MI::GfxVsync => {
                        if let Some(x) = self.games[gi].gfx.as_mut() {
                            match item {
                                MI::GfxUltra => x.ultra = !x.ultra,
                                MI::GfxScale => x.cycle_scale(d),
                                MI::GfxBackend => x.cycle_backend(d),
                                _ => x.cycle_vsync(d),
                            }
                        }
                        library::save(&self.games);
                    }
                    MI::Cloud => {
                        self.games[gi].cloud_off = !self.games[gi].cloud_off;
                        library::save(&self.games);
                        if self.games[gi].cloud_on() {
                            if self.cloud_target().is_some() {
                                self.toast("Saves deste jogo serão salvos na nuvem");
                            } else {
                                self.toast("Nenhuma pasta de nuvem encontrada: Configurações → Pasta da nuvem");
                            }
                        } else {
                            self.toast("Este jogo não usa mais a nuvem");
                        }
                    }
                    MI::CloudUp | MI::CloudDown => match self.emu_for(gi) {
                        Some((e, p)) => {
                            let gr = self.game_ref(gi);
                            self.cloud_job(item == MI::CloudDown, vec![(e, p, gr)], true);
                        }
                        None => self.toast("Emulador deste jogo não encontrado."),
                    },
                    MI::System => {
                        let list = systems::SYSTEMS;
                        let cur = list.iter().position(|s| s.id == self.games[gi].system).unwrap_or(0) as i32;
                        let next = (cur + if d == 0 { 1 } else { d }).rem_euclid(list.len() as i32) as usize;
                        let id = self.games[gi].id.clone();
                        self.games[gi].system = list[next].id.to_string();
                        self.games[gi].sys_locked = true;
                        library::save(&self.games);
                        self.refetch_cover(gi);
                        self.rebuild_tabs();
                        self.rebuild_view(Some(id));
                    }
                    MI::Cover => {
                        self.refetch_cover(gi);
                        self.toast("Buscando a capa novamente…");
                    }
                    MI::Hide => {
                        self.games[gi].hidden = true;
                        library::save(&self.games);
                        self.rebuild_tabs();
                        self.rebuild_view(None);
                        self.screen = Screen::Home;
                        self.toast("Jogo ocultado (restaure em Configurações)");
                    }
                    MI::Close => self.screen = Screen::Home,
                }
            }
            _ => {}
        }
    }

    pub(crate) fn refetch_cover(&mut self, gi: usize) {
        let id = self.games[gi].id.clone();
        let _ = std::fs::remove_file(paths::cover_file(&id));
        self.ready.remove(&id);
        self.failed.remove(&id);
        self.textures.remove(&id);
        self.tex_pending.remove(&id);
        if self.queued.insert(id) {
            self.downloader.enqueue(Job::from_game(&self.games[gi]));
        }
    }

    pub(crate) fn draw_menu(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        let items = self.menu_items();
        let rows: Vec<(String, String, bool)> = items.iter().map(|(_, l, v)| (l.clone(), v.clone(), false)).collect();
        let g = &self.games[self.menu_game];
        let title = g.title.clone();
        let sub = format!("{}  ·  ←/→ altera valores  ·  A seleciona  ·  B volta", g.sys().name);
        if let Some(i) = self.draw_list(ui, p, rect, u, accent, &title, &sub, &rows, self.menu_sel) {
            self.menu_sel = i;
            self.apply_menu(ui.ctx(), Act::Accept);
        }
    }

    // ---------------- menu em jogo ----------------
    pub(crate) fn pause_items(&self) -> Vec<(PI, String, String)> {
        let mut v = vec![
            (PI::Resume, "Voltar ao jogo".to_string(), String::new()),
            (PI::Kill, "Fechar o jogo e voltar ao Aurora".into(), String::new()),
        ];
        if self.cloud_target().is_some() {
            v.push((
                PI::Backup,
                "Fazer backup dos saves na nuvem agora".into(),
                String::new(),
            ));
        }
        v
    }

    pub(crate) fn apply_pause(&mut self, a: Act) {
        if self.pause_at.elapsed() < Duration::from_millis(700) {
            return;
        }
        let items = self.pause_items();
        let n = items.len();
        match a {
            Act::Up => self.pause_sel = (self.pause_sel + n - 1) % n,
            Act::Down => self.pause_sel = (self.pause_sel + 1) % n,
            Act::Back => self.resume_game(),
            Act::Accept => match items[self.pause_sel.min(n - 1)].0 {
                PI::Resume => self.resume_game(),
                PI::Kill => {
                    if let Some(r) = &self.running {
                        winutil::kill_tree(r.pid);
                    }
                    self.toast("Fechando o jogo…");
                }
                PI::Backup => {
                    if let Some(r) = &self.running {
                        if self.games.get(r.game).is_some() {
                            let e = vec![(r.emu.to_string(), r.exe.clone(), self.game_ref(r.game))];
                            self.cloud_job(false, e, true);
                        }
                    }
                }
            },
            _ => {}
        }
    }

    pub(crate) fn resume_game(&mut self) {
        self.screen = Screen::Home;
        winutil::release_topmost();
        winutil::minimize();
    }

    pub(crate) fn draw_pause(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        let items = self.pause_items();
        let rows: Vec<(String, String, bool)> = items.iter().map(|(_, l, v)| (l.clone(), v.clone(), false)).collect();
        let title = self
            .running
            .as_ref()
            .map(|r| self.games[r.game].title.clone())
            .unwrap_or_default();
        if let Some(i) = self.draw_list(
            ui,
            p,
            rect,
            u,
            accent,
            &title,
            "Menu em jogo  ·  A seleciona  ·  B volta ao jogo",
            &rows,
            self.pause_sel,
        ) {
            self.pause_sel = i;
            self.pause_at = Instant::now() - Duration::from_secs(5);
            self.apply_pause(Act::Accept);
        }
    }
}
