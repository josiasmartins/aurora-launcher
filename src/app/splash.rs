//! Animação de abertura.
use super::*;

impl App {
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
}
