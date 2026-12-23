//! "Como usar o Aurora": quatro cartões curtos (o que o Aurora faz e como usar) na primeira abertura (e depois em Configurações). Os desenhos seguem o
//! aparelho em uso: botões no controle, teclas no teclado.
use super::*;

/// (botões da linha, o que fazem). Um "botão" de um símbolo só da fonte de ícones é desenhado como ícone.
type Row = (&'static [&'static str], &'static str);

pub(crate) const PAGES: [(&str, &str, &[Row]); 4] = [
    (
        "Bem-vindo ao Aurora",
        "Seu videogame com todos os emuladores, e o trabalho chato por conta dele.",
        &[
            (&["\u{EB9F}"], "Encontra seus jogos e baixa as capas sozinho"),
            (&["\u{E719}"], "Instala e configura os emuladores pela loja"),
            (&["\u{E753}"], "Guarda seus saves na nuvem"),
            (&["\u{E7FC}"], "Menu durante o jogo, sem janelas do Windows"),
            (&["\u{E895}"], "Avisa e se atualiza com um botão"),
        ],
    ),
    (
        "Escolha e jogue",
        "É só escolher a capa e apertar um botão.",
        &[
            (&["◄", "►"], "Escolher o jogo"),
            (&["A"], "Jogar"),
            (&["LB", "RB"], "Trocar de videogame"),
        ],
    ),
    (
        "Deixe do seu jeito",
        "Seus jogos organizados sem sair do sofá.",
        &[
            (&["Y"], "Marcar como favorito"),
            (&["X"], "Capa, gráficos e outras opções do jogo"),
            (&["SELECT"], "Buscar pelo nome"),
            (&["START"], "Adicionar jogos, emuladores e ajustes"),
        ],
    ),
    (
        "Para sair de um jogo",
        "O único atalho que vale decorar. Ele abre o menu, e de lá você volta ao Aurora.",
        &[(&["SELECT", "+", "START"], "Segure durante o jogo")],
    ),
];

/// Os ícones da fonte do Windows ficam na área de uso privado.
fn icon_glyph(chip: &str) -> Option<char> {
    chip.chars().next().filter(|c| ('\u{E000}'..='\u{F8FF}').contains(c))
}

/// A tecla mostrada no lugar de um botão. No atalho de sair do jogo (`combo`) o Start é o Enter, como nos jogos;
/// sozinho, dentro do Aurora, é a tecla O.
fn chip_key(button: &str, combo: bool) -> &str {
    if combo && button == "START" {
        "Enter"
    } else {
        crate::input::key_name(button)
    }
}

impl App {
    pub(crate) fn open_tour(&mut self) {
        self.tour_page = 0;
        self.screen = Screen::Tour;
    }

    fn close_tour(&mut self) {
        self.cfg.tour_done = true;
        self.cfg.save();
        self.screen = Screen::Home;
    }

    pub(crate) fn apply_tour(&mut self, a: Act) {
        match a {
            Act::Accept | Act::Right if self.tour_page + 1 < PAGES.len() => self.tour_page += 1,
            Act::Accept => self.close_tour(),
            Act::Left | Act::Back if self.tour_page > 0 => self.tour_page -= 1,
            Act::Back | Act::Settings => self.close_tour(),
            _ => {}
        }
    }

