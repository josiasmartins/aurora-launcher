//! Tela "Detalhes do jogo": capa, sinopse, gênero, ano, desenvolvedora. Os dados vêm de `details`.
use super::*;
use crate::details::DState;

impl App {
    pub(crate) fn open_details(&mut self, ctx: &Context, gi: usize) {
        if gi >= self.games.len() {
            return;
        }
        self.det_game = gi;
        self.det_scroll = 0.0;
        self.det_log.clear();
        self.screen = Screen::Details;
        let g = &self.games[gi];
        let sys = g.sys();
        crate::details::request(
            &self.details,
            ctx,
            &g.id,
            &g.title,
            vec![sys.name.to_string(), sys.short.to_string()],
        );
    }

    pub(crate) fn apply_details(&mut self, ctx: &Context, a: Act) {
        const STEP: f32 = 70.0;
        match a {
            Act::Up => self.det_scroll = (self.det_scroll - STEP).max(0.0),
            Act::Down => self.det_scroll += STEP,
            Act::PageUp | Act::TabPrev => self.det_scroll = (self.det_scroll - STEP * 5.0).max(0.0),
            Act::PageDown | Act::TabNext => self.det_scroll += STEP * 5.0,
            Act::Back | Act::Menu | Act::Settings => {
                self.screen = Screen::Home;
            }
            Act::Accept => {
                let gi = self.det_game;
                self.screen = Screen::Home;
                self.launch(ctx, gi);
            }
            _ => {}
        }
    }

    /// Texto que a tela mostra no estado atual (também usado pelos testes e pelo log).
    pub(crate) fn details_state(&self) -> DState {
        let id = &self.games[self.det_game].id;
        self.details
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
            .unwrap_or(DState::Loading)
    }

