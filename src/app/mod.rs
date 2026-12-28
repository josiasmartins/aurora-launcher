//! O aplicativo: estado, telas, biblioteca e laço principal.
use crate::covers::{CoverEvent, Downloader, Job, Loader};
use crate::covers3d::Downloader3d;
use crate::input::{Act, Pad};
use crate::library::{self, Game};
use crate::systems::{self, System};
use crate::ui::*;
use crate::{cloud, config::Config, emulators, paths, winutil};
use crossbeam_channel::{unbounded, Receiver, Sender};
use egui::{
    Align2, Color32, Context, Event, Key, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
    ViewportCommand,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod actions;
mod bios;
mod browser;
mod cloud_sync;
mod details_view;
mod draw;
mod events;
mod game_menu;
mod launch;
mod maintenance;
mod music;
mod osk;
mod runtime;
mod script;
mod selfupdate;
mod splash;
mod store;
mod tour;
mod tour_maps;
mod update;

pub(crate) use actions::{icon_of, section_of};
pub(crate) use browser::{BrowseMode, Browser, FolderFor};
pub(crate) use script::*;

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
    Details,
    Pause,
    Store,
    Update,
    Runtime,
    Bios,
    Tour,
}

#[derive(Clone, PartialEq)]
pub(crate) enum Item {
    Stats,
    Cover3d,
    GameMusic,
    GfxUltra,
    GfxScale,
    GfxBackend,
    GfxVsync,
    Store,
    Player(usize),
    Update(usize),
    CloudProvider,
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
    Tour,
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
    /// O foco está no botão de atualização do topo da tela inicial.
    pub(crate) focus_upd: bool,
    pub(crate) search: String,
    pub(crate) screen: Screen,
    pub(crate) set_sel: usize,
    pub(crate) scan_rx: Option<Receiver<Vec<Game>>>,
    pub(crate) detect_rx: Option<Receiver<HashMap<String, String>>>,
    pub(crate) cover_rx: Receiver<CoverEvent>,
    pub(crate) downloader: Downloader,
    pub(crate) downloader3d: Downloader3d,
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
    pub(crate) details: crate::details::Shared,
    pub(crate) det_game: usize,
    pub(crate) det_scroll: f32,
    pub(crate) det_log: String,
    pub(crate) mus_want: Option<String>,
    pub(crate) mus_since: Instant,
    pub(crate) mus_playing: Option<String>,
    pub(crate) mus_boot: Instant,
    pub(crate) pause_sel: usize,
    pub(crate) pause_at: Instant,
    pub(crate) exit_tx: crossbeam_channel::Sender<()>,
    pub(crate) exit_rx: Receiver<()>,
    pub(crate) sig_rx: Receiver<()>,
    pub(crate) running_flag: Arc<AtomicBool>,
    /// PID do Mesen em primeiro plano a quem o controle vira teclado (0 = ponte desligada).
    /// Última vez que o menu em jogo foi reafirmado por cima de tudo.
    pub(crate) top_at: Instant,
    pub(crate) menu_checks: u32,
    pub(crate) bridge_pid: Arc<std::sync::atomic::AtomicU32>,
    pub(crate) cloud_tx: crossbeam_channel::Sender<String>,
    pub(crate) cloud_rx: Receiver<String>,
    pub(crate) relaunch_tx: crossbeam_channel::Sender<usize>,
    pub(crate) relaunch_rx: Receiver<usize>,
    pub(crate) profile_tx: crossbeam_channel::Sender<(String, String)>,
    pub(crate) profile_rx: Receiver<(String, String)>,
    pub(crate) closing: bool,
    pub(crate) quiet_until: Option<Instant>,
    /// Só o teclado está em uso: os avisos mostram teclas em vez de botões.
    pub(crate) keyboard: bool,
    /// Cartão aberto em "Como usar o Aurora".
    pub(crate) tour_page: usize,
    pub(crate) cloud_check: Instant,
    pub(crate) cloud_live_last: Instant,
    pub(crate) cloud_live_busy: Arc<AtomicBool>,
    pub(crate) cloud_boot: bool,
    pub(crate) cloud_login_told: bool,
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
    pub(crate) app_upd: Option<selfupdate::AppUpd>,
    pub(crate) runtime: Option<runtime::Runtime>,
    pub(crate) bios: Option<bios::Bios>,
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

pub(crate) fn ago(ts: u64) -> String {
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

pub(crate) fn playtime(s: u64) -> String {
    if s < 60 {
        "0 h jogadas".into()
    } else if s < 3600 {
        format!("{} min jogados", s / 60)
    } else {
        format!("{:.1} h jogadas", s as f32 / 3600.0)
    }
}

/// Proporção de uma caixa de jogo (de PSP, em pé, a SNES/N64, deitada). Fora disso é ícone ou logo.
pub(crate) fn is_box_art(size: Vec2) -> bool {
    (0.5..1.6).contains(&(size.x / size.y))
}

/// A fonte de ícones do Windows foi achada (só então as Configurações desenham os ícones).
pub(crate) static ICONS_OK: AtomicBool = AtomicBool::new(false);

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
    // ícones das Configurações (fonte de ícones do próprio Windows); sem ela as linhas ficam só com o texto
    if let Some(d) = load("segmdl2.ttf").or_else(|| load("SegoeIcons.ttf")) {
        fonts
            .font_data
            .insert("icons".into(), egui::FontData::from_owned(d).into());
        fonts
            .families
            .insert(egui::FontFamily::Name("icons".into()), vec!["icons".to_string()]);
        ICONS_OK.store(true, Ordering::Relaxed);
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
    pub(crate) fn new(cc: &eframe::CreationContext<'_>) -> App {
        let ctx = cc.egui_ctx.clone();
        setup_fonts(&ctx);
        let mut vis = egui::Visuals::dark();
        vis.panel_fill = BG;
        ctx.set_visuals(vis);

        let logo_img = image::load_from_memory(include_bytes!("../../assets/icon256.png"))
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
        let bridge_pid = Arc::new(std::sync::atomic::AtomicU32::new(0));
        events::spawn_watcher(ctx.clone(), sig_tx, running_flag.clone(), bridge_pid.clone());
        if cfg.cloud_dir.is_none() {
            cfg.cloud_dir = crate::cloud::detect_drive();
            cfg.save();
        }
        let games = library::load();
        let (ev_tx, cover_rx) = unbounded();
        let downloader3d = Downloader3d::start(ev_tx.clone(), ctx.clone());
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
            focus_upd: false,
            search: String::new(),
            screen: Screen::Home,
            set_sel: 0,
            scan_rx: None,
            detect_rx: None,
            cover_rx,
            downloader,
            downloader3d,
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
            details: Default::default(),
            det_game: 0,
            det_scroll: 0.0,
            det_log: String::new(),
            mus_want: None,
            mus_since: Instant::now(),
            mus_playing: None,
            mus_boot: Instant::now(),
            pause_sel: 0,
            pause_at: Instant::now(),
            exit_tx,
            exit_rx,
            sig_rx,
            running_flag,
            bridge_pid,
            top_at: Instant::now(),
            menu_checks: 0,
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
            tour_page: 0,
            keyboard: false, // definido logo abaixo, quando já se sabe os controles
            cloud_check: Instant::now(),
            cloud_live_last: Instant::now(),
            cloud_live_busy: Arc::new(AtomicBool::new(false)),
            cloud_boot: false,
            cloud_login_told: false,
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
            app_upd: None,
            runtime: None,
            bios: None,
            store_prog: None,
            store_rx: None,
            store_err: HashMap::new(),
            splash_t0: None,
            splash_skip: None,
        };
        app.rebuild_tabs();
        app.rebuild_view(None);
        // sem controle ligado, os avisos já abrem com as teclas; depois seguem o último aparelho usado
        app.keyboard = app.pad.pads.is_empty();
        paths::dbg(if app.keyboard {
            "input: keyboard"
        } else {
            "input: gamepad"
        });
        if app.cfg.window_fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            paths::dbg("fullscreen on start");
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

    pub(crate) fn queue_covers(&mut self) {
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
        self.queue_covers_3d();
    }

    /// Capas em 3D prontas: só quando a opção está ligada e só dos consoles que têm fonte.
    pub(crate) fn queue_covers_3d(&mut self) {
        if !self.cfg.cover_3d {
            return;
        }
        for g in &self.games {
            let k = crate::covers3d::key(&g.id);
            if crate::covers3d::supported(&g.system)
                && !self.ready.contains(&k)
                && !self.queued.contains(&k)
                && !crate::covers3d::recently_missing(&g.id)
            {
                self.queued.insert(k);
                paths::dbg(&format!("capa 3D: buscando {} ({})", g.title, g.system));
                self.downloader3d.enqueue(crate::covers3d::Job::from_game(g));
            }
        }
    }

    pub(crate) fn poll_background(&mut self, ctx: &Context) {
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
            if id.ends_with(".3d2") {
                paths::dbg(&format!("capa 3D: textura carregada {id}"));
            }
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

    pub(crate) fn tab_label(&self, t: Tab) -> String {
        match t {
            Tab::Home => "Início".into(),
            Tab::Favs => "Favoritos".into(),
            Tab::Sys(s) => s.name.to_string(),
        }
    }

    pub(crate) fn change_tab(&mut self, delta: i32) {
        let n = self.tabs.len() as i32;
        self.tab = (self.tab as i32 + delta).rem_euclid(n) as usize;
        self.sel = 0;
        self.scroll = 0.0;
        self.rebuild_view(None);
    }

    pub(crate) fn toggle_fav(&mut self) {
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

    pub(crate) fn jump_letter(&mut self) {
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

    pub(crate) fn tex(&mut self, id: &str) -> Option<(egui::TextureId, Vec2)> {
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
