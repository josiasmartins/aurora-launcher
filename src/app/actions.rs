//! O que cada botão faz em cada tela, e os itens da Configuração.
use super::*;

impl App {
    pub(crate) fn gather_acts(&mut self, ctx: &Context) -> Vec<Act> {
        let mut acts = vec![];
        if self.running.is_some() && self.screen != Screen::Pause {
            self.pad.drain();
            return acts;
        }
        if self.running.is_some() {
            // esvazia a fila do gilrs: botões apertados no jogo não podem vazar para o Aurora depois
            self.pad.poll(&mut Vec::new());
            self.pad.poll_xinput(&mut acts);
        } else {
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
            self.pad.poll_menu(&mut acts, focused);
        }
        if self.quiet_until.is_some_and(|t| Instant::now() < t) {
            acts.clear();
        }
        let mut typed = String::new();
        let mut f11 = false;
        // com roteiro (testes) o teclado de verdade não interfere, como o controle
        let scripted = std::env::var_os("AURORA_SCRIPT").is_some();
        ctx.input(|i| {
            if scripted {
                return;
            }
            let m = i.modifiers;
            for (k, a) in [
                (Key::ArrowUp, Act::Up),
                (Key::ArrowDown, Act::Down),
                (Key::ArrowLeft, Act::Left),
                (Key::ArrowRight, Act::Right),
                (Key::Enter, Act::Accept),
                (Key::Escape, Act::Back),
                (Key::F2, Act::Fav),
                (Key::F1, Act::Settings),
                (Key::PageUp, Act::PageUp),
                (Key::PageDown, Act::PageDown),
                (Key::F3, Act::Letter),
                (Key::F4, Act::Menu),
                (Key::F5, Act::Search),
            ] {
                if i.key_pressed(k) {
                    acts.push(a);
                }
            }
            if i.key_pressed(Key::Tab) {
                acts.push(if m.shift { Act::TabPrev } else { Act::TabNext });
            }
            for e in &i.events {
                if let Event::Text(t) = e {
                    typed.push_str(t);
                }
            }
            if i.key_pressed(Key::Backspace) {
                typed.push('\u{8}');
            }
            f11 = i.key_pressed(Key::F11);
        });
        if f11 {
            self.cfg.window_fullscreen = !self.cfg.window_fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.cfg.window_fullscreen));
            self.cfg.save();
        }
        // teclado físico também digita no teclado da tela
        if self.screen == Screen::Osk && !typed.is_empty() {
            for c in typed.chars() {
                if c == '\u{8}' {
                    self.search.pop();
                } else if !c.is_control() && !(c == ' ' && self.search.is_empty()) {
                    self.search.push(c);
                }
            }
            self.rebuild_view(None);
        }
        if self.screen == Screen::Home && self.running.is_none() && !typed.is_empty() {
            let mut changed = false;
            for c in typed.chars() {
                if c == '\u{8}' {
                    changed |= self.search.pop().is_some();
                } else if !c.is_control() && !(c == ' ' && self.search.is_empty()) {
                    self.search.push(c);
                    changed = true;
                }
            }
            if changed {
                self.rebuild_view(None);
            }
        }
        acts
    }

    pub(crate) fn apply(&mut self, ctx: &Context, a: Act) {
        match self.screen {
            Screen::Home => self.apply_home(ctx, a),
            Screen::Settings => self.apply_settings(ctx, a),
            Screen::Store => self.apply_store(ctx, a),
            Screen::Update => self.apply_update(ctx, a),
            Screen::Runtime => self.apply_runtime(ctx, a),
            Screen::Browser => self.apply_browser(ctx, a),
            Screen::Osk => self.apply_osk(a),
            Screen::GameMenu => self.apply_menu(ctx, a),
            Screen::Details => self.apply_details(ctx, a),
            Screen::Pause => self.apply_pause(a),
        }
    }

    pub(crate) fn apply_home(&mut self, ctx: &Context, a: Act) {
        let n = self.view.len();
        if self.updates.is_empty() {
            self.focus_upd = false;
        }
        if self.focus_upd {
            // foco no botão de atualização: A abre, ▼ volta para as abas, B sai do botão
            match a {
                Act::Accept => self.open_pill_update(ctx),
                Act::Down => {
                    self.focus_upd = false;
                    self.focus_tabs = true;
                }
                Act::Back | Act::Up => self.focus_upd = false,
                Act::Settings => {
                    self.screen = Screen::Settings;
                    self.set_sel = 0;
                }
                _ => {}
            }
            return;
        }
        match a {
            Act::Left => {
                if self.focus_tabs {
                    self.change_tab(-1)
                } else {
                    self.sel = self.sel.saturating_sub(1)
                }
            }
            Act::Right => {
                if self.focus_tabs {
                    self.change_tab(1)
                } else if self.sel + 1 < n {
                    self.sel += 1
                }
            }
            Act::Up => {
                if self.focus_tabs && !self.updates.is_empty() {
                    self.focus_tabs = false;
                    self.focus_upd = true; // ▲ ▲ chega no botão de atualização
                } else {
                    self.focus_tabs = true;
                }
            }
            Act::Down => self.focus_tabs = false,
            Act::PageUp => self.sel = self.sel.saturating_sub(8),
            Act::PageDown => self.sel = (self.sel + 8).min(n.saturating_sub(1)),
            Act::TabPrev => self.change_tab(-1),
            Act::TabNext => self.change_tab(1),
            Act::Letter => self.jump_letter(),
            Act::Menu => self.open_game_menu(),
            Act::Search => self.open_osk(),
            Act::Fav => self.toggle_fav(),
            Act::Settings => {
                self.screen = Screen::Settings;
                self.set_sel = 0;
            }
            Act::Accept => {
                if self.focus_tabs {
                    self.focus_tabs = false;
                } else if let Some(i) = self.selected() {
                    self.launch(ctx, i);
                } else if self.games.is_empty() {
                    self.add_folder(ctx);
                }
            }
            Act::Back => {
                if !self.search.is_empty() {
                    self.search.clear();
                    self.rebuild_view(None);
                } else if self.focus_tabs {
                    self.focus_tabs = false;
                } else {
                    self.sel = 0;
                }
            }
        }
    }

    pub(crate) fn items(&self) -> Vec<(Item, String, String)> {
        let on = |b: bool| {
            if b {
                "Ligado".to_string()
            } else {
                "Desligado".to_string()
            }
        };
        let gl = &self.cfg.gfx_global;
        let mut v = vec![];
        for (i, u) in self.updates.iter().enumerate() {
            let how = if u.id == crate::updates::APP_ID {
                "A = ver as novidades e atualizar"
            } else if u.managed {
                "A = atualizar na Loja"
            } else {
                "atualize pelo emulador  •  A = dispensar"
            };
            v.push((
                Item::Update(i),
                format!("★ Nova versão: {} {}", u.name, u.tag),
                how.to_string(),
            ));
        }
        v.push((
            Item::Store,
            "Loja de emuladores".to_string(),
            "Baixar e instalar com um botão".to_string(),
        ));
        v.push((
            Item::Detect,
            "Detectar emuladores".into(),
            if self.detect_rx.is_some() {
                "Procurando…".into()
            } else {
                "Procura nos discos".into()
            },
        ));
        let pads = &self.pad.pads;
        for i in 0..crate::controllers::MAX {
            let connected = pads.get(i);
            if i > 0 && connected.is_none() && self.cfg.player(i).is_none() {
                continue;
            }
            let who = match self.cfg.player(i) {
                Some(n) => n.to_string(),
                None if i == 0 => crate::xenia::DEFAULT_NAME.to_string(),
                None => "Sem perfil".to_string(),
            };
            let kind = connected.map_or("desligado", |c| c.kind_label());
            // controle SDL e jogadores 5 a 8: mostra o nome do aparelho para saber qual é qual
            let device = match connected {
                Some(c) if c.kind == crate::controllers::Kind::Sdl || i >= 4 => c.name.clone(),
                _ => "◄► trocar  •  A = novo perfil".to_string(),
            };
            v.push((
                Item::Player(i),
                format!("Jogador {} ({kind}): perfil", i + 1),
                format!("{who}   —   {device}"),
            ));
        }
        v.push((
            Item::AddFolder,
            "Adicionar pasta de jogos".to_string(),
            "ROMs, ISOs e pastas de PS3/PS4".to_string(),
        ));
        for (i, d) in self.cfg.rom_dirs.iter().enumerate() {
            v.push((
                Item::RemoveFolder(i),
                format!("Pasta: {}", d.display()),
                "A = remover".to_string(),
            ));
        }
        v.push((
            Item::Rescan,
            "Atualizar biblioteca".into(),
            if self.scan_rx.is_some() {
                "Procurando…".into()
            } else {
                format!("{} jogos", self.games.len())
            },
        ));
        let hidden = self.games.iter().filter(|g| g.hidden).count();
        if hidden > 0 {
            v.push((
                Item::Unhide,
                "Mostrar jogos ocultos".into(),
                format!("{hidden} oculto(s)"),
            ));
        }
        v.push((
            Item::GameFs,
            "Jogos em tela cheia".into(),
            on(self.cfg.fullscreen_games),
        ));
        v.push((
            Item::WinFs,
            "Aurora em tela cheia (F11)".into(),
            on(self.cfg.window_fullscreen),
        ));
        v.push((
            Item::Steady,
            "Evitar tela piscando nos jogos".into(),
            on(self.cfg.steady_games),
        ));
        v.push((
            Item::Stats,
            "Mostrar FPS, CPU, GPU e memória no jogo".into(),
            on(self.cfg.show_stats),
        ));
        v.push((Item::Cover3d, "Capas em 3D".into(), on(self.cfg.cover_3d)));
        v.push((
            Item::GameMusic,
            "Música do jogo (PSP, PS3 e 3DS)".into(),
            on(self.cfg.game_music),
        ));
        v.push((
            Item::GfxScale,
            "Gráficos (todos os jogos): resolução".into(),
            gl.scale_label(),
        ));
        v.push((
            Item::GfxBackend,
            "Gráficos (todos os jogos): renderizador".into(),
            gl.backend_label().into(),
        ));
        v.push((
            Item::GfxVsync,
            "Gráficos (todos os jogos): VSync".into(),
            gl.vsync_label().into(),
        ));
        let n_cloud = self.games.iter().filter(|g| g.cloud_on()).count();
        let provs = crate::cloud::providers();
        let in_use = self
            .cfg
            .cloud_dir
            .as_deref()
            .map_or("", |p| crate::cloud::provider_name(p));
        v.push((Item::CloudProvider, "Serviço de nuvem".into(), {
            let login = crate::cloud::login_needed();
            let aviso = login
                .iter()
                .map(|n| format!("{n}: abra o app e entre na sua conta"))
                .collect::<Vec<_>>()
                .join("  •  ");
            if provs.is_empty() && login.is_empty() {
                "Nenhum encontrado — instale o OneDrive ou o Dropbox".into()
            } else if provs.is_empty() {
                aviso
            } else {
                let lista: Vec<String> = provs
                    .iter()
                    .map(|(n, _)| if *n == in_use { format!("[{n}]") } else { n.to_string() })
                    .collect();
                if aviso.is_empty() {
                    format!("{}   —   ◄► trocar", lista.join("  "))
                } else {
                    format!("{}   —   {aviso}", lista.join("  "))
                }
            }
        }));
        v.push((
            Item::CloudPick,
            "Pasta da nuvem".into(),
            match &self.cfg.cloud_dir {
                Some(p) => format!("{} ✓  {}", crate::cloud::provider_name(p), p.display()),
                None => "Não encontrada — A para escolher".into(),
            },
        ));
        v.push((
            Item::CloudAuto,
            "Sincronização automática".into(),
            format!("{}  ({} jogo(s))", on(self.cfg.cloud_auto), n_cloud),
        ));
        v.push((
            Item::CloudBackup,
            "Enviar saves para a nuvem agora".into(),
            String::new(),
        ));
        v.push((
            Item::CloudRestore,
            "Baixar da nuvem os saves de todos os jogos".into(),
            String::new(),
        ));
        for e in emulators::EMUS {
            let val = match self.cfg.emu_path(e.id) {
                Some(p) => p.to_string_lossy().to_string(),
                None => "Não encontrado — pressione A para escolher".into(),
            };
            v.push((Item::Emu(e.id), format!("Emulador: {}", e.name), val));
        }
        v.push((
            Item::About,
            "Sobre".into(),
            format!("Aurora {}", env!("CARGO_PKG_VERSION")),
        ));
        v.push((Item::Close, "Voltar".into(), String::new()));
        v.push((Item::Quit, "Sair do Aurora".into(), String::new()));
        v
    }

    pub(crate) fn add_folder(&mut self, _ctx: &Context) {
        self.open_browser(BrowseMode::Folder(FolderFor::Roms));
    }

    pub(crate) fn apply_settings(&mut self, ctx: &Context, a: Act) {
        let items = self.items();
        let n = items.len();
        let d: i32 = match a {
            Act::Left => -1,
            Act::Right | Act::Accept => 1,
            _ => 0,
        };
        match a {
            Act::Up => self.set_sel = (self.set_sel + n - 1) % n,
            Act::Down => self.set_sel = (self.set_sel + 1) % n,
            Act::PageUp => self.set_sel = self.set_sel.saturating_sub(6),
            Act::PageDown => self.set_sel = (self.set_sel + 6).min(n - 1),
            Act::Back | Act::Settings => self.screen = Screen::Home,
            Act::Fav => {
                if let Some((Item::Emu(id), _, _)) = items.get(self.set_sel) {
                    let managed = self.cfg.emu_path(id).is_some_and(|p| crate::store::is_managed(&p));
                    if managed {
                        self.ask_uninstall(id);
                    } else {
                        self.cfg.emu_manual.remove(*id);
                        self.cfg.save();
                    }
                }
            }
            Act::Accept | Act::Left | Act::Right => {
                let Some((item, _, _)) = items.get(self.set_sel) else {
                    return;
                };
                let by_arrow = a != Act::Accept;
                match item.clone() {
                    Item::Steady => {
                        self.cfg.steady_games = !self.cfg.steady_games;
                        self.cfg.save();
                    }
                    Item::Stats => {
                        self.cfg.show_stats = !self.cfg.show_stats;
                        self.cfg.save();
                    }
                    Item::Cover3d => {
                        self.cfg.cover_3d = !self.cfg.cover_3d;
                        self.cfg.save();
                        self.queue_covers_3d();
                    }
                    Item::GameMusic => {
                        self.cfg.game_music = !self.cfg.game_music;
                        self.cfg.save();
                        if !self.cfg.game_music {
                            crate::gamemusic::stop();
                            self.mus_playing = None;
                            self.mus_want = None;
                        }
                    }
                    Item::GfxScale => {
                        self.cfg.gfx_global.cycle_scale(d);
                        self.cfg.save();
                    }
                    Item::GfxBackend => {
                        self.cfg.gfx_global.cycle_backend(d);
                        self.cfg.save();
                    }
                    Item::GfxVsync => {
                        self.cfg.gfx_global.cycle_vsync(d);
                        self.cfg.save();
                    }
                    Item::CloudAuto => {
                        self.cfg.cloud_auto = !self.cfg.cloud_auto;
                        self.cfg.save();
                    }
                    Item::GameFs => {
                        self.cfg.fullscreen_games = !self.cfg.fullscreen_games;
                        self.cfg.save();
                    }
                    Item::WinFs => {
                        self.cfg.window_fullscreen = !self.cfg.window_fullscreen;
                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.cfg.window_fullscreen));
                        self.cfg.save();
                    }
                    Item::CloudProvider => {
                        // ◄► (ou A) troca entre os serviços encontrados; os saves que já estão em outro serviço
                        // continuam lá (nada é apagado) e o Aurora envia os daqui para o novo
                        let provs = crate::cloud::providers();
                        if provs.is_empty() {
                            let login = crate::cloud::login_needed();
                            if login.is_empty() {
                                self.toast("Nenhum OneDrive ou Dropbox encontrado neste PC");
                            } else {
                                crate::paths::dbg(&format!("cloud login needed: {}", login.join(", ")));
                                self.toast(format!("Abra o {} e entre na sua conta para usar a nuvem", login[0]));
                            }
                        } else {
                            let cur = self
                                .cfg
                                .cloud_dir
                                .as_deref()
                                .map_or("", |p| crate::cloud::provider_name(p));
                            let at = provs.iter().position(|(n, _)| *n == cur);
                            let step = if a == Act::Left { provs.len() - 1 } else { 1 };
                            let next = at.map_or(0, |i| (i + step) % provs.len());
                            let (name, dir) = provs[next].clone();
                            self.cfg.cloud_dir = Some(dir);
                            self.cfg.save();
                            crate::paths::dbg(&format!("cloud provider: {name}"));
                            self.toast(format!("Saves na nuvem: {name}"));
                            if self.cfg.cloud_auto && self.running.is_none() {
                                self.cloud_sync_all(); // já envia os saves para o serviço novo
                            }
                        }
                    }
                    Item::Player(i) if by_arrow => {
                        let mut opts: Vec<String> = if i == 0 { vec![] } else { vec![String::new()] };
                        opts.extend(self.cfg.players.iter().cloned());
                        if !opts.is_empty() {
                            let cur = self.cfg.player(i).unwrap_or("").to_string();
                            let n = opts.len() as i32;
                            let p = opts
                                .iter()
                                .position(|o| *o == cur)
                                .map_or(0, |p| (p as i32 + d).rem_euclid(n) as usize);
                            let name = opts[p].clone();
                            self.cfg.set_player(i, &name);
                            self.cfg.save();
                        }
                    }
                    _ if by_arrow => {}
                    Item::Store => self.open_store(ctx),
                    Item::Update(i) => self.open_update(ctx, i),
                    Item::Player(i) => {
                        self.search.clear();
                        self.osk_name = Some(i);
                        self.open_osk();
                    }
                    Item::AddFolder => self.add_folder(ctx),
                    Item::RemoveFolder(i) => {
                        if i < self.cfg.rom_dirs.len() {
                            self.cfg.rom_dirs.remove(i);
                            self.cfg.save();
                            self.start_scan(ctx);
                        }
                    }
                    Item::Rescan => self.start_scan(ctx),
                    Item::Unhide => {
                        for g in self.games.iter_mut() {
                            g.hidden = false;
                        }
                        library::save(&self.games);
                        self.rebuild_tabs();
                        self.rebuild_view(None);
                    }
                    Item::Detect => self.start_detect(ctx),
                    Item::CloudPick => self.open_browser(BrowseMode::Folder(FolderFor::Cloud)),
                    Item::CloudBackup => {
                        let j = self.cloud_jobs();
                        if j.is_empty() {
                            self.toast("Nenhum jogo com sincronização ligada.");
                        } else {
                            self.cloud_job(false, j, true);
                        }
                    }
                    Item::CloudRestore => self.cloud_restore_all(),
                    Item::Emu(id) => self.open_browser(BrowseMode::Exe(id)),
                    Item::About => self.toast(format!("Aurora {}", env!("CARGO_PKG_VERSION"))),
                    Item::Close => self.screen = Screen::Home,
                    Item::Quit => self.want_quit = true,
                }
            }
            _ => {}
        }
    }
}

