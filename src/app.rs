use crate::app_ext::{BrowseMode, Browser, FolderFor};
use crate::covers::{CoverEvent, Downloader, Job, Loader};
use crate::input::{Act, Pad};
use crate::library::{self, Game};
use crate::systems::{self, System};
use crate::ui::*;
use crate::{config::Config, emulators, paths};
use crossbeam_channel::{unbounded, Receiver};
use egui::{
    Align2, Color32, Context, Event, Key, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
    ViewportCommand,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tab {
    Home,
    Favs,
    Sys(&'static System),
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Screen {
    Home,
    Settings,
    Browser,
    Osk,
    GameMenu,
    Pause,
    Store,
}

#[derive(Clone, PartialEq)]
pub(crate) enum Item {
    Stats,
    GfxScale,
    GfxBackend,
    GfxVsync,
    Store,
    Player(usize),
    Update(usize),
    CloudPick,
    CloudAuto,
    CloudBackup,
    CloudRestore,
    Unhide,
    AddFolder,
    RemoveFolder(usize),
    Rescan,
    Detect,
    WinFs,
    GameFs,
    Emu(&'static str),
    About,
    Quit,
    Close,
}

pub(crate) struct Running {
    pub pid: u32,
    pub game: usize,
    pub since: Instant,
    pub emu: &'static str,
    pub exe: std::path::PathBuf,
}

pub struct App {
    pub(crate) cfg: Config,
    pub(crate) games: Vec<Game>,
    pub(crate) tabs: Vec<Tab>,
    pub(crate) tab: usize,
    pub(crate) tab_scroll: f32,
    pub(crate) view: Vec<usize>,
    pub(crate) sel: usize,
    pub(crate) scroll: f32,
    pub(crate) focus_tabs: bool,
    pub(crate) search: String,
    pub(crate) screen: Screen,
    pub(crate) set_sel: usize,
    pub(crate) scan_rx: Option<Receiver<Vec<Game>>>,
    pub(crate) detect_rx: Option<Receiver<HashMap<String, String>>>,
    pub(crate) cover_rx: Receiver<CoverEvent>,
    pub(crate) downloader: Downloader,
    pub(crate) loader: Loader,
    pub(crate) textures: HashMap<String, (TextureHandle, u64)>,
    pub(crate) tex_pending: HashSet<String>,
    pub(crate) ready: HashSet<String>,
    pub(crate) failed: HashSet<String>,
    pub(crate) queued: HashSet<String>,
    pub(crate) logo: TextureHandle,
    pub(crate) pad: Pad,
    pub(crate) running: Option<Running>,
    pub(crate) toast: Option<(String, Instant)>,
    pub(crate) bg_cur: Option<String>,
    pub(crate) bg_prev: Option<String>,
    pub(crate) bg_t: f32,
    pub(crate) accent: [f32; 3],
    pub(crate) frame: u64,
    pub(crate) want_quit: bool,
    pub(crate) ctx: Context,
    pub(crate) browser: Browser,
    pub(crate) osk: (usize, usize),
    pub(crate) menu_sel: usize,
    pub(crate) menu_game: usize,
    pub(crate) pause_sel: usize,
    pub(crate) pause_at: Instant,
    pub(crate) exit_tx: crossbeam_channel::Sender<()>,
    pub(crate) exit_rx: Receiver<()>,
    pub(crate) sig_rx: Receiver<()>,
    pub(crate) running_flag: Arc<AtomicBool>,
    pub(crate) cloud_tx: crossbeam_channel::Sender<String>,
    pub(crate) cloud_rx: Receiver<String>,
    pub(crate) relaunch_tx: crossbeam_channel::Sender<usize>,
    pub(crate) relaunch_rx: Receiver<usize>,
    pub(crate) profile_tx: crossbeam_channel::Sender<(String, String)>,
    pub(crate) profile_rx: Receiver<(String, String)>,
    pub(crate) closing: bool,
    pub(crate) quiet_until: Option<Instant>,
    pub(crate) cloud_check: Instant,
    pub(crate) cloud_boot: bool,
    pub(crate) osk_name: Option<usize>,
    pub(crate) profile_tried: bool,
    pub(crate) onboarding: bool,
    /// Baixando BIOS/firmware: (resultado, jogo a abrir depois).
    /// Desinstalação pedida (precisa de uma segunda confirmação) e a em andamento.
    pub(crate) uninstall_ask: Option<(String, Instant)>,
    pub(crate) uninstall_rx: Option<Receiver<(String, Result<(), String>)>>,
    pub(crate) fw: Option<(Receiver<Result<(), String>>, usize)>,
    /// Maiúsculas no teclado da tela: 0 não, 1 só a próxima letra, 2 travado.
    pub(crate) osk_caps: u8,
    pub(crate) setup_rx: Option<Receiver<()>>,
    pub(crate) pending_launch: Option<usize>,
    pub(crate) updates: Vec<crate::updates::Update>,
    pub(crate) updates_rx: Option<Receiver<(Vec<crate::updates::Update>, Vec<(String, String)>)>>,
    pub(crate) store_icons: HashMap<&'static str, TextureHandle>,
    pub(crate) last_act: Option<(Act, Instant)>,
    pub(crate) store_sel: usize,
    pub(crate) store_info: HashMap<String, Result<crate::store::Release, String>>,
    pub(crate) store_info_rx: Option<Receiver<(String, Result<crate::store::Release, String>)>>,
    pub(crate) store_prog: Option<(String, Arc<crate::store::Progress>)>,
    pub(crate) store_rx: Option<Receiver<(String, Result<std::path::PathBuf, String>)>>,
    pub(crate) store_err: HashMap<String, String>,
    pub(crate) splash_t0: Option<Instant>,
    pub(crate) splash_skip: Option<Instant>,
    pub(crate) skip_kill: bool,
    pub(crate) last_screen_logged: Screen,
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ago(ts: u64) -> String {
    if ts == 0 {
        return "Nunca jogado".into();
    }
    let d = now_secs().saturating_sub(ts);
    match d {
        0..=119 => "Jogado agora há pouco".into(),
        120..=7199 => format!("Jogado há {} min", d / 60),
        7200..=172_799 => format!("Jogado há {} h", d / 3600),
        _ => format!("Jogado há {} dias", d / 86400),
    }
}

fn playtime(s: u64) -> String {
    if s < 60 {
        "0 h jogadas".into()
    } else if s < 3600 {
        format!("{} min jogados", s / 60)
    } else {
        format!("{:.1} h jogadas", s as f32 / 3600.0)
    }
}

/// Proporção de uma caixa de jogo (de PSP, em pé, a SNES/N64, deitada). Fora disso é ícone ou logo.
fn is_box_art(size: Vec2) -> bool {
    (0.5..1.6).contains(&(size.x / size.y))
}

pub fn setup_fonts(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    let load = |name: &str| std::fs::read(format!("C:\\Windows\\Fonts\\{name}")).ok();
    let mut prop = vec![];
    let mut bold_fam = vec![];
    if let Some(d) = load("segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(d).into());
        prop.push("segoe".to_string());
    }
    if let Some(d) = load("seguisb.ttf").or_else(|| load("segoeuib.ttf")) {
        fonts
            .font_data
            .insert("segoe_b".into(), egui::FontData::from_owned(d).into());
        bold_fam.push("segoe_b".to_string());
    }
    if let Some(d) = load("seguisym.ttf") {
        fonts
            .font_data
            .insert("segoe_sym".into(), egui::FontData::from_owned(d).into());
        prop.push("segoe_sym".to_string());
        bold_fam.push("segoe_sym".to_string());
    }
    let base: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut p = prop;
    p.extend(base.clone());
    fonts.families.insert(egui::FontFamily::Proportional, p);
    let mut b = bold_fam;
    b.extend(base);
    fonts.families.insert(egui::FontFamily::Name("bold".into()), b);
    ctx.set_fonts(fonts);
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let ctx = cc.egui_ctx.clone();
        setup_fonts(&ctx);
        let mut vis = egui::Visuals::dark();
        vis.panel_fill = BG;
        ctx.set_visuals(vis);

        let logo_img = image::load_from_memory(include_bytes!("../assets/icon256.png"))
            .unwrap()
            .to_rgba8();
        let logo = ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [logo_img.width() as usize, logo_img.height() as usize],
                logo_img.as_raw(),
            ),
            TextureOptions::LINEAR,
        );

        let mut cfg = Config::load();
        let first_run = !cfg.first_run_done;
        if first_run {
            cfg.rom_dirs = library::guess_rom_dirs();
            cfg.first_run_done = true;
            cfg.save();
        }
        let (exit_tx, exit_rx) = unbounded();
        let (sig_tx, sig_rx) = unbounded();
        let (cloud_tx, cloud_rx) = unbounded();
        let (relaunch_tx, relaunch_rx) = unbounded();
        let (profile_tx, profile_rx) = unbounded();
        let running_flag = Arc::new(AtomicBool::new(false));
        crate::app_ext::spawn_watcher(ctx.clone(), sig_tx, running_flag.clone());
        if cfg.cloud_dir.is_none() {
            cfg.cloud_dir = crate::cloud::detect_drive();
            cfg.save();
        }
        let games = library::load();
        let (ev_tx, cover_rx) = unbounded();
        let downloader = Downloader::start(ev_tx, ctx.clone());
        let loader = Loader::start(ctx.clone());
        let mut ready = HashSet::new();
        if let Ok(rd) = std::fs::read_dir(paths::covers_dir()) {
            for e in rd.flatten() {
                if let Some(stem) = e.path().file_stem() {
                    ready.insert(stem.to_string_lossy().to_string());
                }
            }
        }
        let mut app = App {
            cfg,
            games,
            tabs: vec![],
            tab: 0,
            tab_scroll: 0.0,
            view: vec![],
            sel: 0,
            scroll: 0.0,
            focus_tabs: false,
            search: String::new(),
            screen: Screen::Home,
            set_sel: 0,
            scan_rx: None,
            detect_rx: None,
            cover_rx,
            downloader,
            loader,
            textures: HashMap::new(),
            tex_pending: HashSet::new(),
            ready,
            failed: HashSet::new(),
            queued: HashSet::new(),
            logo,
            pad: Pad::new(),
            running: None,
            toast: None,
            bg_cur: None,
            bg_prev: None,
            bg_t: 1.0,
            accent: [90.0, 80.0, 220.0],
            frame: 0,
            want_quit: false,
            ctx: ctx.clone(),
            browser: Browser::new(),
            osk: (0, 0),
            menu_sel: 0,
            menu_game: 0,
            pause_sel: 0,
            pause_at: Instant::now(),
            exit_tx,
            exit_rx,
            sig_rx,
            running_flag,
            cloud_tx,
            cloud_rx,
            relaunch_tx,
            relaunch_rx,
            profile_tx,
            profile_rx,
            closing: false,
            skip_kill: false,
            last_screen_logged: Screen::Home,
            quiet_until: None,
            cloud_check: Instant::now(),
            cloud_boot: false,
            osk_name: None,
            profile_tried: false,
            onboarding: false,
            uninstall_ask: None,
            uninstall_rx: None,
            fw: None,
            osk_caps: 0,
            setup_rx: None,
            pending_launch: None,
            updates: vec![],
            updates_rx: None,
            store_icons: HashMap::new(),
            last_act: None,
            store_sel: 0,
            store_info: HashMap::new(),
            store_info_rx: None,
            store_prog: None,
            store_rx: None,
            store_err: HashMap::new(),
            splash_t0: None,
            splash_skip: None,
        };
        app.rebuild_tabs();
        app.rebuild_view(None);
        if app.cfg.window_fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
        app.start_scan(&ctx);
        if first_run || app.cfg.emu_found.is_empty() {
            app.start_detect(&ctx);
        }
        app
    }

    // ---------- tarefas em segundo plano ----------
    pub(crate) fn start_scan(&mut self, ctx: &Context) {
        if self.scan_rx.is_some() {
            return;
        }
        let (tx, rx) = unbounded();
        self.scan_rx = Some(rx);
        let dirs = self.cfg.rom_dirs.clone();
        let prev = self.games.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let g = library::scan(&dirs, &prev);
            let _ = tx.send(g);
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_detect(&mut self, ctx: &Context) {
        if self.detect_rx.is_some() {
            return;
        }
        let (tx, rx) = unbounded();
        self.detect_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let f = emulators::detect(&[]);
            let _ = tx.send(f);
            ctx.request_repaint();
        });
    }

    fn queue_covers(&mut self) {
        for i in 0..self.games.len() {
            let g = &self.games[i];
            // PS3 com a capa antiga (ícone do jogo) é trocada sozinha pela capa da caixa
            let has_box = crate::covers::box_marker(&g.id).is_file();
            // as outras consoles: a capa que veio do ícone do jogo (faixa larga) é trocada pela da caixa quando ela existir online
            let upgrade = !has_box
                && (g.system == "ps3"
                    || (!g.sys().thumbs.is_empty()
                        && self.ready.contains(&g.id)
                        && !crate::covers::nobox_marker(&g.id).is_file()));
            if (upgrade || !self.ready.contains(&g.id)) && !self.queued.contains(&g.id) {
                self.queued.insert(g.id.clone());
                self.downloader.enqueue(Job::from_game(g));
            }
        }
    }

    fn poll_background(&mut self, ctx: &Context) {
        let scanned = self.scan_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(games) = scanned {
            let keep = self.selected_id();
            self.games = games;
            library::save(&self.games);
            self.scan_rx = None;
            self.rebuild_tabs();
            self.rebuild_view(keep);
            self.queue_covers();
        }
        let detected = self.detect_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(found) = detected {
            let n = found.len();
            self.cfg.emu_found = found;
            self.cfg.save();
            self.detect_rx = None;
            self.toast(format!("{n} emulador(es) detectado(s)"));
        }
        while let Ok(ev) = self.cover_rx.try_recv() {
            self.queued.remove(&ev.id);
            if ev.ok {
                // força recarregar a textura (caso exista uma antiga)
                self.textures.remove(&ev.id);
                self.ready.insert(ev.id);
            } else {
                self.failed.insert(ev.id);
            }
        }
        let mut budget = 6;
        while budget > 0 {
            let Ok((id, img)) = self.loader.rx.try_recv() else {
                break;
            };
            let h = ctx.load_texture(format!("cover-{id}"), img, TextureOptions::LINEAR);
            self.tex_pending.remove(&id);
            self.textures.insert(id, (h, self.frame));
            budget -= 1;
        }
        if self.frame.is_multiple_of(120) && self.textures.len() > 160 {
            let f = self.frame;
            self.textures.retain(|_, (_, last)| f.saturating_sub(*last) < 240);
        }
    }

    // ---------- estado ----------
    pub(crate) fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    pub(crate) fn selected(&self) -> Option<usize> {
        self.view.get(self.sel).copied()
    }
    pub(crate) fn selected_id(&self) -> Option<String> {
        self.selected().map(|i| self.games[i].id.clone())
    }

    pub(crate) fn rebuild_tabs(&mut self) {
        let cur = self.tabs.get(self.tab).copied();
        let mut tabs = vec![Tab::Home, Tab::Favs];
        for s in systems::SYSTEMS {
            if self.games.iter().any(|g| g.system == s.id && !g.hidden) {
                tabs.push(Tab::Sys(s));
            }
        }
        self.tab = cur.and_then(|c| tabs.iter().position(|t| *t == c)).unwrap_or(0);
        self.tabs = tabs;
    }

    pub(crate) fn rebuild_view(&mut self, keep: Option<String>) {
        let tab = self.tabs.get(self.tab).copied().unwrap_or(Tab::Home);
        let q = self.search.to_lowercase();
        let mut v: Vec<usize> = (0..self.games.len())
            .filter(|&i| {
                let g = &self.games[i];
                !g.hidden
                    && (match tab {
                        Tab::Home => true,
                        Tab::Favs => g.favorite,
                        Tab::Sys(s) => g.system == s.id,
                    })
                    && (q.is_empty() || g.title.to_lowercase().contains(&q))
            })
            .collect();
        if tab == Tab::Home {
            v.sort_by(|&a, &b| {
                let (ga, gb) = (&self.games[a], &self.games[b]);
                gb.last_played
                    .cmp(&ga.last_played)
                    .then(ga.title.to_lowercase().cmp(&gb.title.to_lowercase()))
            });
        }
        self.view = v;
        self.sel = keep
            .and_then(|id| self.view.iter().position(|&i| self.games[i].id == id))
            .unwrap_or(0)
            .min(self.view.len().saturating_sub(1));
    }

    fn tab_label(&self, t: Tab) -> String {
        match t {
            Tab::Home => "Início".into(),
            Tab::Favs => "Favoritos".into(),
            Tab::Sys(s) => s.name.to_string(),
        }
    }

    fn change_tab(&mut self, delta: i32) {
        let n = self.tabs.len() as i32;
        self.tab = (self.tab as i32 + delta).rem_euclid(n) as usize;
        self.sel = 0;
        self.scroll = 0.0;
        self.rebuild_view(None);
    }

    fn toggle_fav(&mut self) {
        if let Some(i) = self.selected() {
            let id = self.games[i].id.clone();
            self.games[i].favorite = !self.games[i].favorite;
            let fav = self.games[i].favorite;
            library::save(&self.games);
            self.toast(if fav {
                "Adicionado aos favoritos"
            } else {
                "Removido dos favoritos"
            });
            self.rebuild_view(Some(id));
        }
    }

    fn jump_letter(&mut self) {
        let Some(i) = self.selected() else { return };
        let key = |t: &str| {
            t.chars()
                .next()
                .map(|c| {
                    if c.is_alphabetic() {
                        c.to_uppercase().next().unwrap()
                    } else {
                        '#'
                    }
                })
                .unwrap_or('#')
        };
        let cur = key(&self.games[i].title);
        self.sel = self
            .view
            .iter()
            .position(|&j| key(&self.games[j].title) > cur)
            .unwrap_or(0);
    }

    // ---------- lançamento ----------
    pub(crate) fn launch(&mut self, ctx: &Context, idx: usize) {
        let g = self.games[idx].clone();
        let sys = g.sys();
        paths::dbg(&format!("launch {} ({})", g.title, sys.id));
        let mut chosen = None;
        for id in sys.emus {
            if let (Some(path), Some(emu)) = (self.cfg.emu_path(id), emulators::by_id(id)) {
                chosen = Some((path, emu));
                break;
            }
        }
        let Some((exe, emu)) = chosen else {
            paths::dbg("no emulator");
            // há na loja? abre direto nela, com o emulador certo selecionado
            if let Some(i) = crate::store::PKGS.iter().position(|p| sys.emus.contains(&p.id)) {
                let name = crate::store::PKGS[i].name;
                self.open_store(ctx);
                self.store_sel = i;
                self.toast(format!("{name} não está instalado — aperte A para baixar e instalar"));
            } else {
                let names: Vec<&str> = sys
                    .emus
                    .iter()
                    .filter_map(|id| emulators::by_id(id))
                    .map(|e| e.name)
                    .take(3)
                    .collect();
                self.toast(format!(
                    "Emulador não encontrado para {} ({}). Abra Configurações (Start).",
                    sys.name,
                    names.join(" / ")
                ));
            }
            return;
        };
        // emuladores de instância única (RPCS3 etc.): se já houver um aberto (ou travado), o Aurora o fecha
        if let Some(name) = exe.file_name().map(|n| n.to_string_lossy().to_string()) {
            if crate::winutil::process_running(&name) {
                if self.skip_kill {
                    self.skip_kill = false;
                    self.toast(format!(
                        "Não consegui fechar o {} anterior. Feche-o pelo Gerenciador de Tarefas.",
                        emu.name
                    ));
                    return;
                }
                if self.closing {
                    return;
                }
                self.closing = true;
                self.toast("Trocando de jogo…".to_string());
                let (tx, c2) = (self.relaunch_tx.clone(), ctx.clone());
                let lock = exe.parent().map(|d| d.join("RPCS3.buf"));
                std::thread::spawn(move || {
                    crate::winutil::close_by_name(&name);
                    if let Some(l) = lock {
                        let _ = std::fs::remove_file(l); // trava deixada por fechamento forçado
                    }
                    let _ = tx.send(idx);
                    c2.request_repaint();
                });
                return;
            }
            self.skip_kill = false;
        }
        // trava deixada pelo RPCS3 após fechamento forçado
        if emu.id == "rpcs3" {
            if let Some(d) = exe.parent() {
                let _ = std::fs::remove_file(d.join("RPCS3.buf"));
            }
        }
        if emu.id == "rpcs3" && crate::gfx::fix_rpcs3_pad(&exe) {
            self.toast("Controle Xbox configurado no RPCS3".to_string());
        }
        if ["duckstation", "rpcs3", "vita3k"].contains(&emu.id) && self.fw.is_some() {
            self.toast("Ainda preparando o console… o jogo abre em seguida".to_string());
            return;
        }
        if emu.id == "pcsx2" {
            crate::pcsx2::prepare(&exe, &self.cfg.rom_dirs);
        }
        // o que falta além do jogo é baixado sozinho; o jogo abre quando terminar
        if emu.id == "duckstation" {
            if let Err(bios) = crate::duck::prepare(&exe, &self.cfg.rom_dirs) {
                self.fetch_firmware(ctx, idx, "Preparando o PS1…", move || {
                    crate::firmware::openbios(&bios)
                });
                return;
            }
        }
        if emu.id == "rpcs3" && crate::firmware::ps3_missing(&exe) {
            let (exe, work) = (exe.clone(), crate::paths::data_dir());
            self.fetch_firmware(ctx, idx, "Baixando o firmware oficial do PS3 (200 MB)…", move || {
                crate::firmware::progress_begin(1);
                crate::firmware::ps3_install(&exe, &work)
            });
            return;
        }
        if emu.id == "dolphin" {
            crate::dolphin::prepare(&exe);
        }
        if emu.id == "vita3k" {
            crate::vita::prepare(&exe);
            if crate::vita::firmware_missing(&exe) {
                let (exe, work) = (exe.clone(), crate::paths::data_dir());
                self.fetch_firmware(
                    ctx,
                    idx,
                    "Baixando o firmware oficial do PS Vita (190 MB)…",
                    move || crate::vita::install_firmware(&exe, &work),
                );
                return;
            }
        }
        if let Some(name) = self.cfg.player(0) {
            crate::xenia::apply_name(emu.id, &exe, name);
        }
        let mut logged: [Option<String>; 4] = Default::default();
        if emu.id == "xenia" {
            if self.setup_rx.is_some() {
                self.pending_launch = Some(idx);
                self.toast("Preparando seu usuário… o jogo abre em seguida".to_string());
                return;
            }
            if crate::xenia::prepare(&exe) {
                self.toast("Xenia pronto. Use apenas jogos que você possui.");
            }
            // cada controle ligado entra com o perfil escolhido; o que ainda não existe é criado agora, uma vez
            let mut pads = [true; 4];
            crate::winutil::xinput_poll(&mut pads, true);
            let existing = crate::xenia::first_profile(&exe);
            let content = crate::xenia::content_root(&exe);
            let mut missing = vec![];
            for i in 0..4 {
                if i > 0 && !pads[i] {
                    continue;
                }
                let name = match self.cfg.player(i) {
                    Some(n) => n.to_string(),
                    None if i == 0 => {
                        if let Some(x) = &existing {
                            if !self.cfg.xenia_profiles.values().any(|v| v == x) {
                                logged[0] = Some(x.clone()); // perfil que você já tinha no Xenia
                                continue;
                            }
                        }
                        crate::xenia::DEFAULT_NAME.to_string()
                    }
                    None => continue,
                };
                let known = self
                    .cfg
                    .xenia_profiles
                    .get(&name)
                    .filter(|x| content.as_ref().is_some_and(|c| crate::xenia::adopt(&exe, c, x)));
                match known {
                    Some(x) => logged[i] = Some(x.clone()),
                    None => missing.push(name),
                }
            }
            if !missing.is_empty() && !self.profile_tried {
                if let Some(target) = content.clone() {
                    self.profile_tried = true;
                    self.closing = true;
                    self.toast("Preparando seu usuário…".to_string());
                    let (tx, ptx, c2, exe2) = (
                        self.relaunch_tx.clone(),
                        self.profile_tx.clone(),
                        ctx.clone(),
                        exe.clone(),
                    );
                    std::thread::spawn(move || {
                        for name in missing {
                            if let Some(x) = crate::xenia::create_profile(&exe2, &name, &target) {
                                let _ = ptx.send((name, x));
                            }
                        }
                        let _ = tx.send(idx);
                        c2.request_repaint();
                    });
                    return;
                }
            }
            // nunca abrir o jogo na tela "You are not signed in": sem perfil do jogador, entra com o que existir
            if logged[0].is_none() {
                logged[0] = content.as_ref().and_then(|c| crate::xenia::profile_in(c));
            }
            crate::xenia::set_logged(&exe, &logged);
        }
        if emu.id == "mgba" {
            crate::mgba::prepare(&exe);
        }
        if emu.id == "rpcs3" {
            crate::firmware::quiet_gui(&exe);
        }
        if self.cfg.show_stats {
            crate::gfx::overlay_friendly(emu.id, &exe);
        }
        if emu.id == "ppsspp" {
            crate::gfx::ppsspp_quiet(&exe);
        }
        // gráficos: perfil do jogo ou global
        let eff = g.gfx.unwrap_or(self.cfg.gfx_global);
        match crate::gfx::apply(emu.id, &exe, &eff, &mut self.cfg.gfx_saved) {
            Ok(n) => {
                if n > 0 {
                    self.cfg.save();
                }
            }
            Err(e) => {
                if !eff.is_default() {
                    self.toast(format!("Gráficos não aplicados: {e}"));
                }
            }
        }
        // saves: traz da nuvem o que estiver mais novo
        if self.cfg.cloud_auto && g.cloud_on() {
            if let Some(t) = self.cloud_target() {
                let gr = self.game_ref(idx);
                if let Err(e) = crate::cloud::restore_game(&t, emu.id, &exe, &gr) {
                    self.toast(format!("Nuvem: {e}"));
                }
            }
        }
        match emulators::build_command(&exe, emu, sys, &g.launch_path(), self.cfg.fullscreen_games) {
            Err(e) => self.toast(e),
            Ok(mut cmd) => match {
                cmd.args(crate::gfx::args(emu.id, &eff));
                for (i, x) in logged.iter().enumerate() {
                    if let Some(x) = x {
                        cmd.arg(format!("--logged_profile_slot_{i}_xuid={x}"));
                    }
                }
                cmd.spawn()
            } {
                Err(e) => self.toast(format!("Falha ao abrir {}: {e}", emu.name)),
                Ok(mut child) => {
                    if self.cfg.show_stats {
                        crate::stats::start(child.id());
                    }
                    let pid = child.id();
                    self.profile_tried = false;
                    if emu.id == "xenia" && self.cfg.fullscreen_games {
                        crate::winutil::ensure_fullscreen(pid);
                    }
                    self.running = Some(Running {
                        pid,
                        game: idx,
                        since: Instant::now(),
                        emu: emu.id,
                        exe: exe.clone(),
                    });
                    self.running_flag.store(true, Ordering::Relaxed);
                    self.pad.drain();
                    let (tx, c2) = (self.exit_tx.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let _ = child.wait();
                        crate::winutil::bring_to_front();
                        let _ = tx.send(());
                        c2.request_repaint();
                    });
                }
            },
        }
    }

    fn gather_acts(&mut self, ctx: &Context) -> Vec<Act> {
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
        ctx.input(|i| {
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

    fn apply(&mut self, ctx: &Context, a: Act) {
        match self.screen {
            Screen::Home => self.apply_home(ctx, a),
            Screen::Settings => self.apply_settings(ctx, a),
            Screen::Store => self.apply_store(ctx, a),
            Screen::Browser => self.apply_browser(ctx, a),
            Screen::Osk => self.apply_osk(a),
            Screen::GameMenu => self.apply_menu(ctx, a),
            Screen::Pause => self.apply_pause(a),
        }
    }

    fn apply_home(&mut self, ctx: &Context, a: Act) {
        let n = self.view.len();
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
            Act::Up => self.focus_tabs = true,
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

    fn items(&self) -> Vec<(Item, String, String)> {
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
                "A = abrir a página de download"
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
        let mut pads = [true; 4];
        crate::winutil::xinput_poll(&mut pads, true);
        for i in 0..4 {
            if i > 0 && !pads[i] && self.cfg.player(i).is_none() {
                continue;
            }
            let who = match self.cfg.player(i) {
                Some(n) => n.to_string(),
                None if i == 0 => crate::xenia::DEFAULT_NAME.to_string(),
                None => "Sem perfil".to_string(),
            };
            let state = if pads[i] {
                "◄► trocar  •  A = novo perfil"
            } else {
                "controle desligado"
            };
            v.push((
                Item::Player(i),
                format!("Jogador {0} (controle {0}): perfil", i + 1),
                format!("{who}   —   {state}"),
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
            Item::Detect,
            "Detectar emuladores".into(),
            if self.detect_rx.is_some() {
                "Procurando…".into()
            } else {
                "Procura nos discos".into()
            },
        ));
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
            Item::Stats,
            "Mostrar FPS, CPU, GPU e memória no jogo".into(),
            on(self.cfg.show_stats),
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
        v.push((
            Item::CloudPick,
            "Pasta da nuvem (OneDrive)".into(),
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

    fn add_folder(&mut self, _ctx: &Context) {
        self.open_browser(BrowseMode::Folder(FolderFor::Roms));
    }

    fn apply_settings(&mut self, ctx: &Context, a: Act) {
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
                    Item::Stats => {
                        self.cfg.show_stats = !self.cfg.show_stats;
                        self.cfg.save();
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

    fn tex(&mut self, id: &str) -> Option<(egui::TextureId, Vec2)> {
        if let Some((h, last)) = self.textures.get_mut(id) {
            *last = self.frame;
            return Some((h.id(), h.size_vec2()));
        }
        if self.ready.contains(id) && !self.tex_pending.contains(id) {
            self.tex_pending.insert(id.to_string());
            self.loader.request(id);
        }
        None
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _f: &mut eframe::Frame) {
        self.frame += 1;
        if self.frame == 1 {
            if std::env::var_os("AURORA_NOSPLASH").is_none() {
                self.splash_t0 = Some(Instant::now());
            }
            crate::sound::start_startup();
            self.check_updates(ctx);
        }
        // primeira abertura: depois da animação, o Aurora pede o usuário
        if self.splash_t0.is_none()
            && self.frame > 2
            && self.running.is_none()
            && self.screen == Screen::Home
            && !self.cfg.account_asked
        {
            self.cfg.account_asked = true;
            self.cfg.save();
            if self.cfg.player(0).is_none() {
                self.onboarding = true;
                self.search.clear();
                self.osk_name = Some(0);
                self.open_osk();
            } else {
                self.setup_accounts(ctx);
            }
        }
        // ao abrir, vem para a frente: sem foco o Windows não entrega o controle ao app
        if self.frame == 20 && self.running.is_none() {
            crate::winutil::bring_to_front();
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        self.poll_background(ctx);
        self.poll_events(ctx);
        let mut acts = self.gather_acts(ctx);
        // um único toque nunca vale dois: ações iguais que chegam coladas (controle + tecla simulada, ou dois eventos) viram uma só
        {
            let now = Instant::now();
            let mut keep = Vec::with_capacity(acts.len());
            for a in acts.drain(..) {
                if let Some((la, lt)) = self.last_act {
                    if la == a && now.duration_since(lt) < Duration::from_millis(40) {
                        continue;
                    }
                }
                self.last_act = Some((a, now));
                keep.push(a);
            }
            acts = keep;
        }
        if self.splash_t0.is_some() {
            // qualquer botão pula a abertura; enquanto ela roda, nada é acionado por baixo
            let started = self.splash_t0.map_or(0.0, |t| t.elapsed().as_secs_f32());
            let deliberate = acts.iter().any(|a| {
                matches!(
                    a,
                    Act::Accept | Act::Back | Act::Settings | Act::Menu | Act::Fav | Act::Search
                )
            });
            if deliberate && started > 0.8 && self.splash_skip.is_none() {
                self.splash_skip = Some(Instant::now());
            }
            acts.clear();
        }
        if std::env::var_os("AURORA_SCRIPT").is_some() {
            ctx.request_repaint_after(Duration::from_millis(60)); // o roteiro anda mesmo com o jogo aberto por cima
        }
        if self.splash_t0.is_none()
            && (self.running.is_none() || self.screen == Screen::Pause || script_wants_hotkey())
            && self.frame.is_multiple_of(8)
            && (!self.games.is_empty() || std::env::var_os("AURORA_SCRIPT_NOWAIT").is_some())
        {
            let at = match self.screen {
                Screen::Settings => self.items().get(self.set_sel).map(|(_, l, _)| l.clone()),
                Screen::GameMenu if self.menu_game < self.games.len() => {
                    self.menu_items().get(self.menu_sel).map(|(_, l, _)| l.clone())
                }
                _ => None,
            };
            let a = script_next(at.as_deref(), self.running.is_some());
            if HOTKEY.swap(false, std::sync::atomic::Ordering::SeqCst) && self.running.is_some() {
                // o mesmo que SELECT+START com o jogo aberto
                self.screen = Screen::Pause;
                self.pause_sel = 0;
                self.pause_at = Instant::now();
            }
            if let Some(a) = a {
                acts.push(a);
            }
        }
        if self.screen != self.last_screen_logged {
            self.last_screen_logged = self.screen;
            paths::dbg(&format!("screen {}", screen_name(self.screen)));
        }
        for a in acts {
            if std::env::var_os("AURORA_LOG").is_some() {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(paths::data_dir().join("input.log"))
                {
                    let _ = writeln!(f, "{} {:?}", self.frame, a);
                }
            }
            if self.running.is_none() || self.screen == Screen::Pause {
                crate::sound::play(crate::sound::sfx_for(a, closes_screen(self.screen, a)));
            }
            self.apply(ctx, a);
            if std::env::var_os("AURORA_LOG").is_some() {
                let tab = self.tabs.get(self.tab).map(|t| self.tab_label(*t)).unwrap_or_default();
                let sel = self.selected().map(|i| self.games[i].title.clone()).unwrap_or_default();
                let item = if self.screen == Screen::Settings {
                    self.items()
                        .get(self.set_sel)
                        .map(|(_, l, _)| l.clone())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                paths::dbg(&format!(
                    "act {a:?} -> {} | tab={tab} | sel={sel} | n={} | item={item}",
                    screen_name(self.screen),
                    self.view.len()
                ));
            }
        }
        if self.want_quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        let k = 1.0 - (-dt * 12.0).exp();
        let target = self.sel as f32;
        let mut animating = false;
        if (target - self.scroll).abs() > 0.002 {
            self.scroll += (target - self.scroll) * k;
            animating = true;
        } else {
            self.scroll = target;
        }
        if self.bg_t < 1.0 {
            self.bg_t = (self.bg_t + dt * 3.0).min(1.0);
            animating = true;
        }
        let sel_game = self.selected();
        let sel_id = sel_game.map(|i| self.games[i].id.clone());
        if sel_id != self.bg_cur {
            self.bg_prev = self.bg_cur.take();
            self.bg_cur = sel_id;
            self.bg_t = 0.0;
        }
        if let Some(i) = sel_game {
            let c = self.games[i].sys().color;
            let t = 1.0 - (-dt * 6.0).exp();
            let a = lerp_rgb(self.accent, c, t);
            if (a[0] - self.accent[0]).abs() + (a[1] - self.accent[1]).abs() + (a[2] - self.accent[2]).abs() > 0.5 {
                animating = true;
            }
            self.accent = a;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                self.draw(ui, rect);
            });

        // Repintura sob demanda: a interface só se redesenha quando algo muda.
        // O controle e as threads de fundo acordam a interface sozinhos (request_repaint).
        let busy = animating
            || self.pad.active()
            || self.scan_rx.is_some()
            || self.detect_rx.is_some()
            || !self.queued.is_empty()
            || self.toast.is_some()
            || self.splash_t0.is_some()
            || self.store_prog.is_some()
            || self.setup_rx.is_some()
            || self.fw.is_some();
        let ms = if self.running.is_some() {
            if self.screen == Screen::Pause {
                16
            } else if ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
                33 // girando o círculo de carregamento
            } else {
                1000 // janela atrás do jogo: praticamente parada
            }
        } else if busy {
            16
        } else {
            250 // parado: só um "bater de coração" lento (relógio, segurança)
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let u = rect.height() / 1080.0;
        let painter = ui.painter().clone();
        let accent = to_u8(self.accent);

        for (id, a) in [
            (self.bg_prev.clone(), 1.0 - self.bg_t),
            (self.bg_cur.clone(), self.bg_t),
        ] {
            if let Some(id) = id {
                if a > 0.01 {
                    if let Some((t, sz)) = self.tex(&id) {
                        image_cover(&painter, t, sz, rect, Color32::from_white_alpha((70.0 * a) as u8));
                    }
                }
            }
        }
        grad_rect(
            &painter,
            rect,
            [
                rgba(accent, 70),
                Color32::from_rgba_unmultiplied(9, 9, 16, 150),
                Color32::from_rgba_unmultiplied(9, 9, 16, 235),
                Color32::from_rgba_unmultiplied(9, 9, 16, 215),
            ],
        );
        let dark = Color32::from_rgba_unmultiplied(9, 9, 16, 240);
        grad_rect(
            &painter,
            Rect::from_min_size(rect.min, Vec2::new(rect.width(), 170.0 * u)),
            [dark, dark, Color32::TRANSPARENT, Color32::TRANSPARENT],
        );

        self.draw_home(ui, &painter, rect, u, accent);
        match self.screen {
            Screen::Settings => self.draw_settings(ui, &painter, rect, u, accent),
            Screen::Store => self.draw_store(ui, &painter, rect, u, accent),
            Screen::Browser => self.draw_browser(ui, &painter, rect, u, accent),
            Screen::Osk => self.draw_osk(ui, &painter, rect, u, accent),
            Screen::GameMenu => self.draw_menu(ui, &painter, rect, u, accent),
            _ => {}
        }
        self.draw_hints(&painter, rect, u);

        if let Some((_, g)) = &self.fw {
            // barra de progresso do download (firmware/BIOS): o jogo abre sozinho no fim
            let pct = crate::firmware::progress_pct().min(100);
            let title = self.games.get(*g).map(|g| g.title.clone()).unwrap_or_default();
            let r = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.bottom() - 215.0 * u),
                Vec2::new(760.0 * u, 120.0 * u),
            );
            shadow(&painter, r, 24.0 * u, 140);
            painter.rect_filled(r, cr(24.0 * u), Color32::from_rgb(24, 24, 38));
            painter.rect_stroke(
                r,
                cr(24.0 * u),
                Stroke::new(1.5_f32, rgba(accent, 160)),
                StrokeKind::Inside,
            );
            text(
                &painter,
                Pos2::new(r.left() + 30.0 * u, r.top() + 34.0 * u),
                Align2::LEFT_CENTER,
                "Preparando o console (só na primeira vez)",
                bold(24.0 * u),
                Color32::WHITE,
            );
            text(
                &painter,
                Pos2::new(r.right() - 30.0 * u, r.top() + 34.0 * u),
                Align2::RIGHT_CENTER,
                &format!("{pct}%"),
                bold(24.0 * u),
                Color32::WHITE,
            );
            let bar = Rect::from_min_size(
                Pos2::new(r.left() + 30.0 * u, r.top() + 60.0 * u),
                Vec2::new(r.width() - 60.0 * u, 14.0 * u),
            );
            painter.rect_filled(bar, cr(7.0 * u), Color32::from_white_alpha(28));
            let fill = Rect::from_min_size(
                bar.min,
                Vec2::new((bar.width() * pct as f32 / 100.0).max(14.0 * u), bar.height()),
            );
            painter.rect_filled(fill, cr(7.0 * u), rgba(accent, 255));
            text(
                &painter,
                Pos2::new(r.left() + 30.0 * u, r.bottom() - 22.0 * u),
                Align2::LEFT_CENTER,
                &format!("{title} abre sozinho quando terminar"),
                reg(18.0 * u),
                Color32::from_gray(160),
            );
        }
        if let Some((msg, at)) = self.toast.clone() {
            if at.elapsed() < Duration::from_millis(3800) {
                let font = bold(24.0 * u);
                let w = text_width(&painter, &msg, &font) + 70.0 * u;
                let r = Rect::from_center_size(
                    Pos2::new(rect.center().x, rect.bottom() - 150.0 * u),
                    Vec2::new(w.min(rect.width() - 80.0 * u), 62.0 * u),
                );
                shadow(&painter, r, 31.0 * u, 120);
                painter.rect_filled(r, cr(31.0 * u), Color32::from_rgb(30, 30, 46));
                painter.rect_stroke(
                    r,
                    cr(31.0 * u),
                    Stroke::new(1.5_f32, rgba(accent, 160)),
                    StrokeKind::Inside,
                );
                text(&painter, r.center(), Align2::CENTER_CENTER, &msg, font, Color32::WHITE);
            } else {
                self.toast = None;
            }
        }

        if let Some(r) = &self.running {
            let title = self.games[r.game].title.clone();
            painter.rect_filled(rect, 0.0, Color32::from_rgb(8, 8, 15));
            let t = ui.input(|i| i.time);
            let glow_a = (40.0 + 25.0 * (t * 2.0).sin()) as u8;
            painter.circle_filled(
                Pos2::new(rect.center().x, rect.center().y - 70.0 * u),
                70.0 * u,
                rgba(accent, glow_a / 4),
            );
            spinner(
                &painter,
                Pos2::new(rect.center().x, rect.center().y - 70.0 * u),
                34.0 * u,
                t,
                rgba(accent, 255),
            );
            text(
                &painter,
                Pos2::new(rect.center().x, rect.center().y + 30.0 * u),
                Align2::CENTER_CENTER,
                &title,
                bold(54.0 * u),
                Color32::WHITE,
            );
            text(
                &painter,
                Pos2::new(rect.center().x, rect.center().y + 100.0 * u),
                Align2::CENTER_CENTER,
                "Jogando…  Segure SELECT + START (ou Ctrl+Alt+Q) para abrir o menu",
                reg(24.0 * u),
                Color32::from_gray(170),
            );
        }
        if self.screen == Screen::Pause {
            self.draw_pause(ui, &painter, rect, u, accent);
        }
        self.draw_splash(ui.ctx(), &painter, rect, u, accent);
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        let lr = Rect::from_min_size(
            Pos2::new(rect.left() + 56.0 * u, rect.top() + 34.0 * u),
            Vec2::splat(58.0 * u),
        );
        p.image(
            self.logo.id(),
            lr,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        text(
            p,
            Pos2::new(lr.right() + 16.0 * u, lr.center().y),
            Align2::LEFT_CENTER,
            "AURORA",
            bold(30.0 * u),
            Color32::WHITE,
        );

        if !self.updates.is_empty() {
            let n = self.updates.len();
            let msg = if n == 1 {
                "★ 1 atualização  (START)".to_string()
            } else {
                format!("★ {n} atualizações  (START)")
            };
            text(
                p,
                Pos2::new(rect.right() - 56.0 * u, lr.center().y + 42.0 * u),
                Align2::RIGHT_CENTER,
                &msg,
                bold(21.0 * u),
                Color32::from_rgb(255, 200, 90),
            );
        }
        let clock = chrono::Local::now().format("%H:%M").to_string();
        let cr_ = text(
            p,
            Pos2::new(rect.right() - 56.0 * u, lr.center().y),
            Align2::RIGHT_CENTER,
            &clock,
            bold(30.0 * u),
            Color32::WHITE,
        );
        let (dot, label) = match &self.pad.name {
            Some(n) => (Color32::from_rgb(80, 220, 120), n.chars().take(22).collect::<String>()),
            None => (Color32::from_gray(110), "Sem controle".to_string()),
        };
        let lr2 = text(
            p,
            Pos2::new(cr_.left() - 36.0 * u, lr.center().y),
            Align2::RIGHT_CENTER,
            &label,
            reg(19.0 * u),
            Color32::from_gray(180),
        );
        p.circle_filled(Pos2::new(lr2.left() - 14.0 * u, lr.center().y), 6.0 * u, dot);

        let view_l = rect.left() + 380.0 * u;
        let view_r = (rect.right() - 520.0 * u).max(view_l + 200.0);
        let clip = Rect::from_min_max(Pos2::new(view_l, rect.top()), Pos2::new(view_r, rect.top() + 140.0 * u));
        let tp = p.with_clip_rect(clip);
        let font = bold(23.0 * u);
        let pad_x = 26.0 * u;
        let mut x = 0.0;
        let mut spans = vec![];
        for t in &self.tabs {
            let w = text_width(p, &self.tab_label(*t), &font) + pad_x * 2.0;
            spans.push((x, w));
            x += w + 10.0 * u;
        }
        let (sx, sw) = spans[self.tab.min(spans.len() - 1)];
        let target = sx + sw / 2.0 - clip.width() / 2.0;
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        if (target - self.tab_scroll).abs() > 0.5 {
            self.tab_scroll += (target - self.tab_scroll) * (1.0 - (-dt * 12.0).exp());
        } else {
            self.tab_scroll = target;
        }
        let y = lr.center().y;
        let mut clicked = None;
        for (i, t) in self.tabs.clone().iter().enumerate() {
            let (tx, tw) = spans[i];
            let r = Rect::from_min_size(
                Pos2::new(clip.left() + tx - self.tab_scroll, y - 25.0 * u),
                Vec2::new(tw, 50.0 * u),
            );
            if !r.intersects(clip) {
                continue;
            }
            let selected = i == self.tab;
            if selected {
                let col = if self.focus_tabs {
                    Color32::WHITE
                } else {
                    rgba(accent, 235)
                };
                tp.rect_filled(r, cr(25.0 * u), col);
            }
            let tc = if selected {
                if self.focus_tabs {
                    Color32::from_rgb(15, 15, 25)
                } else {
                    Color32::WHITE
                }
            } else {
                Color32::from_gray(160)
            };
            text(
                &tp,
                r.center(),
                Align2::CENTER_CENTER,
                &self.tab_label(*t),
                font.clone(),
                tc,
            );
            if ui
                .interact(r.intersect(clip), egui::Id::new(("tab", i)), Sense::click())
                .clicked()
            {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            let d = i as i32 - self.tab as i32;
            self.change_tab(d);
        }
    }

    fn draw_home(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        self.draw_header(ui, p, rect, u, accent);

        if self.view.is_empty() {
            let c = Pos2::new(rect.center().x, rect.center().y - 20.0 * u);
            if self.scan_rx.is_some() && self.games.is_empty() {
                spinner(
                    p,
                    Pos2::new(c.x, c.y - 70.0 * u),
                    34.0 * u,
                    ui.input(|i| i.time),
                    rgba(accent, 255),
                );
                text(
                    p,
                    c,
                    Align2::CENTER_CENTER,
                    "Procurando seus jogos…",
                    bold(40.0 * u),
                    Color32::WHITE,
                );
            } else if self.games.is_empty() {
                text(
                    p,
                    Pos2::new(c.x, c.y - 40.0 * u),
                    Align2::CENTER_CENTER,
                    "Nenhum jogo por aqui ainda",
                    bold(48.0 * u),
                    Color32::WHITE,
                );
                text(
                    p,
                    Pos2::new(c.x, c.y + 20.0 * u),
                    Align2::CENTER_CENTER,
                    "Pressione A para escolher a pasta dos seus jogos",
                    reg(26.0 * u),
                    Color32::from_gray(180),
                );
                let r = Rect::from_center_size(Pos2::new(c.x, c.y + 110.0 * u), Vec2::new(380.0 * u, 76.0 * u));
                p.rect_filled(r, cr(38.0 * u), rgba(accent, 255));
                text(
                    p,
                    r.center(),
                    Align2::CENTER_CENTER,
                    "Adicionar pasta",
                    bold(28.0 * u),
                    Color32::WHITE,
                );
                if ui.interact(r, egui::Id::new("addfolder"), Sense::click()).clicked() {
                    self.add_folder(ui.ctx());
                }
            } else {
                let msg = if self.search.is_empty() {
                    "Nada nesta lista ainda"
                } else {
                    "Nenhum resultado"
                };
                text(
                    p,
                    c,
                    Align2::CENTER_CENTER,
                    msg,
                    bold(40.0 * u),
                    Color32::from_gray(200),
                );
            }
            self.draw_search(p, rect, u, accent);
            return;
        }

        let card_h = 430.0 * u;
        let card_w = card_h * 0.75;
        let gap = 30.0 * u;
        let cy = rect.top() + 410.0 * u;
        let cx = rect.center().x;
        let ids: Vec<(usize, f32)> = (0..self.view.len())
            .filter_map(|i| {
                let d = i as f32 - self.scroll;
                if d.abs() * (card_w + gap) < rect.width() / 2.0 + card_w {
                    Some((i, d))
                } else {
                    None
                }
            })
            .collect();
        if self.screen == Screen::Home {
            let wheel = ui.input(|i| i.smooth_scroll_delta);
            if wheel.y.abs() > 8.0 || wheel.x.abs() > 8.0 {
                let d: i32 = if wheel.y + wheel.x > 0.0 { -1 } else { 1 };
                let n = self.view.len() as i32;
                self.sel = (self.sel as i32 + d).clamp(0, n - 1) as usize;
            }
        }
        let mut sel_draw = None;
        for (i, d) in ids {
            let near = (1.0 - d.abs()).max(0.0);
            let scale = 1.0 + 0.16 * near;
            let x = cx + d * (card_w + gap) + d.clamp(-1.0, 1.0) * card_w * 0.08;
            let r = Rect::from_center_size(Pos2::new(x, cy), Vec2::new(card_w * scale, card_h * scale));
            // o quadro toma o formato da capa de cada console (em pé, quadrada ou deitada): nada é cortado
            let gid = self.games[self.view[i]].id.clone();
            let r = match self.tex(&gid) {
                Some((_, sz)) if is_box_art(sz) => {
                    let ar = sz.x / sz.y;
                    let size = if ar > r.width() / r.height() {
                        Vec2::new(r.width(), r.width() / ar)
                    } else {
                        Vec2::new(r.height() * ar, r.height())
                    };
                    Rect::from_center_size(r.center(), size)
                }
                _ => r,
            };
            if near > 0.5 {
                sel_draw = Some((i, r, near));
                continue;
            }
            self.draw_card(p, ui, i, r, 0.0, accent);
        }
        if let Some((i, r, near)) = sel_draw {
            self.draw_card(p, ui, i, r, near, accent);
        }

        if let Some(gi) = self.selected() {
            let g = self.games[gi].clone();
            let sys = g.sys();
            let x0 = rect.left() + 120.0 * u;
            let y0 = rect.top() + 735.0 * u;
            let tfont = bold(58.0 * u);
            let title = ellipsize(p, &g.title, &tfont, rect.width() - 520.0 * u);
            text(p, Pos2::new(x0, y0), Align2::LEFT_CENTER, &title, tfont, Color32::WHITE);
            let chip_font = bold(18.0 * u);
            let cw = text_width(p, sys.short, &chip_font) + 28.0 * u;
            let chip = Rect::from_min_size(Pos2::new(x0, y0 + 50.0 * u), Vec2::new(cw, 34.0 * u));
            p.rect_filled(chip, cr(17.0 * u), rgba(sys.color, 255));
            text(
                p,
                chip.center(),
                Align2::CENTER_CENTER,
                sys.short,
                chip_font,
                Color32::WHITE,
            );
            let meta = format!("{}  ·  {}  ·  {}", sys.name, ago(g.last_played), playtime(g.play_secs));
            text(
                p,
                Pos2::new(chip.right() + 18.0 * u, chip.center().y),
                Align2::LEFT_CENTER,
                &meta,
                reg(22.0 * u),
                Color32::from_gray(185),
            );

            let btn = Rect::from_min_size(Pos2::new(x0, y0 + 112.0 * u), Vec2::new(330.0 * u, 88.0 * u));
            let resp = ui.interact(btn, egui::Id::new("play"), Sense::click());
            glow(p, btn, 44.0 * u, accent);
            p.rect_filled(
                btn,
                cr(44.0 * u),
                if resp.hovered() {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(244, 244, 250)
                },
            );
            triangle(
                p,
                Pos2::new(btn.left() + 78.0 * u, btn.center().y),
                15.0 * u,
                rgba(accent, 255),
            );
            text(
                p,
                Pos2::new(btn.left() + 118.0 * u, btn.center().y),
                Align2::LEFT_CENTER,
                "JOGAR",
                bold(36.0 * u),
                Color32::from_rgb(14, 14, 24),
            );
            if resp.clicked() && self.screen == Screen::Home {
                self.launch(ui.ctx(), gi);
            }
            let fav = Rect::from_min_size(Pos2::new(btn.right() + 22.0 * u, btn.top()), Vec2::splat(88.0 * u));
            let fr = ui.interact(fav, egui::Id::new("fav"), Sense::click());
            p.rect_filled(
                fav,
                cr(44.0 * u),
                Color32::from_white_alpha(if fr.hovered() { 60 } else { 28 }),
            );
            star(
                p,
                fav.center(),
                24.0 * u,
                if g.favorite {
                    Color32::from_rgb(255, 205, 60)
                } else {
                    Color32::from_gray(150)
                },
            );
            if fr.clicked() && self.screen == Screen::Home {
                self.toggle_fav();
            }
            text(
                p,
                Pos2::new(rect.right() - 80.0 * u, y0 + 150.0 * u),
                Align2::RIGHT_CENTER,
                &format!("{} / {}", self.sel + 1, self.view.len()),
                bold(26.0 * u),
                Color32::from_gray(150),
            );
        }
        self.draw_search(p, rect, u, accent);
    }

    fn draw_search(&self, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        if self.search.is_empty() {
            return;
        }
        let s = format!("Busca: {}", self.search);
        let font = bold(26.0 * u);
        let w = text_width(p, &s, &font) + 56.0 * u;
        let r = Rect::from_min_size(
            Pos2::new(rect.left() + 56.0 * u, rect.top() + 130.0 * u),
            Vec2::new(w, 52.0 * u),
        );
        p.rect_filled(r, cr(26.0 * u), Color32::from_rgba_unmultiplied(20, 20, 34, 235));
        p.rect_stroke(
            r,
            cr(26.0 * u),
            Stroke::new(1.5_f32, rgba(accent, 200)),
            StrokeKind::Inside,
        );
        text(p, r.center(), Align2::CENTER_CENTER, &s, font, Color32::WHITE);
    }

    fn draw_card(&mut self, p: &egui::Painter, ui: &mut egui::Ui, vi: usize, r: Rect, near: f32, accent: [u8; 3]) {
        let gi = self.view[vi];
        let (id, title, sys, fav) = {
            let g = &self.games[gi];
            (g.id.clone(), g.title.clone(), g.sys(), g.favorite)
        };
        let rad = 18.0 * r.height() / 480.0;
        shadow(p, r, rad, if near > 0.5 { 150 } else { 90 });
        let dim = 1.0 - 0.38 * (1.0 - near);
        let tint = Color32::from_gray((255.0 * dim) as u8);
        p.rect_filled(r, cr(rad), Color32::from_rgb(22, 22, 34));
        match self.tex(&id) {
            Some((t, sz)) => {
                let ar = sz.x / sz.y;
                let rar = r.width() / r.height();
                if (ar / rar - 1.0).abs() < 0.3 {
                    rounded_image(p, t, sz, r, rad, tint);
                } else {
                    rounded_image(p, t, sz, r, rad, Color32::from_gray((55.0 * dim) as u8));
                    let fit = if ar > rar {
                        Vec2::new(r.width(), r.width() / ar)
                    } else {
                        Vec2::new(r.height() * ar, r.height())
                    };
                    p.image(
                        t,
                        Rect::from_center_size(r.center(), fit),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        tint,
                    );
                }
            }
            None => {
                let c = sys.color;
                grad_rect(
                    p,
                    r.shrink(2.0),
                    [rgba(c, 200), rgba(c, 90), rgba([10, 10, 20], 255), rgba(c, 60)],
                );
                let initials: String = title
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .filter(|c| c.is_alphanumeric())
                    .take(3)
                    .collect::<String>()
                    .to_uppercase();
                text(
                    p,
                    r.center(),
                    Align2::CENTER_CENTER,
                    &initials,
                    bold(r.height() * 0.22),
                    Color32::from_white_alpha((230.0 * dim) as u8),
                );
                let f = bold(r.height() * 0.055);
                let t = ellipsize(p, &title, &f, r.width() - 24.0);
                text(
                    p,
                    Pos2::new(r.center().x, r.bottom() - r.height() * 0.1),
                    Align2::CENTER_CENTER,
                    &t,
                    f,
                    Color32::from_white_alpha((220.0 * dim) as u8),
                );
            }
        }
        // a capa da caixa já traz o símbolo do console: a etiqueta ficaria em cima dele
        let boxed = self.tex(&id).is_some_and(|(_, sz)| is_box_art(sz));
        if !boxed && matches!(self.tabs.get(self.tab), Some(Tab::Home) | Some(Tab::Favs)) {
            let f = bold(r.height() * 0.04);
            let w = text_width(p, sys.short, &f) + r.height() * 0.045;
            let chip = Rect::from_min_size(
                r.left_top() + Vec2::splat(r.height() * 0.025),
                Vec2::new(w, r.height() * 0.07),
            );
            p.rect_filled(chip, cr(chip.height() / 2.0), rgba(sys.color, 235));
            text(p, chip.center(), Align2::CENTER_CENTER, sys.short, f, Color32::WHITE);
        }
        if fav {
            star(
                p,
                Pos2::new(r.right() - r.height() * 0.06, r.top() + r.height() * 0.06),
                r.height() * 0.035,
                Color32::from_rgb(255, 205, 60),
            );
        }
        if near > 0.5 {
            glow(p, r, rad, accent);
            p.rect_stroke(r, cr(rad), Stroke::new(3.5_f32, Color32::WHITE), StrokeKind::Outside);
        } else {
            p.rect_stroke(
                r,
                cr(rad),
                Stroke::new(1.0_f32, Color32::from_white_alpha(25)),
                StrokeKind::Inside,
            );
        }
        let resp = ui.interact(r, egui::Id::new(("card", vi)), Sense::click());
        if resp.clicked() && self.screen == Screen::Home {
            if self.sel == vi {
                self.launch(ui.ctx(), gi);
            } else {
                self.sel = vi;
            }
        }
    }

    fn draw_hints(&self, p: &egui::Painter, rect: Rect, u: f32) {
        let y = rect.bottom() - 52.0 * u;
        let mut x = rect.left() + 120.0 * u;
        let hints: &[(&str, &str)] = match self.screen {
            Screen::Home => &[
                ("A", "Jogar"),
                ("B", "Voltar"),
                ("Y", "Favorito"),
                ("X", "Opções"),
                ("SELECT", "Buscar"),
                ("LB", "Sistema anterior"),
                ("RB", "Próximo sistema"),
                ("START", "Config."),
            ],
            Screen::Store => &[("A", "Baixar e instalar"), ("Y", "Desinstalar"), ("B", "Voltar")],
            Screen::Settings => &[
                ("A", "Selecionar"),
                ("◄►", "Alterar"),
                ("B", "Voltar"),
                ("Y", "Limpar / desinstalar emulador"),
            ],
            Screen::Browser => &[
                ("A", "Abrir"),
                ("B", "Subir"),
                ("Y", "Usar pasta atual"),
                ("X", "Usar destacada"),
            ],
            Screen::Osk => &[
                ("A", "Digitar"),
                ("B", "Apagar"),
                ("X", "Espaço"),
                ("Y", "Maiúsculas"),
                ("START", "Concluir"),
            ],
            Screen::GameMenu => &[("A", "Selecionar"), ("◄►", "Alterar"), ("B", "Voltar")],
            Screen::Pause => &[("A", "Selecionar"), ("B", "Voltar ao jogo")],
        };
        for (b, l) in hints {
            let w = pad_button(p, Pos2::new(x, y), b, u);
            let r = text(
                p,
                Pos2::new(x + w + 10.0 * u, y),
                Align2::LEFT_CENTER,
                l,
                reg(20.0 * u),
                Color32::from_gray(190),
            );
            x = r.right() + 34.0 * u;
        }
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 240));
        let panel = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y - 10.0 * u),
            Vec2::new(1280.0 * u, 820.0 * u),
        );
        text(
            p,
            Pos2::new(panel.left(), panel.top() - 14.0 * u),
            Align2::LEFT_BOTTOM,
            "Configurações",
            bold(48.0 * u),
            Color32::WHITE,
        );
        let items = self.items();
        let row_h = 74.0 * u;
        let vis = ((panel.height() / row_h) as usize).max(3);
        let first = self
            .set_sel
            .saturating_sub(vis / 2)
            .min(items.len().saturating_sub(vis));
        let clip = p.with_clip_rect(panel.expand(40.0 * u));
        for (n, (item, label, val)) in items.iter().enumerate().skip(first).take(vis) {
            let r = Rect::from_min_size(
                Pos2::new(panel.left(), panel.top() + 10.0 * u + (n - first) as f32 * row_h),
                Vec2::new(panel.width(), row_h - 8.0 * u),
            );
            let sel = n == self.set_sel;
            clip.rect_filled(
                r,
                cr(16.0 * u),
                if sel {
                    rgba(accent, 70)
                } else {
                    Color32::from_white_alpha(12)
                },
            );
            if sel {
                clip.rect_stroke(
                    r,
                    cr(16.0 * u),
                    Stroke::new(2.5_f32, rgba(accent, 255)),
                    StrokeKind::Inside,
                );
            }
            let missing = matches!(item, Item::Emu(id) if self.cfg.emu_path(id).is_none());
            let lf = bold(25.0 * u);
            let lab = ellipsize(p, label, &lf, panel.width() * 0.5);
            text(
                &clip,
                Pos2::new(r.left() + 26.0 * u, r.center().y),
                Align2::LEFT_CENTER,
                &lab,
                lf,
                Color32::WHITE,
            );
            let vf = reg(20.0 * u);
            let v = ellipsize(p, val, &vf, panel.width() * 0.45);
            let col = if missing {
                Color32::from_rgb(255, 150, 90)
            } else {
                Color32::from_gray(175)
            };
            text(
                &clip,
                Pos2::new(r.right() - 26.0 * u, r.center().y),
                Align2::RIGHT_CENTER,
                &v,
                vf,
                col,
            );
            if ui.interact(r, egui::Id::new(("set", n)), Sense::click()).clicked() {
                self.set_sel = n;
                self.apply_settings(ui.ctx(), Act::Accept);
            }
        }
    }
}

/// A ação fecha a tela atual (START na Configuração, X nas Opções do jogo...)? Fechar toca o som de voltar, não o de abrir.
pub(crate) fn closes_screen(screen: Screen, a: Act) -> bool {
    matches!(
        (screen, a),
        (Screen::Settings, Act::Settings)
            | (Screen::Store, Act::Settings)
            | (Screen::Browser, Act::Settings)
            | (Screen::GameMenu, Act::Menu | Act::Settings)
            | (Screen::Osk, Act::Settings | Act::Search)
    )
}

fn screen_name(s: Screen) -> &'static str {
    match s {
        Screen::Home => "home",
        Screen::Settings => "settings",
        Screen::Browser => "browser",
        Screen::Osk => "osk",
        Screen::GameMenu => "gamemenu",
        Screen::Pause => "pause",
        Screen::Store => "store",
    }
}

fn parse_act(n: &str) -> Option<Act> {
    Some(match n.trim().to_lowercase().as_str() {
        "up" => Act::Up,
        "down" => Act::Down,
        "left" => Act::Left,
        "right" => Act::Right,
        "accept" => Act::Accept,
        "back" => Act::Back,
        "fav" => Act::Fav,
        "letter" => Act::Letter,
        "tabprev" => Act::TabPrev,
        "tabnext" => Act::TabNext,
        "pageup" => Act::PageUp,
        "pagedown" => Act::PageDown,
        "settings" => Act::Settings,
        "menu" => Act::Menu,
        "search" => Act::Search,
        _ => return None,
    })
}

/// Roteiro de botões para testes de ponta a ponta: AURORA_SCRIPT="right,down,settings,to:FPS,accept,back".
/// Uma ação a cada 8 quadros. "to:texto" desce na lista de Configurações até a linha que contém o texto.
/// Ao terminar registra "script done" no debug.log.
static WAIT_UNTIL: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
static HOTKEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// O próximo passo do roteiro é o atalho SELECT+START (valido com o jogo aberto).
fn script_wants_hotkey() -> bool {
    std::env::var("AURORA_SCRIPT").is_ok_and(|s| s.contains("hotkey"))
}

fn script_next(settings_item: Option<&str>, running: bool) -> Option<Act> {
    use std::sync::Mutex;
    static Q: Mutex<Option<(std::collections::VecDeque<String>, bool, u32)>> = Mutex::new(None);
    if WAIT_UNTIL.lock().ok()?.is_some_and(|t| Instant::now() < t) {
        return None;
    }
    let mut g = Q.lock().ok()?;
    let q = g.get_or_insert_with(|| {
        let list = std::env::var("AURORA_SCRIPT").unwrap_or_default();
        (
            list.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            std::env::var_os("AURORA_SCRIPT").is_none(),
            0,
        )
    });
    while let Some(tok) = q.0.front().cloned() {
        if let Some(want) = tok.strip_prefix("to:") {
            let here = settings_item.unwrap_or("");
            if here.to_lowercase().contains(&want.to_lowercase()) || q.2 > 80 {
                q.0.pop_front();
                q.2 = 0;
                continue;
            }
            q.2 += 1;
            return Some(Act::Down);
        }
        if tok == "hotkey" {
            if !running {
                return None; // espera o jogo abrir
            }
            q.0.pop_front();
            HOTKEY.store(true, std::sync::atomic::Ordering::SeqCst);
            return None;
        }
        q.0.pop_front();
        if tok == "wait" {
            // um passo sem apertar nada, por tempo de relógio (o menu em jogo ignora botões por 0,7 s)
            *WAIT_UNTIL.lock().ok()? = Some(std::time::Instant::now() + Duration::from_millis(250));
            return None;
        }
        if let Some(a) = parse_act(&tok) {
            return Some(a);
        }
    }
    if !q.1 {
        q.1 = true;
        paths::dbg("script done");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_names_map_to_every_button() {
        for n in [
            "up", "down", "left", "right", "accept", "back", "fav", "letter", "tabprev", "tabnext", "pageup",
            "pagedown", "settings", "menu", "search",
        ] {
            assert!(parse_act(n).is_some(), "{n}");
        }
        assert!(parse_act("xyz").is_none());
    }

    #[test]
    fn leaving_a_screen_with_the_same_button_that_opens_it_sounds_like_going_back() {
        use crate::sound::{sfx_for, Sfx};
        let is = |s: Sfx, n: &str| format!("{s:?}") == n;
        // START abre a Configuração (som de abrir) e START dentro dela fecha (som de voltar)
        assert!(!closes_screen(Screen::Home, Act::Settings));
        assert!(is(
            sfx_for(Act::Settings, closes_screen(Screen::Home, Act::Settings)),
            "Open"
        ));
        assert!(closes_screen(Screen::Settings, Act::Settings));
        assert!(is(
            sfx_for(Act::Settings, closes_screen(Screen::Settings, Act::Settings)),
            "Back"
        ));
        // X abre as Opções do jogo e fecha de novo
        assert!(!closes_screen(Screen::Home, Act::Menu));
        assert!(closes_screen(Screen::GameMenu, Act::Menu));
        // dentro de Configurações, X/SELECT não fecham nada
        assert!(!closes_screen(Screen::Settings, Act::Menu) && !closes_screen(Screen::Settings, Act::Search));
        // B é sempre "voltar" por si só
        assert!(is(sfx_for(Act::Back, false), "Back"));
    }
}
