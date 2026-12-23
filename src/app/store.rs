//! Loja de emuladores.
use super::*;

impl App {
    /// Cria as texturas dos ícones embutidos dos emuladores (usadas na Loja e nas Configurações).
    pub(crate) fn load_store_icons(&mut self, ctx: &Context) {
        let all: Vec<(&'static str, &'static [u8])> = crate::store::PKGS.iter().map(|p| (p.id, p.icon)).collect();
        let before = self.store_icons.len();
        for (id, bytes) in &all {
            if !self.store_icons.contains_key(id) {
                if let Ok(img) = image::load_from_memory(bytes) {
                    let rgba = img.to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    );
                    let h = ctx.load_texture(format!("emu_{id}"), ci, egui::TextureOptions::LINEAR);
                    self.store_icons.insert(id, h);
                }
            }
        }
        if self.store_icons.len() != before {
            crate::paths::dbg(&format!("store icons {}/{}", self.store_icons.len(), all.len()));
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
                "Conecte a nuvem (OneDrive ou Dropbox) antes: há saves do {name} que só existem aqui"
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
                // quase todo emulador precisa do Visual C++: instala antes, e a instalação segue sozinha
                if p.id != "project64" && crate::vcredist::missing(None) {
                    self.ask_runtime(p.name, runtime::Then::StoreInstall);
                    return;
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
        self.load_store_icons(ui.ctx());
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
            let status = crate::input::key_text(&status, self.keyboard);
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
}
