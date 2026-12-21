//! Teclado virtual na tela (busca e nome do usuário).
use super::*;

pub(crate) const OSK_ROWS: [&str; 4] = ["ABCDEFGHIJ", "KLMNOPQRST", "UVWXYZ0123", "456789 .-'"];

impl App {
    // ---------------- teclado virtual ----------------
    pub(crate) fn open_osk(&mut self) {
        self.osk = (0, 0);
        // nome de usuário começa com maiúscula, como no console
        self.osk_caps = u8::from(self.osk_name.is_some());
        self.screen = Screen::Osk;
    }

    /// Fecha o teclado: na busca volta à Home; no nome da conta, salva e volta às Configurações.
    pub(crate) fn osk_close(&mut self) {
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

    pub(crate) fn osk_type(&mut self, ch: char) {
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

    pub(crate) fn osk_press(&mut self) {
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
}