    /// Os avisos do rodapé mudam na primeira e na última página.
    pub(crate) fn tour_hints(&self) -> &'static [(&'static str, &'static str)] {
        match self.tour_page {
            0 => &[("A", "Próximo"), ("B", "Pular")],
            n if n + 1 == PAGES.len() => &[("A", "Começar a jogar"), ("B", "Voltar")],
            _ => &[("A", "Próximo"), ("B", "Voltar")],
        }
    }

    pub(crate) fn draw_tour(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 246));
        let card = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y - 20.0 * u),
            Vec2::new(980.0 * u, 640.0 * u),
        );
        p.rect_filled(card, cr(32.0 * u), Color32::from_rgb(22, 22, 34));
        p.rect_stroke(
            card,
            cr(32.0 * u),
            Stroke::new(2.0_f32, rgba(accent, 150)),
            StrokeKind::Inside,
        );
        let page = self.tour_page.min(PAGES.len() - 1);
        let (title, sub, rows) = PAGES[page];
        text(
            p,
            Pos2::new(card.center().x, card.top() + 80.0 * u),
            Align2::CENTER_CENTER,
            title,
            bold(52.0 * u),
            Color32::WHITE,
        );
        text(
            p,
            Pos2::new(card.center().x, card.top() + 142.0 * u),
            Align2::CENTER_CENTER,
            sub,
            reg(22.0 * u),
            Color32::from_gray(170),
        );
        // linhas centralizadas na altura que sobra, com os botões alinhados numa coluna
        let many = rows.len() > 4;
        let row_h = if many { 68.0 * u } else { 82.0 * u };
        // ícones ocupam pouco: o texto chega mais perto deles do que dos botões
        let column = if icon_glyph(rows[0].0[0]).is_some() {
            200.0
        } else {
            320.0
        };
        let mut y = card.center().y + if many { 56.0 } else { 40.0 } * u - row_h * (rows.len() as f32 - 1.0) / 2.0;
        let big = rows.len() == 1;
        let k = if big { u * 2.0 } else { u * 1.35 };
        for (buttons, label) in rows {
            let mut x = if big {
                // o atalho vai grande e no meio, com a explicação embaixo
                card.center().x - self.tour_chips(&p.with_clip_rect(Rect::NOTHING), Pos2::ZERO, buttons, k) / 2.0
            } else {
                card.left() + 100.0 * u
            };
            x += self.tour_chips(p, Pos2::new(x, y), buttons, k);
            if big {
                text(
                    p,
                    Pos2::new(card.center().x, y + 82.0 * u),
                    Align2::CENTER_CENTER,
                    label,
                    reg(27.0 * u),
                    Color32::WHITE,
                );
            } else {
                text(
                    p,
                    Pos2::new((card.left() + column * u).max(x + 30.0 * u), y),
                    Align2::LEFT_CENTER,
                    label,
                    reg(28.0 * u),
                    Color32::WHITE,
                );
            }
            y += row_h;
        }
        for i in 0..PAGES.len() {
            let c = Pos2::new(
                card.center().x + (i as f32 - (PAGES.len() as f32 - 1.0) / 2.0) * 30.0 * u,
                card.bottom() - 40.0 * u,
            );
            if i == page {
                p.circle_filled(c, 8.0 * u, rgba(accent, 255));
            } else {
                p.circle_filled(c, 6.0 * u, Color32::from_white_alpha(60));
            }
        }
        if ui.interact(card, egui::Id::new("tour"), Sense::click()).clicked() {
            self.apply_tour(Act::Accept);
        }
    }

    /// Desenha os botões (ou teclas) de uma linha e devolve a largura usada.
    fn tour_chips(&self, p: &egui::Painter, pos: Pos2, buttons: &[&str], u: f32) -> f32 {
        let mut x = pos.x;
        for (n, b) in buttons.iter().enumerate() {
            if n > 0 {
                x += 8.0 * u;
            }
            x += if let Some(icon) = icon_glyph(b) {
                let c = Pos2::new(x + 16.0 * u, pos.y);
                p.circle_filled(c, 20.0 * u, Color32::from_white_alpha(22));
                if ICONS_OK.load(Ordering::Relaxed) {
                    text(
                        p,
                        c,
                        Align2::CENTER_CENTER,
                        &icon.to_string(),
                        egui::FontId::new(20.0 * u, egui::FontFamily::Name("icons".into())),
                        Color32::WHITE,
                    );
                }
                32.0 * u
            } else if *b == "+" {
                let r = text(
                    p,
                    Pos2::new(x, pos.y),
                    Align2::LEFT_CENTER,
                    "+",
                    bold(22.0 * u),
                    Color32::from_gray(170),
                );
                r.width()
            } else if self.keyboard {
                crate::ui::key_cap(p, Pos2::new(x, pos.y), chip_key(b, buttons.contains(&"+")), u)
            } else {
                pad_button(p, Pos2::new(x, pos.y), b, u)
            };
        }
        x - pos.x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_shortcut_shown_on_the_keyboard_is_the_one_that_works() {
        let (_, _, rows) = PAGES[PAGES.len() - 1];
        let keys: Vec<&str> = rows[0].0.iter().map(|b| chip_key(b, true)).collect();
        assert_eq!(keys, ["Backspace", "+", "Enter"]);
        assert_eq!(chip_key("START", false), "O", "fora do jogo, Configurações é a tecla O");
    }
}