/// Seção da Configuração a que cada linha pertence. A lista de `items()` vem agrupada nesta ordem, e o `match`
/// sem curinga obriga quem criar um item novo a escolher a seção (e o ícone, em `icon_of`).
pub(crate) fn section_of(i: &Item) -> &'static str {
    match i {
        Item::Update(_) => "Novidades",
        Item::Store | Item::Detect => "Emuladores",
        Item::Player(_) => "Jogadores",
        Item::AddFolder | Item::RemoveFolder(_) | Item::Rescan | Item::Unhide => "Biblioteca de jogos",
        Item::GameFs
        | Item::WinFs
        | Item::Steady
        | Item::Stats
        | Item::Cover3d
        | Item::GameMusic
        | Item::GfxScale
        | Item::GfxBackend
        | Item::GfxVsync => "Tela e desempenho",
        Item::CloudProvider | Item::CloudPick | Item::CloudAuto | Item::CloudBackup | Item::CloudRestore => {
            "Saves na nuvem"
        }
        Item::Emu(_) => "Caminho dos emuladores",
        Item::About | Item::Close | Item::Quit => "Aurora",
    }
}

/// Ícone (fonte Segoe MDL2 Assets, do Windows) de cada linha da Configuração.
pub(crate) fn icon_of(i: &Item) -> char {
    match i {
        Item::Update(_) => '\u{E735}',
        Item::Store => '\u{E719}',
        Item::Detect => '\u{E721}',
        Item::Player(_) => '\u{E77B}',
        Item::AddFolder => '\u{E8F4}',
        Item::RemoveFolder(_) => '\u{E838}',
        Item::Rescan => '\u{E72C}',
        Item::Unhide => '\u{E7B3}',
        Item::GameFs => '\u{E7FC}',
        Item::WinFs => '\u{E740}',
        Item::Steady => '\u{E7F8}',
        Item::Stats => '\u{E9D9}',
        Item::Cover3d => '\u{E7C5}',
        Item::GameMusic => '\u{E8D6}',
        Item::GfxScale => '\u{E7F4}',
        Item::GfxBackend => '\u{E713}',
        Item::GfxVsync => '\u{E916}',
        Item::CloudProvider => '\u{E753}',
        Item::CloudPick => '\u{E8B7}',
        Item::CloudAuto => '\u{E895}',
        Item::CloudBackup => '\u{E898}',
        Item::CloudRestore => '\u{E896}',
        Item::Emu(_) => '\u{E8B9}',
        Item::About => '\u{E946}',
        Item::Close => '\u{E72B}',
        Item::Quit => '\u{E7E8}',
    }
}
