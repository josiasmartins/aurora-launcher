//! Desenho das telas principais (início, carrossel, cartões, dicas e Configuração).
use super::*;

impl App {
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui, rect: Rect) {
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
            Screen::Update => self.draw_update(&painter, rect, u, accent),
            Screen::Runtime => self.draw_runtime(&painter, rect, u, accent),
            Screen::Bios => self.draw_bios(ui, &painter, rect, u, accent),
            Screen::Browser => self.draw_browser(ui, &painter, rect, u, accent),
            Screen::Osk => self.draw_osk(ui, &painter, rect, u, accent),
            Screen::GameMenu => self.draw_menu(ui, &painter, rect, u, accent),
            Screen::Details => self.draw_details(ui, &painter, rect, u, accent),
            Screen::Tour => self.draw_tour(ui, &painter, rect, u, accent),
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
        if let Some((msg, at)) = self.toast.clone().filter(|_| self.screen != Screen::Tour) {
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
                if self.keyboard {
                    "Jogando…  Aperte Backspace + Enter (ou Ctrl+Alt+Q) para abrir o menu"
                } else {
                    "Jogando…  Segure SELECT + START (ou Ctrl+Alt+Q) para abrir o menu"
                },
                reg(24.0 * u),
                Color32::from_gray(170),
            );
        }
        if self.screen == Screen::Pause {
            self.draw_pause(ui, &painter, rect, u, accent);
        }
        self.draw_splash(ui.ctx(), &painter, rect, u, accent);
    }

    pub(crate) fn draw_header(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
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
            let first = self
                .updates
                .iter()
                .find(|u| u.id == crate::updates::APP_ID)
                .or(self.updates.first());
            let mut label = match first {
                Some(u) if n == 1 || u.id == crate::updates::APP_ID => format!("{} {} disponível", u.name, u.tag),
                _ => format!("{n} atualizações"),
            };
            if self.focus_upd {
                label.push_str("   •   A = atualizar");
            }
            let font = bold(21.0 * u);
            let icons = ICONS_OK.load(Ordering::Relaxed);
            let tw = text_width(p, &label, &font);
            let (h, pad, ic) = (46.0 * u, 18.0 * u, 34.0 * u);
            let w = tw + pad * 2.0 + ic + 10.0 * u;
            let pill = Rect::from_min_size(
                Pos2::new(rect.right() - 56.0 * u - w, lr.center().y + 22.0 * u),
                Vec2::new(w, h),
            );
            let gold = Color32::from_rgb(255, 200, 90);
            p.rect_filled(
                pill,
                cr(h / 2.0),
                if self.focus_upd {
                    gold
                } else {
                    Color32::from_rgba_unmultiplied(255, 200, 90, 45)
                },
            );
            if !self.focus_upd {
                p.rect_stroke(pill, cr(h / 2.0), Stroke::new(1.5_f32, gold), StrokeKind::Inside);
            }
            let ink = if self.focus_upd {
                Color32::from_rgb(25, 20, 5)
            } else {
                gold
            };
            let icon_c = Pos2::new(pill.left() + pad + ic / 2.0 - 4.0 * u, pill.center().y);
            if icons {
                text(
                    p,
                    icon_c,
                    Align2::CENTER_CENTER,
                    &'\u{E896}'.to_string(),
                    egui::FontId::new(24.0 * u, egui::FontFamily::Name("icons".into())),
                    ink,
                );
            } else {
                text(p, icon_c, Align2::CENTER_CENTER, "★", bold(24.0 * u), ink);
            }
            text(
                p,
                Pos2::new(pill.left() + pad + ic, pill.center().y),
                Align2::LEFT_CENTER,
                &label,
                font,
                ink,
            );
            update_pill_logged(&label);
            if ui.interact(pill, egui::Id::new("updpill"), Sense::click()).clicked() {
                self.open_pill_update(ui.ctx());
            }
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
            Some(n) => {
                let extra = self.pad.pads.len().saturating_sub(1);
                let mut s: String = n.chars().take(22).collect();
                if extra > 0 {
                    s = format!("{s} +{extra}");
                }
                (Color32::from_rgb(80, 220, 120), s)
            }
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

    pub(crate) fn draw_home(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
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
            let info = Rect::from_min_size(Pos2::new(fav.right() + 16.0 * u, btn.top()), Vec2::splat(88.0 * u));
            let ir = ui.interact(info, egui::Id::new("info"), Sense::click());
            p.rect_filled(
                info,
                cr(44.0 * u),
                Color32::from_white_alpha(if ir.hovered() { 60 } else { 28 }),
            );
            text(
                p,
                info.center(),
                Align2::CENTER_CENTER,
                "i",
                bold(40.0 * u),
                Color32::from_gray(if ir.hovered() { 235 } else { 170 }),
            );
            if ir.clicked() && self.screen == Screen::Home {
                self.open_details(ui.ctx(), gi);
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

    pub(crate) fn draw_search(&self, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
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

    pub(crate) fn draw_card(
        &mut self,
        p: &egui::Painter,
        ui: &mut egui::Ui,
        vi: usize,
        r: Rect,
        near: f32,
        accent: [u8; 3],
    ) {
        let gi = self.view[vi];
        let (id, title, sys, fav) = {
            let g = &self.games[gi];
            (g.id.clone(), g.title.clone(), g.sys(), g.favorite)
        };
        let rad = 18.0 * r.height() / 480.0;
        // capa em 3D pronta (PNG com transparência); sem ela, a capa plana de sempre
        let art3d = if self.cfg.cover_3d {
            self.tex(&crate::covers3d::key(&id))
        } else {
            None
        };
        let dim = 1.0 - 0.38 * (1.0 - near);
        let tint = Color32::from_gray((255.0 * dim) as u8);
        if let Some((t, sz)) = art3d {
            let ar = sz.x / sz.y;
            let fit = if ar > r.width() / (r.height() * 0.94) {
                Vec2::new(r.width(), r.width() / ar)
            } else {
                Vec2::new(r.height() * 0.94 * ar, r.height() * 0.94)
            };
            let img = Rect::from_center_size(r.center(), fit);
            // a caixa selecionada chega virando e depois balança; as outras ficam paradas
            let selected = near > 0.5;
            let settle = ui
                .ctx()
                .animate_bool_with_time(egui::Id::new(("turn3d", vi)), selected, 0.9);
            let yaw = if selected {
                ui.ctx().request_repaint();
                crate::covers3d::yaw_for(settle, ui.ctx().input(|i| i.time) as f32)
            } else {
                0.0
            };
            if near > 0.5 {
                // brilho redondo e suave da cor do tema atrás da caixa (a silhueta da caixa não é um retângulo)
                let c = img.center();
                let base = img.width().max(img.height()) * 0.5;
                for k in 0..10 {
                    let f = 1.25 - k as f32 * 0.055;
                    p.circle_filled(
                        c,
                        base * f,
                        Color32::from_rgba_unmultiplied(accent[0], accent[1], accent[2], 2 + (k / 2) as u8),
                    );
                }
            }
            // sombra no chão
            let floor = Rect::from_center_size(
                Pos2::new(img.center().x, img.bottom() + r.height() * 0.006),
                Vec2::new(img.width() * 0.8 * yaw.cos().max(0.35), r.height() * 0.02),
            );
            for k in 0..3 {
                let g = k as f32 * 2.5;
                p.rect_filled(
                    floor.expand(g),
                    cr(floor.height()),
                    Color32::from_black_alpha(70 - k as u8 * 22),
                );
            }
            if yaw == 0.0 {
                p.image(t, img, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            } else {
                let mut mesh = egui::Mesh::with_texture(t);
                for (u, top, bottom) in crate::covers3d::turn_columns(img, yaw, 16) {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: top,
                        uv: Pos2::new(u, 0.0),
                        color: tint,
                    });
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: bottom,
                        uv: Pos2::new(u, 1.0),
                        color: tint,
                    });
                }
                for i in 0..16u32 {
                    let k = i * 2;
                    mesh.indices.extend_from_slice(&[k, k + 1, k + 2, k + 1, k + 3, k + 2]);
                }
                p.add(egui::Shape::mesh(mesh));
            }
            if fav {
                // a estrela fica em cima do canto da própria caixa e acompanha a virada
                let corner = crate::covers3d::turn_columns(img, yaw, 1)[1].1;
                star(
                    p,
                    Pos2::new(corner.x - img.width() * 0.1, corner.y + img.height() * 0.07),
                    r.height() * 0.035,
                    Color32::from_rgb(255, 205, 60),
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
            return;
        }
        shadow(p, r, rad, if near > 0.5 { 150 } else { 90 });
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

    pub(crate) fn draw_hints(&self, p: &egui::Painter, rect: Rect, u: f32) {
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
            Screen::Runtime => &[("A", "Baixar e instalar"), ("B", "Agora não")],
            Screen::Bios => &[("A", "Selecionar"), ("B", "Voltar")],
            Screen::Update => &[("A", "Atualizar agora"), ("▲▼", "Rolar"), ("B", "Depois")],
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
            Screen::Details => &[("A", "Jogar"), ("▲▼", "Rolar"), ("B", "Voltar")],
            Screen::Pause => &[("A", "Selecionar"), ("B", "Voltar ao jogo")],
            Screen::Tour => self.tour_hints(),
        };
        for (b, l) in hints {
            let w = if self.keyboard {
                crate::ui::key_cap(p, Pos2::new(x, y), crate::input::key_name(b), u)
            } else {
                pad_button(p, Pos2::new(x, y), b, u)
            };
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

    pub(crate) fn draw_settings(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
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
        let (row_h, head_h) = (74.0 * u, 50.0 * u);
        // posição de cada linha; antes da primeira de cada seção entra o cabeçalho dela
        let mut ys = Vec::with_capacity(items.len());
        let mut heads: Vec<(f32, &'static str)> = vec![];
        let (mut y, mut last) = (0.0_f32, "");
        for (item, _, _) in &items {
            let s = section_of(item);
            if s != last {
                heads.push((y, s));
                y += head_h;
                last = s;
            }
            ys.push(y);
            y += row_h;
        }
        log_settings_layout(&items);
        let view_h = panel.height() - 10.0 * u;
        let sel_y = ys.get(self.set_sel).copied().unwrap_or(0.0);
        let scroll = (sel_y + row_h / 2.0 - view_h / 2.0).clamp(0.0, (y - view_h).max(0.0));
        let top = panel.top() + 10.0 * u - scroll;
        let clip = p.with_clip_rect(panel);
        for (hy, name) in &heads {
            let cy = top + hy + head_h - 14.0 * u;
            if cy > panel.top() - head_h && cy < panel.bottom() + head_h {
                text(
                    &clip,
                    Pos2::new(panel.left() + 10.0 * u, cy),
                    Align2::LEFT_BOTTOM,
                    &name.to_uppercase(),
                    bold(19.0 * u),
                    rgba(accent, 230),
                );
            }
        }
        self.load_store_icons(ui.ctx());
        let icons = ICONS_OK.load(Ordering::Relaxed);
        for (n, (item, label, val)) in items.iter().enumerate() {
            let ry = top + ys[n];
            if ry + row_h < panel.top() || ry > panel.bottom() {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(panel.left(), ry), Vec2::new(panel.width(), row_h - 8.0 * u));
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
            let mut tx = r.left() + 26.0 * u;
            if icons {
                let sz = 46.0 * u;
                let b =
                    Rect::from_center_size(Pos2::new(r.left() + 20.0 * u + sz / 2.0, r.center().y), Vec2::splat(sz));
                clip.rect_filled(
                    b,
                    cr(12.0 * u),
                    if sel {
                        rgba(accent, 120)
                    } else {
                        Color32::from_white_alpha(22)
                    },
                );
                let col = if missing {
                    Color32::from_rgb(255, 170, 120)
                } else {
                    Color32::WHITE
                };
                // emulador com ícone próprio mostra o dele; os demais, o ícone genérico
                match item {
                    Item::Emu(id) if self.store_icons.contains_key(id) => {
                        let tint = if missing {
                            Color32::from_white_alpha(130)
                        } else {
                            Color32::WHITE
                        };
                        clip.image(
                            self.store_icons[id].id(),
                            Rect::from_center_size(b.center(), Vec2::splat(sz * 0.8)),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            tint,
                        );
                    }
                    _ => {
                        text(
                            &clip,
                            b.center(),
                            Align2::CENTER_CENTER,
                            &icon_of(item).to_string(),
                            egui::FontId::new(26.0 * u, egui::FontFamily::Name("icons".into())),
                            col,
                        );
                    }
                }
                tx = b.right() + 20.0 * u;
            }
            let lf = bold(25.0 * u);
            let lab = ellipsize(p, label, &lf, panel.width() * 0.5);
            text(
                &clip,
                Pos2::new(tx, r.center().y),
                Align2::LEFT_CENTER,
                &lab,
                lf,
                Color32::WHITE,
            );
            let vf = reg(20.0 * u);
            let val = crate::input::key_text(val, self.keyboard);
            let v = ellipsize(p, &val, &vf, panel.width() * 0.45);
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
            if clip.clip_rect().intersects(r)
                && ui
                    .interact(r.intersect(panel), egui::Id::new(("set", n)), Sense::click())
                    .clicked()
            {
                self.set_sel = n;
                self.apply_settings(ui.ctx(), Act::Accept);
            }
        }
    }
}

/// Registra (só com AURORA_LOG) como a lista de Configurações ficou agrupada: "Seção=linhas ...".
fn log_settings_layout(items: &[(Item, String, String)]) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    if std::env::var_os("AURORA_LOG").is_none() {
        return;
    }
    let mut parts: Vec<(&str, usize)> = vec![];
    for (it, _, _) in items {
        let s = section_of(it);
        match parts.last_mut() {
            Some((n, c)) if *n == s => *c += 1,
            _ => parts.push((s, 1)),
        }
    }
    if let Some((_, _, val)) = items.iter().find(|(it, _, _)| *it == Item::CloudProvider) {
        static ROW: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        let mut row = ROW.lock().unwrap();
        if *row != *val {
            crate::paths::dbg(&format!("cloud row: {val}"));
            *row = val.clone();
        }
    }
    let line = parts
        .iter()
        .map(|(n, c)| format!("{n}={c}"))
        .collect::<Vec<_>>()
        .join("|");
    let mut last = LAST.lock().unwrap();
    if *last != line {
        crate::paths::dbg(&format!(
            "settings layout {line} icons={}",
            ICONS_OK.load(Ordering::Relaxed)
        ));
        *last = line;
    }
}

/// Só com AURORA_LOG: registra (uma vez) o texto do botão de atualização da tela inicial.
fn update_pill_logged(label: &str) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    if std::env::var_os("AURORA_LOG").is_none() {
        return;
    }
    let mut last = LAST.lock().unwrap();
    if *last != label {
        crate::paths::dbg(&format!("update pill: {label}"));
        *last = label.to_string();
    }
}