    pub(crate) fn draw_details(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        if self.det_game >= self.games.len() {
            self.screen = Screen::Home;
            return;
        }
        let (id, title, sys) = {
            let g = &self.games[self.det_game];
            (g.id.clone(), g.title.clone(), g.sys())
        };
        p.rect_filled(rect, 0.0, Color32::from_black_alpha(205));
        let panel = Rect::from_center_size(
            rect.center() - Vec2::new(0.0, 14.0 * u),
            Vec2::new((rect.width() - 220.0 * u).min(1500.0 * u), rect.height() - 230.0 * u),
        );
        // clicar fora da janela fecha
        let outside = ui.interact(rect, egui::Id::new("det_bg"), Sense::click());
        if outside.clicked() && !ui.input(|i| i.pointer.interact_pos().is_some_and(|p| panel.contains(p))) {
            self.screen = Screen::Home;
            return;
        }
        shadow(p, panel, 30.0 * u, 160);
        p.rect_filled(panel, cr(30.0 * u), Color32::from_rgb(20, 20, 32));
        p.rect_stroke(
            panel,
            cr(30.0 * u),
            egui::Stroke::new(1.5_f32, rgba(accent, 90)),
            egui::StrokeKind::Inside,
        );

        // capa à esquerda (em 3D quando a opção está ligada e a capa existe)
        let pad = 44.0 * u;
        let art = Rect::from_min_size(
            panel.min + Vec2::new(pad, pad),
            Vec2::new(panel.width() * 0.28, panel.height() - pad * 2.0),
        );
        let tex3d = if self.cfg.cover_3d {
            self.tex(&crate::covers3d::key(&id))
        } else {
            None
        };
        match tex3d.or_else(|| self.tex(&id)) {
            Some((t, sz)) => {
                let ar = sz.x / sz.y;
                let fit = if ar > art.width() / (art.height() * 0.9) {
                    Vec2::new(art.width(), art.width() / ar)
                } else {
                    Vec2::new(art.height() * 0.9 * ar, art.height() * 0.9)
                };
                let r = Rect::from_center_size(art.center() - Vec2::new(0.0, 8.0 * u), fit);
                if tex3d.is_some() {
                    p.image(
                        t,
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    shadow(p, r, 14.0 * u, 140);
                    rounded_image(p, t, sz, r, 14.0 * u, Color32::WHITE);
                }
            }
            None => {
                p.rect_filled(art.shrink(24.0 * u), cr(18.0 * u), rgba(sys.color, 60));
            }
        }

        // texto à direita
        let x0 = art.right() + 48.0 * u;
        let w = panel.right() - pad - x0;
        let mut y = panel.top() + pad;
        let t = ellipsize(p, &title, &bold(46.0 * u), w);
        let tr = text(
            p,
            Pos2::new(x0, y),
            Align2::LEFT_TOP,
            &t,
            bold(46.0 * u),
            Color32::WHITE,
        );
        y = tr.bottom() + 14.0 * u;

        let state = self.details_state();
        let label = match &state {
            DState::Loading => "carregando",
            DState::Ready(_) => "pronto",
            DState::NotFound => "sem detalhes",
            DState::Offline => "sem internet",
        };
        let note = format!("{title} ({label})");
        if self.det_log != note {
            paths::dbg(&format!("detalhes: {note}"));
            self.det_log = note;
        }
        let mut chips: Vec<String> = vec![sys.name.to_string()];
        if let DState::Ready(d) = &state {
            if let Some(yr) = d.year {
                chips.push(yr.to_string());
            }
            chips.extend(d.genres.iter().take(3).cloned());
        }
        let mut cx = x0;
        for (i, c) in chips.iter().enumerate() {
            let f = bold(19.0 * u);
            let cw = text_width(p, c, &f) + 30.0 * u;
            if cx + cw > x0 + w {
                break;
            }
            let cr_ = Rect::from_min_size(Pos2::new(cx, y), Vec2::new(cw, 38.0 * u));
            p.rect_filled(
                cr_,
                cr(19.0 * u),
                if i == 0 {
                    rgba(sys.color, 255)
                } else {
                    Color32::from_white_alpha(26)
                },
            );
            text(p, cr_.center(), Align2::CENTER_CENTER, c, f, Color32::WHITE);
            cx += cw + 10.0 * u;
        }
        y += 38.0 * u + 22.0 * u;

        let body = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x0 + w, panel.bottom() - pad - 34.0 * u));
        match &state {
            DState::Loading => {
                spinner(
                    p,
                    body.center_top() + Vec2::new(0.0, 70.0 * u),
                    26.0 * u,
                    ui.input(|i| i.time),
                    rgba(accent, 255),
                );
                text(
                    p,
                    body.center_top() + Vec2::new(0.0, 130.0 * u),
                    Align2::CENTER_CENTER,
                    "Buscando detalhes…",
                    reg(24.0 * u),
                    Color32::from_gray(170),
                );
                ui.ctx().request_repaint_after(Duration::from_millis(60));
            }
            DState::NotFound | DState::Offline => {
                let msg = if state == DState::Offline {
                    "Não consegui buscar agora (sem internet ou serviço ocupado). Tente de novo mais tarde."
                } else {
                    "Não encontrei detalhes para este jogo."
                };
                text(
                    p,
                    body.center_top() + Vec2::new(0.0, 90.0 * u),
                    Align2::CENTER_CENTER,
                    msg,
                    reg(26.0 * u),
                    Color32::from_gray(170),
                );
            }
            DState::Ready(d) => {
                let mut lines: Vec<(&str, String)> = vec![];
                if !d.developers.is_empty() {
                    lines.push(("Desenvolvedora", d.developers.join(", ")));
                }
                if !d.publishers.is_empty() {
                    lines.push(("Publicadora", d.publishers.join(", ")));
                }
                let mut yy = body.top();
                for (k, v) in &lines {
                    let kr = text(
                        p,
                        Pos2::new(x0, yy),
                        Align2::LEFT_TOP,
                        k,
                        bold(21.0 * u),
                        rgba(accent, 255),
                    );
                    let vt = ellipsize(p, v, &reg(21.0 * u), w - kr.width() - 18.0 * u);
                    text(
                        p,
                        Pos2::new(kr.right() + 14.0 * u, yy),
                        Align2::LEFT_TOP,
                        &vt,
                        reg(21.0 * u),
                        Color32::from_gray(215),
                    );
                    yy += 34.0 * u;
                }
                if !lines.is_empty() {
                    yy += 12.0 * u;
                }
                // sinopse com rolagem (só o trecho visível é desenhado)
                let view = Rect::from_min_max(Pos2::new(x0, yy), body.max);
                let galley = p.layout(d.synopsis.clone(), reg(25.0 * u), Color32::from_gray(225), w);
                let max = (galley.size().y - view.height()).max(0.0);
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                self.det_scroll = (self.det_scroll - wheel).clamp(0.0, max);
                let clip = p.with_clip_rect(view);
                clip.galley(
                    Pos2::new(x0, view.top() - self.det_scroll),
                    galley,
                    Color32::from_gray(225),
                );
                if max > 0.0 {
                    // barra de rolagem fina
                    let th = (view.height() * view.height() / (view.height() + max)).max(40.0 * u);
                    let ty = view.top() + (view.height() - th) * (self.det_scroll / max);
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(view.right() + 10.0 * u, ty), Vec2::new(5.0 * u, th)),
                        cr(3.0 * u),
                        Color32::from_white_alpha(70),
                    );
                }
                let src = if d.lang == "pt" {
                    "Wikipédia (pt)"
                } else {
                    "Wikipedia (en)"
                };
                text(
                    p,
                    Pos2::new(x0, panel.bottom() - pad),
                    Align2::LEFT_BOTTOM,
                    &format!("Fonte: {src}"),
                    reg(17.0 * u),
                    Color32::from_gray(120),
                );
            }
        }
    }
}
