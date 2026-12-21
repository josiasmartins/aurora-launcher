//! Telas extras: navegador de pastas, teclado virtual, menu do jogo, menu em jogo, backup na nuvem.
use crate::app::{App, Screen};
use crate::covers::Job;
use crate::input::Act;
use crate::systems;
use crate::ui::*;
use crate::{cloud, emulators, library, paths, winutil};
use crossbeam_channel::Sender;
use egui::{Align2, Color32, Context, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum FolderFor {
    Roms,
    Cloud,
}

#[derive(Clone, Copy, PartialEq)]
pub enum BrowseMode {
    Folder(FolderFor),
    Exe(&'static str),
}

pub struct Browser {
    pub mode: BrowseMode,
    pub cwd: Option<PathBuf>,
    /// (rótulo, caminho, é pasta). O primeiro item (com cwd definido) é "Subir".
    pub entries: Vec<(String, Option<PathBuf>, bool)>,
    pub sel: usize,
}

impl Browser {
    pub fn new() -> Browser {
        Browser {
            mode: BrowseMode::Folder(FolderFor::Roms),
            cwd: None,
            entries: vec![],
            sel: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum MI {
    Play,
    Fav,
    GfxMode,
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

const OSK_ROWS: [&str; 4] = ["ABCDEFGHIJ", "KLMNOPQRST", "UVWXYZ0123", "456789 .-'"];

/// Observa o controle (Select+Start / Guide) e o teclado (Ctrl+Alt+Q) enquanto um jogo roda.
/// Usa XInput direto: a leitura do gilrs só funciona com o Aurora em primeiro plano.
pub fn spawn_watcher(ctx: Context, tx: Sender<()>, running: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut latched = false;
        let mut conn = [true; 4];
        let mut next_scan = Instant::now();
        let mut last = 0u32;
        let mut pad_at: Option<Instant> = None;
        loop {
            // controle em uso: o ponteiro some (alguns programas movem o mouse junto com o analógico)
            if winutil::xinput_active(&conn) {
                pad_at = Some(Instant::now());
            }
            if pad_at.is_some_and(|t| t.elapsed() < Duration::from_millis(600)) {
                winutil::park_pointer();
            }
            if running.load(Ordering::Relaxed) {
                // jogo aberto: procura o atalho do menu (Select+Start / Guide / Ctrl+Alt+Q)
                std::thread::sleep(Duration::from_millis(30));
                let b = winutil::xinput_buttons();
                let combo = (b & 0x0030) == 0x0030 || (b & 0x0400) != 0 || winutil::menu_hotkey_down();
                if combo && !latched {
                    latched = true;
                    winutil::bring_to_front();
                    let _ = tx.send(());
                    ctx.request_repaint();
                }
                if !combo {
                    latched = false;
                }
                continue;
            }
            latched = false;
            // Aurora aberto: acorda a interface só quando o controle muda (assim ela pode ficar parada sem gastar CPU/GPU)
            let any = conn.iter().any(|c| *c);
            std::thread::sleep(Duration::from_millis(if any { 12 } else { 700 }));
            let rescan = Instant::now() >= next_scan;
            if rescan {
                next_scan = Instant::now() + Duration::from_secs(2);
            }
            let m = winutil::xinput_poll(&mut conn, rescan);
            if m != last {
                last = m;
                ctx.request_repaint();
            }
        }
    });
}

impl App {
    // ---------------- eventos em segundo plano ----------------
    pub(crate) fn poll_events(&mut self, ctx: &Context) {
        self.poll_store();
        while self.sig_rx.try_recv().is_ok() {
            if self.running.is_some() {
                self.screen = Screen::Pause;
                self.pause_sel = 0;
                self.pause_at = Instant::now();
            }
        }
        if self.exit_rx.try_recv().is_ok() {
            self.handle_exit(ctx);
        }
        while let Ok((name, xuid)) = self.profile_rx.try_recv() {
            self.cfg.xenia_profiles.insert(name, xuid);
            self.cfg.save();
        }
        if let Some((result, game)) = self.fw.as_ref().and_then(|(r, g)| r.try_recv().ok().map(|x| (x, *g))) {
            self.fw = None;
            match result {
                Ok(()) => {
                    let _ = self.relaunch_tx.send(game);
                }
                Err(e) => self.toast(e),
            }
        }
        if self.setup_rx.as_ref().is_some_and(|r| r.try_recv().is_ok()) {
            self.setup_rx = None;
            while let Ok((name, xuid)) = self.profile_rx.try_recv() {
                self.cfg.xenia_profiles.insert(name, xuid);
                self.cfg.save();
            }
            if let Some(i) = self.pending_launch.take() {
                // o perfil chega antes (mesma ordem de envio)
                let _ = self.relaunch_tx.send(i);
            }
        }
        if let Some((ups, base)) = self.updates_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.updates_rx = None;
            if !base.is_empty() {
                self.cfg.known_versions.extend(base);
                self.cfg.save();
            }
            if let Some(u) = ups.first() {
                self.toast(if ups.len() == 1 {
                    format!("Nova versão: {} {} — veja em Configurações", u.name, u.tag)
                } else {
                    format!("{} atualizações disponíveis — veja em Configurações", ups.len())
                });
            }
            self.updates = ups;
        }
        while let Ok(i) = self.relaunch_rx.try_recv() {
            self.closing = false;
            self.skip_kill = true;
            self.launch(ctx, i);
        }
        while let Ok(m) = self.cloud_rx.try_recv() {
            self.toast(m);
        }
        // ao abrir: puxa da nuvem o que for mais novo e envia o que só existe aqui (tudo automático)
        if !self.cloud_boot && self.cfg.cloud_auto && self.cloud_target().is_some() && self.running.is_none() {
            self.cloud_boot = true;
            self.cloud_sync_all();
        }
        // conecta sozinho assim que o OneDrive aparecer
        if self.cfg.cloud_dir.as_ref().is_none_or(|p| !p.is_dir())
            && self.cloud_check.elapsed() > Duration::from_secs(5)
        {
            self.cloud_check = Instant::now();
            if let Some(d) = cloud::detect_drive() {
                self.cfg.cloud_dir = Some(d);
                self.cfg.save();
                self.toast("OneDrive conectado");
            }
        }
    }

    fn handle_exit(&mut self, ctx: &Context) {
        let Some(r) = self.running.take() else { return };
        self.running_flag.store(false, Ordering::Relaxed);
        self.quiet_until = Some(std::time::Instant::now() + Duration::from_millis(1500));
        let secs = r.since.elapsed().as_secs();
        paths::dbg(&format!("exited after {secs}s"));
        if let Some(g) = self.games.get_mut(r.game) {
            g.last_played = crate::app::now_secs();
            if secs > 10 {
                g.play_secs += secs;
            }
        }
        library::save(&self.games);
        let keep = self.selected_id();
        self.rebuild_view(keep);
        if self.screen == Screen::Pause {
            self.screen = Screen::Home;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // instância isolada (testes): o "emulador" de mentira roda ~2 s
        let min_run = if std::env::var_os("AURORA_DATA").is_some() {
            1
        } else {
            4
        };
        if secs < min_run {
            let why = if r.emu == "vita3k" {
                crate::vita::failure_reason(&r.exe)
            } else {
                None
            };
            self.toast(why.unwrap_or_else(|| {
                "O emulador fechou logo ao abrir. Verifique o caminho em Configurações.".to_string()
            }));
        } else if self.cfg.cloud_auto
            && self.cloud_target().is_some()
            && self.games.get(r.game).is_some_and(|g| g.cloud_on())
        {
            let gr = self.game_ref(r.game);
            self.cloud_job(false, vec![(r.emu.to_string(), r.exe.clone(), gr)], false);
        }
    }

    // ---------------- loja de emuladores ----------------
    pub(crate) fn open_store(&mut self, ctx: &Context) {
        self.screen = Screen::Store;
        self.store_sel = 0;
        for (id, r) in crate::store::load_cache() {
            if !matches!(self.store_info.get(&id), Some(Ok(_))) {
                self.store_info.insert(id, Ok(r));
            }
        }
        let need: Vec<usize> = crate::store::PKGS
            .iter()
            .enumerate()
            .filter(|(_, p)| !matches!(self.store_info.get(p.id), Some(Ok(_))))
            .map(|(i, _)| i)
            .collect();
        if self.store_info_rx.is_none() && !need.is_empty() {
            let (tx, rx) = crossbeam_channel::unbounded();
            self.store_info_rx = Some(rx);
            for i in &need {
                self.store_info.remove(crate::store::PKGS[*i].id);
            }
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for i in need {
                    let p = &crate::store::PKGS[i];
                    let _ = tx.send((p.id.to_string(), crate::store::fetch_release(p)));
                    ctx.request_repaint();
                }
            });
        }
    }

    pub(crate) fn poll_store(&mut self) {
        if let Some(rx) = &self.store_info_rx {
            loop {
                match rx.try_recv() {
                    Ok((id, r)) => {
                        if let Ok(rel) = &r {
                            crate::store::save_cache(&id, rel);
                        }
                        self.store_info.insert(id, r);
                    }
                    Err(crossbeam_channel::TryRecvError::Empty) => break,
                    Err(_) => {
                        self.store_info_rx = None;
                        break;
                    }
                }
            }
        }
        if let Some((id, r)) = self.uninstall_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.uninstall_rx = None;
            let name = crate::emulators::by_id(&id).map_or("Emulador", |e| e.name);
            match r {
                Ok(()) => {
                    self.cfg.emu_manual.remove(&id);
                    self.cfg.emu_found.remove(&id);
                    self.cfg.known_versions.remove(&id);
                    self.updates.retain(|u| u.id != id);
                    self.cfg.save();
                    self.toast(format!("{name} desinstalado ✓ — saves guardados na nuvem"));
                }
                Err(e) => self.toast(format!("{name}: {e}")),
            }
        }
        let mut done = None;
        if let Some(rx) = &self.store_rx {
            if let Ok(m) = rx.try_recv() {
                done = Some(m);
            }
        }
        if let Some((id, r)) = done {
            self.store_rx = None;
            self.store_prog = None;
            let name = crate::store::PKGS
                .iter()
                .find(|p| p.id == id)
                .map_or("Emulador", |p| p.name);
            match r {
                Ok(exe) => {
                    if let Some(Ok(rel)) = self.store_info.get(&id) {
                        self.cfg.known_versions.insert(id.clone(), rel.tag.clone());
                    }
                    self.updates.retain(|u| u.id != id);
                    self.cfg
                        .emu_manual
                        .insert(id.clone(), exe.to_string_lossy().to_string());
                    self.cfg.save();
                    self.store_err.remove(&id);
                    self.toast(format!("{name} instalado ✓ — pronto para usar"));
                    // PC novo: o emulador acabou de chegar, traz da nuvem os saves que já existem
                    if self.cfg.cloud_auto {
                        self.cloud_sync_all();
                    }
                    let ctx = self.ctx.clone();
                    self.setup_accounts(&ctx);
                }
                Err(e) => {
                    self.toast(format!("{name}: {e}"));
                    self.store_err.insert(id, e);
                }
            }
        }
    }

    /// Desinstalar um emulador da Loja: pede confirmação, envia os saves para a nuvem e só então apaga a pasta.
    pub(crate) fn ask_uninstall(&mut self, id: &'static str) {
        let name = crate::emulators::by_id(id).map_or(id, |e| e.name);
        let Some(exe) = self.cfg.emu_path(id) else {
            self.toast(format!("{name} não está instalado"));
            return;
        };
        if !crate::store::is_managed(&exe) {
            self.toast(format!(
                "{name} foi instalado fora da Loja ({}): desinstale pelo Windows",
                exe.display()
            ));
            return;
        }
        if self.running.is_some() || self.store_prog.is_some() || self.uninstall_rx.is_some() {
            self.toast("Aguarde o jogo ou a instalação terminar");
            return;
        }
        let confirmed = self
            .uninstall_ask
            .as_ref()
            .is_some_and(|(a, t)| a == id && t.elapsed() < Duration::from_secs(8));
        if !confirmed {
            self.uninstall_ask = Some((id.to_string(), Instant::now()));
            self.toast(format!(
                "Desinstalar {name}? Aperte Y de novo para confirmar — os saves vão para a nuvem antes"
            ));
            return;
        }
        self.uninstall_ask = None;
        let Some(root) = crate::store::managed_root(&exe) else {
            return;
        };
        // todos os jogos desse emulador: os saves que moram dentro da pasta precisam estar na nuvem
        let jobs: Vec<(String, PathBuf, cloud::GameRef)> = (0..self.games.len())
            .filter(|&i| self.emu_for(i).is_some_and(|(e, _)| e == id))
            .map(|i| (id.to_string(), exe.clone(), self.game_ref(i)))
            .collect();
        let target = self.cloud_target();
        let has_saves = cloud::save_dirs(id, &exe).iter().any(|(_, p)| {
            p.starts_with(&root)
                && walkdir::WalkDir::new(p)
                    .into_iter()
                    .flatten()
                    .any(|e| e.file_type().is_file())
        });
        if has_saves && target.is_none() {
            self.toast(format!(
                "Conecte o OneDrive antes: há saves do {name} que só existem aqui"
            ));
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        self.uninstall_rx = Some(rx);
        self.toast(format!("Desinstalando {name}…"));
        let (id, ctx) = (id.to_string(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut result = Ok(());
            if let Some(t) = &target {
                for (e, x, g) in &jobs {
                    if let Err(err) = cloud::backup_game(t, e, x, g) {
                        result = Err(format!("os saves não foram para a nuvem ({err}); nada foi apagado"));
                        break;
                    }
                }
            }
            if result.is_ok() {
                result = std::fs::remove_dir_all(&root).map_err(|e| format!("não consegui apagar a pasta: {e}"));
            }
            let _ = tx.send((id, result));
            ctx.request_repaint();
        });
    }

    pub(crate) fn apply_store(&mut self, ctx: &Context, a: Act) {
        let n = crate::store::PKGS.len();
        match a {
            Act::Up => self.store_sel = (self.store_sel + n - 1) % n,
            Act::Down => self.store_sel = (self.store_sel + 1) % n,
            Act::PageUp => self.store_sel = self.store_sel.saturating_sub(5),
            Act::PageDown => self.store_sel = (self.store_sel + 5).min(n - 1),
            Act::Back | Act::Settings => self.screen = Screen::Settings,
            Act::Fav => self.ask_uninstall(crate::store::PKGS[self.store_sel].id),
            Act::Accept => {
                let p = &crate::store::PKGS[self.store_sel];
                if self.store_prog.is_some() {
                    self.toast("Aguarde: já existe uma instalação em andamento.");
                    return;
                }
                if let Some(exe) = self.cfg.emu_path(p.id) {
                    if !crate::store::is_managed(&exe) {
                        self.toast(format!("{} já está instalado em {}", p.name, exe.display()));
                        return;
                    }
                }
                let rel = match self.store_info.get(p.id) {
                    Some(Ok(r)) => r.clone(),
                    Some(Err(_)) => {
                        self.open_store(ctx);
                        self.screen = Screen::Store;
                        self.toast("Tentando conectar de novo…");
                        return;
                    }
                    None => {
                        self.toast("Consultando a versão mais recente…");
                        return;
                    }
                };
                let prog = Arc::new(crate::store::Progress::default());
                self.store_prog = Some((p.id.to_string(), prog.clone()));
                self.store_err.remove(p.id);
                let (tx, rx) = crossbeam_channel::unbounded();
                self.store_rx = Some(rx);
                let ctx2 = ctx.clone();
                let sel = self.store_sel;
                std::thread::spawn(move || {
                    let p = &crate::store::PKGS[sel];
                    let tick = || ctx2.request_repaint();
                    let r = crate::store::install(p, &rel, &prog, &tick);
                    let _ = tx.send((p.id.to_string(), r));
                    ctx2.request_repaint();
                });
            }
            _ => {}
        }
    }

    pub(crate) fn draw_store(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 252));
        let panel = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y - 10.0 * u),
            Vec2::new(1280.0 * u, 820.0 * u),
        );
        text(
            p,
            Pos2::new(panel.left(), panel.top() - 14.0 * u),
            Align2::LEFT_BOTTOM,
            "Loja de emuladores",
            bold(48.0 * u),
            Color32::WHITE,
        );
        text(
            p,
            Pos2::new(panel.right(), panel.top() - 22.0 * u),
            Align2::RIGHT_BOTTOM,
            "Versões oficiais, direto da fonte de cada projeto",
            reg(20.0 * u),
            Color32::from_gray(150),
        );
        let row_h = 76.0 * u;
        let vis = ((panel.height() / row_h) as usize).max(3);
        let total = crate::store::PKGS.len();
        let first = self.store_sel.saturating_sub(vis / 2).min(total.saturating_sub(vis));
        let clip = p.with_clip_rect(panel.expand(40.0 * u));
        for pk in crate::store::PKGS.iter() {
            if !self.store_icons.contains_key(pk.id) {
                if let Ok(img) = image::load_from_memory(pk.icon) {
                    let rgba = img.to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    );
                    let h = ui
                        .ctx()
                        .load_texture(format!("emu_{}", pk.id), ci, egui::TextureOptions::LINEAR);
                    self.store_icons.insert(pk.id, h);
                }
            }
        }
        for (n, pk) in crate::store::PKGS.iter().enumerate().skip(first).take(vis) {
            let r = Rect::from_min_size(
                Pos2::new(panel.left(), panel.top() + 10.0 * u + (n - first) as f32 * row_h),
                Vec2::new(panel.width(), row_h - 8.0 * u),
            );
            let sel = n == self.store_sel;
            clip.rect_filled(
                r,
                cr(16.0 * u),
                if sel {
                    rgba(accent, 70)
                } else {
                    Color32::from_white_alpha(12)
                },
            );
            let busy = self
                .store_prog
                .as_ref()
                .filter(|(id, _)| id == pk.id)
                .map(|(_, pr)| pr.clone());
            let mut vcol = Color32::from_gray(175);
            let status = if let Some(pr) = &busy {
                let d = pr.done.load(Ordering::Relaxed) as f32;
                let t = pr.total.load(Ordering::Relaxed).max(1) as f32;
                match pr.phase.load(Ordering::Relaxed) {
                    0 => {
                        let f = (d / t).clamp(0.0, 1.0);
                        let bar = Rect::from_min_size(r.min, Vec2::new(r.width() * f, r.height()));
                        clip.rect_filled(bar, cr(16.0 * u), rgba(accent, 90));
                        vcol = Color32::WHITE;
                        format!(
                            "Baixando {:.0}%  ({:.0}/{:.0} MB)",
                            f * 100.0,
                            d / 1048576.0,
                            t / 1048576.0
                        )
                    }
                    1 => {
                        vcol = Color32::WHITE;
                        "Verificando…".to_string()
                    }
                    _ => {
                        vcol = Color32::WHITE;
                        "Instalando…".to_string()
                    }
                }
            } else if let Some(e) = self.store_err.get(pk.id) {
                vcol = Color32::from_rgb(255, 150, 90);
                format!("Falhou: {e} — A para tentar de novo")
            } else if let Some(exe) = self.cfg.emu_path(pk.id) {
                vcol = Color32::from_rgb(120, 230, 150);
                if crate::store::is_managed(&exe) {
                    match self.store_info.get(pk.id) {
                        Some(Ok(rel)) => format!(
                            "Instalado ✓  •  A = atualizar ({})",
                            rel.tag.chars().take(14).collect::<String>()
                        ),
                        _ => "Instalado ✓".to_string(),
                    }
                } else {
                    "Já instalado no PC ✓".to_string()
                }
            } else {
                match self.store_info.get(pk.id) {
                    Some(Ok(rel)) => format!("A = Baixar e instalar  •  {:.0} MB", rel.size as f32 / 1048576.0),
                    Some(Err(e)) => {
                        vcol = Color32::from_rgb(255, 150, 90);
                        format!("{e}  •  A = tentar de novo")
                    }
                    None => "Consultando…".to_string(),
                }
            };
            if sel {
                clip.rect_stroke(
                    r,
                    cr(16.0 * u),
                    Stroke::new(2.5_f32, rgba(accent, 255)),
                    StrokeKind::Inside,
                );
            }
            let isz = 54.0 * u;
            if let Some(h) = self.store_icons.get(pk.id) {
                let ir = Rect::from_center_size(
                    Pos2::new(r.left() + 26.0 * u + isz / 2.0, r.center().y),
                    Vec2::splat(isz),
                );
                clip.image(
                    h.id(),
                    ir,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            let tx = r.left() + 26.0 * u + isz + 22.0 * u;
            text(
                &clip,
                Pos2::new(tx, r.center().y - 12.0 * u),
                Align2::LEFT_CENTER,
                pk.name,
                bold(27.0 * u),
                Color32::WHITE,
            );
            text(
                &clip,
                Pos2::new(tx, r.center().y + 17.0 * u),
                Align2::LEFT_CENTER,
                pk.desc,
                reg(19.0 * u),
                Color32::from_gray(150),
            );
            let vf = reg(21.0 * u);
            let v = ellipsize(p, &status, &vf, panel.width() * 0.62);
            text(
                &clip,
                Pos2::new(r.right() - 26.0 * u, r.center().y),
                Align2::RIGHT_CENTER,
                &v,
                vf,
                vcol,
            );
            if ui.interact(r, egui::Id::new(("store", n)), Sense::click()).clicked() {
                self.store_sel = n;
                self.apply_store(ui.ctx(), Act::Accept);
            }
        }
    }

    // ---------------- animação de abertura ----------------
    pub(crate) fn draw_splash(&mut self, ctx: &Context, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        use egui::{Shape, Stroke};
        let Some(t0) = self.splash_t0 else { return };
        const DUR: f32 = 3.9;
        let t = t0.elapsed().as_secs_f32();
        let a = match self.splash_skip {
            Some(s) => 1.0 - s.elapsed().as_secs_f32() / 0.3,
            None => ((DUR - t) / 0.7).min(1.0),
        };
        if a <= 0.0 {
            self.splash_t0 = None;
            return;
        }
        let a = a.clamp(0.0, 1.0);
        ctx.request_repaint();
        let sm = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let back = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            let c1 = 1.70158f32;
            let c3 = c1 + 1.0;
            1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
        };
        let al = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
        let c = rect.center();

        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, al(a)));

        // faixas de aurora ondulando ao fundo
        let pal: [[u8; 3]; 5] = [
            [124, 92, 255],
            [0, 200, 255],
            [60, 255, 180],
            [200, 90, 255],
            [0, 150, 255],
        ];
        let reveal = sm(t / 1.2) * a;
        for (k, col) in pal.iter().enumerate() {
            let kf = k as f32;
            let n = 56;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let x = rect.left() + rect.width() * i as f32 / n as f32;
                    let ph = x / rect.width();
                    let y = c.y
                        + (kf - 2.0) * 70.0 * u
                        + ((ph * 5.0 + t * (0.8 + kf * 0.13) + kf * 1.7).sin() * 70.0
                            + (ph * 11.0 - t * 0.9 + kf).sin() * 22.0)
                            * u;
                    Pos2::new(x, y)
                })
                .collect();
            for (w, alpha) in [(130.0, 3.0), (80.0, 5.0), (34.0, 8.0)] {
                p.add(Shape::line(
                    pts.clone(),
                    Stroke::new(w * u, rgba(*col, (alpha * reveal * 1.4).min(255.0) as u8)),
                ));
            }
        }

        // logo com entrada elástica, brilho pulsante e anéis de luz
        let size = 200.0 * u;
        let lc = Pos2::new(c.x, c.y - 50.0 * u);
        let p1 = (t - 0.35) / 0.9;
        let scale = 0.5 + 0.5 * back(p1);
        let la = sm(p1) * a;
        let half = size * 0.5 * scale;
        for (m, alpha) in [(2.4f32, 14.0f32), (1.8, 22.0), (1.35, 34.0)] {
            let pulse = 1.0 + 0.05 * (t * 3.0).sin();
            p.circle_filled(lc, half * m * pulse, rgba(accent, al(alpha / 255.0 * la)));
        }
        for off in [0.0f32, 0.28] {
            let q = (t - 1.1 - off) / 1.1;
            if (0.0..1.0).contains(&q) {
                let r = half + q * size * 1.5;
                p.circle_stroke(
                    lc,
                    r,
                    Stroke::new(
                        (4.0 * (1.0 - q)).max(0.5) * u,
                        rgba([255, 255, 255], al((1.0 - q) * 0.55 * a)),
                    ),
                );
            }
        }
        let lr = Rect::from_center_size(lc, Vec2::splat(half * 2.0));
        p.image(
            self.logo.id(),
            lr,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_white_alpha(al(la)),
        );

        // nome letra por letra
        let letters = ['A', 'U', 'R', 'O', 'R', 'A'];
        let adv = 64.0 * u;
        let x0 = c.x - adv * (letters.len() as f32 - 1.0) / 2.0;
        for (i, ch) in letters.iter().enumerate() {
            let q = (t - 1.35 - i as f32 * 0.09) / 0.55;
            let e = sm(q);
            let y = c.y + 125.0 * u + (1.0 - e) * 18.0 * u;
            text(
                p,
                Pos2::new(x0 + adv * i as f32, y),
                Align2::CENTER_CENTER,
                &ch.to_string(),
                bold(66.0 * u),
                Color32::from_white_alpha(al(e * a)),
            );
        }
        let sa = sm((t - 2.2) / 0.7) * a;
        text(
            p,
            Pos2::new(c.x, c.y + 195.0 * u),
            Align2::CENTER_CENTER,
            "SEU CONSOLE DE EMULADORES",
            reg(21.0 * u),
            Color32::from_white_alpha(al(sa * 0.55)),
        );
    }

    // ---------------- nuvem ----------------
    pub(crate) fn game_ref(&self, gi: usize) -> cloud::GameRef {
        let g = &self.games[gi];
        cloud::GameRef {
            system: g.sys().name.to_string(),
            title: g.title.clone(),
            code: library::game_code(g),
            rom: Some(g.path.clone()),
        }
    }

    /// Emulador que abre o jogo (preferido pelo sistema) com o caminho do exe.
    pub(crate) fn emu_for(&self, gi: usize) -> Option<(String, PathBuf)> {
        let sys = self.games[gi].sys();
        sys.emus
            .iter()
            .find_map(|id| self.cfg.emu_path(id).map(|p| (id.to_string(), p)))
    }

    /// Jobs de todos os jogos marcados para a nuvem.
    /// Jobs de todos os jogos marcados para a nuvem.
    pub(crate) fn cloud_jobs(&self) -> Vec<(String, PathBuf, cloud::GameRef)> {
        (0..self.games.len())
            .filter(|&i| self.games[i].cloud_on())
            .filter_map(|i| self.emu_for(i).map(|(e, p)| (e, p, self.game_ref(i))))
            .collect()
    }

    /// Destino dos saves: a pasta sincronizada (OneDrive).
    pub(crate) fn cloud_target(&self) -> Option<cloud::Target> {
        self.cfg.cloud_dir.clone().map(cloud::Target::Folder)
    }

    pub(crate) fn cloud_job(&mut self, restore: bool, emus: Vec<(String, PathBuf, cloud::GameRef)>, announce: bool) {
        let Some(t) = self.cloud_target() else {
            self.toast("Defina a pasta da nuvem em Configurações.");
            return;
        };
        if announce {
            self.toast(if restore {
                "Baixando saves da nuvem…"
            } else {
                "Enviando saves para a nuvem…"
            });
        }
        let tx = self.cloud_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_onedrive_running(dir);
            let mut n = 0;
            let mut err = None;
            for (id, exe, g) in &emus {
                match if restore {
                    cloud::restore_game(&t, id, exe, g)
                } else {
                    cloud::backup_game(&t, id, exe, g)
                } {
                    Ok(k) => n += k,
                    Err(e) => err = Some(e),
                }
            }
            let _ = tx.send(match err {
                Some(e) => format!("Nuvem: {e}"),
                None if restore => format!("Download concluído: {n} arquivo(s)"),
                None => format!("Backup na nuvem concluído: {n} arquivo(s)"),
            });
            ctx.request_repaint();
        });
    }

    /// Sincronização silenciosa: baixa o que está mais novo na nuvem e envia o que está mais novo aqui.
    pub(crate) fn cloud_sync_all(&mut self) {
        let Some(t) = self.cloud_target() else { return };
        let emus: Vec<(String, PathBuf)> = emulators::EMUS
            .iter()
            .filter_map(|e| self.cfg.emu_path(e.id).map(|p| (e.id.to_string(), p)))
            .collect();
        let jobs = self.cloud_jobs();
        let (tx, ctx) = (self.cloud_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_onedrive_running(dir);
            let mut down = cloud::restore_everything(&t, &emus).map(|r| r.1).unwrap_or(0);
            // jogos que já estão na biblioteca: traz o save deles também (inclui os que ficam ao lado da ROM)
            down += jobs
                .iter()
                .map(|(id, exe, g)| cloud::restore_game(&t, id, exe, g).unwrap_or(0))
                .sum::<usize>();
            let up: usize = jobs
                .iter()
                .map(|(id, exe, g)| cloud::backup_game(&t, id, exe, g).unwrap_or(0))
                .sum();
            if down + up > 0 {
                let _ = tx.send(format!("Nuvem sincronizada: {down} baixado(s), {up} enviado(s)"));
                ctx.request_repaint();
            }
        });
    }

    /// Baixa da nuvem os saves de TODOS os jogos guardados lá (serve para um PC novo).
    pub(crate) fn cloud_restore_all(&mut self) {
        let Some(t) = self.cloud_target() else {
            self.toast("Defina a pasta da nuvem em Configurações.");
            return;
        };
        self.toast("Baixando saves da nuvem…");
        let emus: Vec<(String, PathBuf)> = emulators::EMUS
            .iter()
            .filter_map(|e| self.cfg.emu_path(e.id).map(|p| (e.id.to_string(), p)))
            .collect();
        let jobs = self.cloud_jobs();
        let (tx, ctx) = (self.cloud_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_onedrive_running(dir);
            // saves que ficam ao lado da ROM (GBA etc.) só se sabe onde pôr olhando o jogo da biblioteca
            let by_game: usize = jobs
                .iter()
                .map(|(id, exe, g)| cloud::restore_game(&t, id, exe, g).unwrap_or(0))
                .sum();
            let m = match cloud::restore_everything(&t, &emus) {
                Ok((games, files, none)) => {
                    let files = files + by_game;
                    let mut m = format!("Nuvem: {games} jogo(s) verificados, {files} arquivo(s) baixados");
                    if none > 0 {
                        m += &format!(" ({none} sem o emulador instalado)");
                    }
                    m
                }
                Err(e) => format!("Nuvem: {e}"),
            };
            let _ = tx.send(m);
            ctx.request_repaint();
        });
    }

    // ---------------- navegador de pastas ----------------
    pub(crate) fn open_browser(&mut self, mode: BrowseMode) {
        self.browser = Browser {
            mode,
            cwd: None,
            entries: vec![],
            sel: 0,
        };
        if let BrowseMode::Exe(id) = mode {
            // começa perto do emulador já conhecido
            if let Some(p) = self.cfg.emu_path(id).and_then(|p| p.parent().map(|x| x.to_path_buf())) {
                self.browser.cwd = Some(p);
            }
        }
        self.refresh_browser();
        self.screen = Screen::Browser;
    }

    fn refresh_browser(&mut self) {
        let mut e: Vec<(String, Option<PathBuf>, bool)> = vec![];
        match self.browser.cwd.clone() {
            None => {
                for l in b'A'..=b'Z' {
                    let r = PathBuf::from(format!("{}:\\", l as char));
                    if r.exists() {
                        e.push((format!("Disco {}:", l as char), Some(r), true));
                    }
                }
            }
            Some(dir) => {
                e.push(("⬑  Subir um nível".into(), None, true));
                let exe_mode = matches!(self.browser.mode, BrowseMode::Exe(_));
                let mut dirs = vec![];
                let mut files = vec![];
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for it in rd.flatten().take(5000) {
                        let name = it.file_name().to_string_lossy().to_string();
                        if name.starts_with('$') || name.starts_with('.') {
                            continue;
                        }
                        let p = it.path();
                        if p.is_dir() {
                            dirs.push((name, p));
                        } else if exe_mode && name.to_lowercase().ends_with(".exe") {
                            files.push((name, p));
                        }
                    }
                }
                dirs.sort_by_key(|(n, _)| n.to_lowercase());
                files.sort_by_key(|(n, _)| n.to_lowercase());
                e.extend(dirs.into_iter().map(|(n, p)| (format!("▸  {n}"), Some(p), true)));
                e.extend(files.into_iter().map(|(n, p)| (format!("●  {n}"), Some(p), false)));
            }
        }
        self.browser.entries = e;
        self.browser.sel = if self.browser.cwd.is_some() && self.browser.entries.len() > 1 {
            1
        } else {
            0
        };
    }

    fn browser_up(&mut self) {
        match self.browser.cwd.clone() {
            None => self.screen = Screen::Settings,
            Some(d) => {
                self.browser.cwd = d.parent().map(|p| p.to_path_buf());
                self.refresh_browser();
            }
        }
    }

    fn choose_folder(&mut self, ctx: &Context, p: PathBuf, f: FolderFor) {
        match f {
            FolderFor::Roms => {
                if !self.cfg.rom_dirs.contains(&p) {
                    self.cfg.rom_dirs.push(p);
                    self.cfg.save();
                }
                self.start_scan(ctx);
                self.toast("Pasta adicionada. Procurando jogos…");
            }
            FolderFor::Cloud => {
                self.cfg.cloud_dir = Some(p);
                self.cfg.save();
                self.toast("Pasta de backup definida");
            }
        }
        self.screen = Screen::Settings;
    }

    pub(crate) fn apply_browser(&mut self, ctx: &Context, a: Act) {
        let n = self.browser.entries.len().max(1);
        match a {
            Act::Up => self.browser.sel = (self.browser.sel + n - 1) % n,
            Act::Down => self.browser.sel = (self.browser.sel + 1) % n,
            Act::PageUp => self.browser.sel = self.browser.sel.saturating_sub(8),
            Act::PageDown => self.browser.sel = (self.browser.sel + 8).min(n - 1),
            Act::Back | Act::Left => self.browser_up(),
            Act::Settings => self.screen = Screen::Settings,
            Act::Fav => {
                if let (BrowseMode::Folder(f), Some(d)) = (self.browser.mode, self.browser.cwd.clone()) {
                    self.choose_folder(ctx, d, f);
                }
            }
            Act::Menu => {
                if let (BrowseMode::Folder(f), Some((_, Some(p), true))) =
                    (self.browser.mode, self.browser.entries.get(self.browser.sel).cloned())
                {
                    self.choose_folder(ctx, p, f);
                }
            }
            Act::Accept | Act::Right => {
                let Some((_, path, is_dir)) = self.browser.entries.get(self.browser.sel).cloned() else {
                    return;
                };
                if is_dir {
                    match path {
                        None => self.browser_up(),
                        Some(p) => {
                            self.browser.cwd = Some(p);
                            self.refresh_browser();
                        }
                    }
                } else if let (Some(p), BrowseMode::Exe(id)) = (path, self.browser.mode) {
                    self.cfg
                        .emu_manual
                        .insert(id.to_string(), p.to_string_lossy().to_string());
                    self.cfg.save();
                    self.toast("Emulador definido");
                    self.screen = Screen::Settings;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn draw_browser(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        let (title, sub) = match self.browser.mode {
            BrowseMode::Folder(FolderFor::Roms) => (
                "Escolher pasta de jogos",
                "A abrir  ·  Y usar a pasta atual  ·  X usar a pasta destacada  ·  B voltar",
            ),
            BrowseMode::Folder(FolderFor::Cloud) => (
                "Escolher a pasta da nuvem",
                "A abrir  ·  Y usar a pasta atual  ·  X usar a pasta destacada  ·  B voltar",
            ),
            BrowseMode::Exe(_) => ("Escolher o executável do emulador", "A abrir/selecionar  ·  B voltar"),
        };
        let path = self
            .browser
            .cwd
            .as_ref()
            .map(|c| c.display().to_string())
            .unwrap_or_else(|| "Este computador".into());
        let rows: Vec<(String, String, bool)> = self
            .browser
            .entries
            .iter()
            .map(|(l, _, _)| (l.clone(), String::new(), false))
            .collect();
        let heading = format!("{sub}\n{path}");
        if let Some(i) = self.draw_list(ui, p, rect, u, accent, title, &heading, &rows, self.browser.sel) {
            self.browser.sel = i;
            self.apply_browser(ui.ctx(), Act::Accept);
        }
    }

    // ---------------- lista genérica ----------------
    pub(crate) fn draw_list(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
        u: f32,
        accent: [u8; 3],
        title: &str,
        heading: &str,
        rows: &[(String, String, bool)],
        sel: usize,
    ) -> Option<usize> {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 242));
        let panel = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y + 20.0 * u),
            Vec2::new(1280.0 * u, 760.0 * u),
        );
        text(
            p,
            Pos2::new(panel.left(), panel.top() - 70.0 * u),
            Align2::LEFT_BOTTOM,
            title,
            bold(46.0 * u),
            Color32::WHITE,
        );
        for (i, l) in heading.lines().enumerate() {
            let f = reg(20.0 * u);
            let t = ellipsize(p, l, &f, panel.width());
            text(
                p,
                Pos2::new(panel.left(), panel.top() - 56.0 * u + i as f32 * 26.0 * u),
                Align2::LEFT_TOP,
                &t,
                f,
                Color32::from_gray(170),
            );
        }
        let row_h = 70.0 * u;
        let vis = ((panel.height() / row_h) as usize).max(3);
        let first = sel.saturating_sub(vis / 2).min(rows.len().saturating_sub(vis));
        let clip = p.with_clip_rect(panel.expand(30.0 * u));
        let mut clicked = None;
        for (n, (label, val, warn)) in rows.iter().enumerate().skip(first).take(vis) {
            let r = Rect::from_min_size(
                Pos2::new(panel.left(), panel.top() + 20.0 * u + (n - first) as f32 * row_h),
                Vec2::new(panel.width(), row_h - 8.0 * u),
            );
            let s = n == sel;
            clip.rect_filled(
                r,
                cr(16.0 * u),
                if s {
                    rgba(accent, 70)
                } else {
                    Color32::from_white_alpha(12)
                },
            );
            if s {
                clip.rect_stroke(
                    r,
                    cr(16.0 * u),
                    Stroke::new(2.5_f32, rgba(accent, 255)),
                    StrokeKind::Inside,
                );
            }
            let lf = bold(25.0 * u);
            let lab = ellipsize(p, label, &lf, panel.width() * if val.is_empty() { 0.92 } else { 0.5 });
            text(
                &clip,
                Pos2::new(r.left() + 26.0 * u, r.center().y),
                Align2::LEFT_CENTER,
                &lab,
                lf,
                Color32::WHITE,
            );
            if !val.is_empty() {
                let vf = reg(20.0 * u);
                let v = ellipsize(p, val, &vf, panel.width() * 0.44);
                let col = if *warn {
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
            }
            if ui
                .interact(r, egui::Id::new(("list", title, n)), Sense::click())
                .clicked()
            {
                clicked = Some(n);
            }
        }
        if rows.len() > vis {
            text(
                p,
                Pos2::new(panel.right(), panel.bottom() + 28.0 * u),
                Align2::RIGHT_TOP,
                &format!("{} / {}", sel + 1, rows.len()),
                reg(18.0 * u),
                Color32::from_gray(130),
            );
        }
        clicked
    }

    // ---------------- teclado virtual ----------------
    pub(crate) fn open_osk(&mut self) {
        self.osk = (0, 0);
        // nome de usuário começa com maiúscula, como no console
        self.osk_caps = u8::from(self.osk_name.is_some());
        self.screen = Screen::Osk;
    }

    /// Fecha o teclado: na busca volta à Home; no nome da conta, salva e volta às Configurações.
    fn osk_close(&mut self) {
        let first = std::mem::take(&mut self.onboarding);
        let Some(slot) = self.osk_name.take() else {
            self.screen = Screen::Home;
            return;
        };
        let name = crate::xenia::clean_name(&self.search);
        self.search.clear();
        self.rebuild_view(None);
        self.screen = if first { Screen::Home } else { Screen::Settings };
        let name = if name.is_empty() && first {
            crate::xenia::DEFAULT_NAME.to_string()
        } else {
            name
        };
        if !name.is_empty() {
            self.cfg.set_player(slot, &name);
            self.cfg.save();
            self.toast(if first {
                format!("Bem-vindo, {name}!")
            } else {
                format!("Perfil {name} no jogador {}", slot + 1)
            });
            let ctx = self.ctx.clone();
            self.setup_accounts(&ctx);
        }
    }

    // ---------------- contas nos emuladores, em segundo plano ----------------
    pub(crate) fn setup_accounts(&mut self, ctx: &Context) {
        if self.setup_rx.is_some() {
            return;
        }
        for id in ["rpcs3", "ppsspp"] {
            if let (Some(exe), Some(name)) = (self.cfg.emu_path(id), self.cfg.player(0)) {
                crate::xenia::apply_name(id, &exe, name);
            }
        }
        let Some(exe) = self.cfg.emu_path("xenia") else { return };
        let Some(content) = crate::xenia::content_root(&exe) else {
            return;
        };
        let missing: Vec<String> = (0..4)
            .filter_map(|i| self.cfg.player(i))
            .filter(|n| {
                !self
                    .cfg
                    .xenia_profiles
                    .get(*n)
                    .is_some_and(|x| content.join(x).is_dir())
            })
            .map(str::to_string)
            .collect();
        if missing.is_empty() {
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        self.setup_rx = Some(rx);
        let (ptx, c2) = (self.profile_tx.clone(), ctx.clone());
        if crate::xenia::prepare(&exe) {
            self.toast("Xenia pronto. Use apenas jogos que você possui.");
        }
        std::thread::spawn(move || {
            for name in missing {
                if let Some(x) = crate::xenia::create_profile(&exe, &name, &content) {
                    let _ = ptx.send((name, x));
                }
            }
            let _ = tx.send(());
            c2.request_repaint();
        });
    }

    pub(crate) fn fetch_firmware(
        &mut self,
        ctx: &Context,
        game: usize,
        msg: &str,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.fw = Some((rx, game));
        self.toast(msg.to_string());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    // ---------------- avisos de versão nova ----------------
    pub(crate) fn check_updates(&mut self, ctx: &Context) {
        let installed: Vec<(String, bool)> = crate::store::PKGS
            .iter()
            .filter_map(|p| {
                self.cfg
                    .emu_path(p.id)
                    .map(|e| (p.id.to_string(), crate::store::is_managed(&e)))
            })
            .collect();
        let known = self.cfg.known_versions.clone();
        let (tx, rx) = crossbeam_channel::unbounded();
        self.updates_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::updates::check(&installed, &known));
            ctx.request_repaint();
        });
    }

    pub(crate) fn open_update(&mut self, ctx: &Context, i: usize) {
        let Some(up) = self.updates.get(i).cloned() else { return };
        if up.id == crate::updates::APP_ID {
            let url = format!("https://github.com/{}/releases/latest", crate::updates::APP_REPO);
            let _ = std::process::Command::new("explorer").arg(url).spawn();
        } else if up.managed {
            self.open_store(ctx);
            if let Some(n) = crate::store::PKGS.iter().position(|p| p.id == up.id) {
                self.store_sel = n;
            }
            return; // o aviso sai quando a instalação terminar
        }
        // dispensado: só avisa de novo quando sair outra versão
        self.cfg.known_versions.insert(up.id.clone(), up.tag.clone());
        self.cfg.save();
        self.updates.remove(i);
    }

    fn osk_type(&mut self, ch: char) {
        let name = self.osk_name.is_some();
        // no nome de usuário só valem letras, números e espaço, começando por letra, até 15
        if name
            && (!(ch.is_ascii_alphanumeric() || ch == ' ')
                || self.search.len() >= 15
                || (self.search.is_empty() && !ch.is_ascii_alphabetic()))
        {
            return;
        }
        if ch == ' ' && (self.search.is_empty() || self.search.ends_with(' ')) {
            return;
        }
        let up = self.osk_caps > 0 && ch.is_ascii_alphabetic();
        self.search.push(if up {
            ch.to_ascii_uppercase()
        } else {
            ch.to_ascii_lowercase()
        });
        if up && self.osk_caps == 1 {
            self.osk_caps = 0;
        }
    }

    fn osk_press(&mut self) {
        let (r, c) = self.osk;
        if r < 4 {
            if let Some(ch) = OSK_ROWS[r].chars().nth(c) {
                self.osk_type(ch);
            }
        } else {
            match c {
                0 => self.osk_caps = (self.osk_caps + 1) % 3,
                1 => {
                    self.search.pop();
                }
                2 => self.osk_type(' '),
                3 => self.search.clear(),
                _ => {
                    self.osk_close();
                    return;
                }
            }
        }
        self.rebuild_view(None);
    }

    pub(crate) fn apply_osk(&mut self, a: Act) {
        let (mut r, mut c) = self.osk;
        let cols = |r: usize| if r < 4 { 10 } else { 5 };
        match a {
            Act::Up | Act::Down => {
                let nr = if a == Act::Up { (r + 4) % 5 } else { (r + 1) % 5 };
                // a última linha tem teclas largas (2 colunas cada): vai para a que está logo acima/abaixo
                if nr == 4 && r < 4 {
                    c /= 2;
                } else if r == 4 && nr < 4 {
                    c *= 2;
                }
                r = nr;
            }
            Act::Left => c = (c + cols(r) - 1) % cols(r),
            Act::Right => c = (c + 1) % cols(r),
            Act::Accept => {
                self.osk_press();
                return;
            }
            Act::Back => {
                // na primeira abertura, apagar demais não fecha a tela
                if self.search.pop().is_none() && !self.onboarding {
                    self.osk_close();
                }
                self.rebuild_view(None);
                return;
            }
            Act::Fav => {
                self.osk_caps = (self.osk_caps + 1) % 3;
                return;
            }
            Act::Menu => {
                self.osk_type(' ');
                self.rebuild_view(None);
                return;
            }
            Act::Settings => {
                self.osk_close();
                return;
            }
            Act::Search => {
                if !self.onboarding {
                    self.osk_close();
                }
                return;
            }
            _ => {}
        }
        self.osk = (r, c.min(cols(r) - 1));
    }

    pub(crate) fn draw_osk(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 238));
        let c = rect.center();
        text(
            p,
            Pos2::new(c.x, c.y - 360.0 * u),
            Align2::CENTER_CENTER,
            if self.osk_name.is_some() {
                if self.onboarding {
                    "Crie seu usuário"
                } else {
                    "Nome do novo perfil"
                }
            } else {
                "Buscar jogo"
            },
            bold(46.0 * u),
            Color32::WHITE,
        );
        let field = Rect::from_center_size(Pos2::new(c.x, c.y - 270.0 * u), Vec2::new(1000.0 * u, 78.0 * u));
        p.rect_filled(field, cr(20.0 * u), Color32::from_white_alpha(18));
        p.rect_stroke(
            field,
            cr(20.0 * u),
            Stroke::new(2.0_f32, rgba(accent, 220)),
            StrokeKind::Inside,
        );
        let shown = if self.search.is_empty() {
            "Digite o nome…".to_string()
        } else {
            self.search.clone()
        };
        text(
            p,
            Pos2::new(field.left() + 28.0 * u, field.center().y),
            Align2::LEFT_CENTER,
            &shown,
            bold(34.0 * u),
            if self.search.is_empty() {
                Color32::from_gray(110)
            } else {
                Color32::WHITE
            },
        );
        let cell = 96.0 * u;
        let x0 = c.x - cell * 5.0;
        let y0 = c.y - 190.0 * u;
        for r in 0..5 {
            let n = if r < 4 { 10 } else { 5 };
            let w = if r < 4 { cell } else { cell * 2.0 };
            for col in 0..n {
                let rr = Rect::from_min_size(
                    Pos2::new(x0 + col as f32 * w, y0 + r as f32 * (cell + 8.0 * u)),
                    Vec2::new(w - 8.0 * u, cell),
                );
                let sel = self.osk == (r, col);
                p.rect_filled(
                    rr,
                    cr(16.0 * u),
                    if sel {
                        Color32::WHITE
                    } else {
                        Color32::from_white_alpha(20)
                    },
                );
                let label = if r < 4 {
                    let ch = OSK_ROWS[r].chars().nth(col).unwrap();
                    if ch == ' ' {
                        "␣".to_string()
                    } else if self.osk_caps > 0 {
                        ch.to_ascii_uppercase().to_string()
                    } else {
                        ch.to_ascii_lowercase().to_string()
                    }
                } else {
                    let shift = ["abc", "Abc", "ABC"][self.osk_caps as usize % 3];
                    [shift, "⌫ Apagar", "Espaço", "Limpar", "Concluir"][col].to_string()
                };
                // teclas que não valem num nome de usuário ficam apagadas
                let off = self.osk_name.is_some()
                    && r < 4
                    && OSK_ROWS[r]
                        .chars()
                        .nth(col)
                        .is_some_and(|c| !(c.is_ascii_alphanumeric() || c == ' '));
                text(
                    p,
                    rr.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    bold(30.0 * u),
                    if sel {
                        Color32::from_rgb(14, 14, 24)
                    } else if off {
                        Color32::from_white_alpha(60)
                    } else {
                        Color32::WHITE
                    },
                );
                if ui
                    .interact(rr, egui::Id::new(("osk", r, col)), Sense::click())
                    .clicked()
                {
                    self.osk = (r, col);
                    self.osk_press();
                }
            }
        }
        text(
            p,
            Pos2::new(c.x, y0 + 5.0 * (cell + 8.0 * u) + 20.0 * u),
            Align2::CENTER_CENTER,
            &if self.osk_name.is_some() {
                "Até 15 letras e números, começando por letra".to_string()
            } else {
                format!("{} resultado(s)", self.view.len())
            },
            reg(22.0 * u),
            Color32::from_gray(160),
        );
    }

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
                    MI::GfxScale | MI::GfxBackend | MI::GfxVsync => {
                        if let Some(x) = self.games[gi].gfx.as_mut() {
                            match item {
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

    fn refetch_cover(&mut self, gi: usize) {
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
    fn pause_items(&self) -> Vec<(PI, String, String)> {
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

    fn resume_game(&mut self) {
        self.screen = Screen::Home;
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
