//! As telas grandes do tutorial: os videogames suportados, o controle inteiro e o teclado inteiro.
use super::*;

const GREEN: Color32 = Color32::from_rgb(76, 189, 96);
const RED: Color32 = Color32::from_rgb(224, 74, 74);
const BLUE: Color32 = Color32::from_rgb(70, 130, 235);
const YELLOW: Color32 = Color32::from_rgb(242, 190, 50);
const MOVE: Color32 = Color32::from_rgb(140, 104, 232);
const AIM: Color32 = Color32::from_rgb(46, 170, 178);
const SHOULDER: Color32 = Color32::from_rgb(226, 132, 58);
const SYSTEM: Color32 = Color32::from_rgb(120, 124, 150);

/// (linha, coluna, largura em teclas, tecla, o que faz, cor). Tecla sem função fica apagada (texto vazio).
type Key = (u8, f32, f32, &'static str, &'static str, Color32);

const OFF: Color32 = Color32::TRANSPARENT;

pub(crate) const KEYBOARD: [Key; 45] = [
    (0, 0.0, 1.0, "Esc", "Voltar", RED),
    (0, 1.0, 1.0, "1", "LT", SHOULDER),
    (0, 2.0, 1.0, "2", "L3", SYSTEM),
    (0, 3.0, 1.0, "3", "RT", SHOULDER),
    (0, 4.0, 1.0, "4", "R3", SYSTEM),
    (0, 5.0, 1.0, "5", "", OFF),
    (0, 6.0, 1.0, "6", "", OFF),
    (0, 7.0, 1.0, "7", "", OFF),
    (0, 8.0, 1.0, "8", "", OFF),
    (0, 9.0, 1.0, "9", "", OFF),
    (0, 10.0, 1.0, "0", "", OFF),
    (0, 11.0, 2.0, "Backspace", "Select · Buscar", SYSTEM),
    (1, 0.5, 1.0, "Q", "LB", SHOULDER),
    (1, 1.5, 1.0, "W", "▲", MOVE),
    (1, 2.5, 1.0, "E", "RB", SHOULDER),
    (1, 3.5, 1.0, "R", "", OFF),
    (1, 4.5, 1.0, "T", "▲", AIM),
    (1, 5.5, 1.0, "Y", "", OFF),
    (1, 6.5, 1.0, "U", "", OFF),
    (1, 7.5, 1.0, "I", "Y", YELLOW),
    (1, 8.5, 1.0, "O", "Config.", SYSTEM),
    (1, 9.5, 1.0, "P", "", OFF),
    (2, 0.8, 1.0, "A", "◄", MOVE),
    (2, 1.8, 1.0, "S", "▼", MOVE),
    (2, 2.8, 1.0, "D", "►", MOVE),
    (2, 3.8, 1.0, "F", "◄", AIM),
    (2, 4.8, 1.0, "G", "▼", AIM),
    (2, 5.8, 1.0, "H", "►", AIM),
    (2, 6.8, 1.0, "J", "X", BLUE),
    (2, 7.8, 1.0, "K", "A", GREEN),
    (2, 8.8, 1.0, "L", "B", RED),
    (2, 10.3, 2.4, "Enter", "Start · Jogar", GREEN),
    (3, 1.3, 1.0, "Z", "", OFF),
    (3, 2.3, 1.0, "X", "", OFF),
    (3, 3.3, 1.0, "C", "", OFF),
    (3, 4.3, 1.0, "V", "", OFF),
    (3, 5.3, 1.0, "B", "", OFF),
    (3, 6.3, 1.0, "N", "", OFF),
    (3, 7.3, 1.0, "M", "", OFF),
    (3, 14.4, 1.0, "↑", "Mover", MOVE),
    (4, 13.4, 1.0, "←", "Mover", MOVE),
    (4, 14.4, 1.0, "↓", "Mover", MOVE),
    (4, 15.4, 1.0, "→", "Mover", MOVE),
    (4, 0.0, 1.0, "F5", "Buscar", SYSTEM),
    (4, 1.0, 1.0, "F11", "Tela", SYSTEM),
];

pub(crate) fn draw_keyboard(p: &egui::Painter, center: Pos2, u: f32) {
    let step = 82.0 * u;
    let (width, height) = (16.4 * step, 5.0 * step);
    let origin = Pos2::new(center.x - width / 2.0, center.y - height / 2.0);
    for (row, col, w, key, what, color) in KEYBOARD {
        let r = Rect::from_min_size(
            origin + Vec2::new(col * step, f32::from(row) * step),
            Vec2::new(w * step, step).shrink_by(8.0 * u),
        );
        let used = !what.is_empty();
        p.rect_filled(
            r,
            cr(10.0 * u),
            if used { color } else { Color32::from_white_alpha(14) },
        );
        let ink = if color == YELLOW || color == GREEN {
            Color32::from_rgb(12, 12, 20)
        } else {
            Color32::WHITE
        };
        text(
            p,
            if used {
                Pos2::new(r.center().x, r.top() + 24.0 * u)
            } else {
                r.center()
            },
            Align2::CENTER_CENTER,
            key,
            bold(22.0 * u),
            if used { ink } else { Color32::from_gray(110) },
        );
        if used {
            text(
                p,
                Pos2::new(r.center().x, r.bottom() - 18.0 * u),
                Align2::CENTER_CENTER,
                what,
                reg(14.0 * u),
                ink,
            );
        }
    }
}

trait Shrink {
    fn shrink_by(self, by: f32) -> Vec2;
}
impl Shrink for Vec2 {
    fn shrink_by(self, by: f32) -> Vec2 {
        Vec2::new(self.x - by, self.y - by)
    }
}

/// (ponto no desenho do controle, lado do texto, altura do texto, botão, o que faz)
type Callout = ((f32, f32), f32, f32, &'static str, &'static str);

pub(crate) const CALLOUTS: [Callout; 6] = [
    ((-210.0, -205.0), -1.0, -220.0, "LT", "Pular 8 jogos para trás"),
    ((-200.0, -160.0), -1.0, -145.0, "LB", "Videogame anterior"),
    ((-160.0, -60.0), -1.0, -45.0, "Analógico", "Navegar"),
    ((-80.0, 55.0), -1.0, 75.0, "Direcional", "Navegar"),
    ((210.0, -205.0), 1.0, -220.0, "RT", "Pular 8 jogos para a frente"),
    ((200.0, -160.0), 1.0, -145.0, "RB", "Próximo videogame"),
];

/// Os quatro botões da frente têm cor própria: a legenda usa a cor, sem linhas cruzando o desenho.
const FACE: [(&str, &str, Color32); 4] = [
    ("A", "Jogar e confirmar", GREEN),
    ("B", "Voltar", RED),
    ("X", "Opções do jogo", BLUE),
    ("Y", "Favorito", YELLOW),
];

/// (grupo das Configurações, opção, o que dá para fazer)
pub(crate) const SETTINGS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Imagem e som",
        &[
            ("Aumentar a resolução", "720p, 1080p, 2K ou 4K"),
            ("Modo ultra desempenho", "PC fraco; vem desligado"),
            ("Renderizador e VSync", "Vulkan, DirectX, OpenGL"),
            ("FPS, CPU, GPU e memória", "mostrar no jogo"),
            ("Tela cheia", "nos jogos e no Aurora"),
            ("Capas em 3D", "ligar ou desligar"),
            ("Música do jogo", "PSP, PS3 e 3DS"),
        ],
    ),
    (
        "Biblioteca de jogos",
        &[
            ("Pastas de jogos", "adicionar e remover"),
            ("Atualizar biblioteca", "procurar jogos novos"),
            ("Jogos ocultos", "mostrar de novo"),
        ],
    ),
    (
        "Emuladores e jogadores",
        &[
            ("Loja de emuladores", "baixar e atualizar"),
            ("Detectar emuladores", "procurar nos discos"),
            ("Caminho do emulador", "escolher à mão"),
            ("Perfil de cada jogador", "um por controle"),
        ],
    ),
    (
        "Saves na nuvem",
        &[
            ("Serviço e pasta", "OneDrive ou Dropbox"),
            ("Sincronização", "automática"),
            ("Enviar ou baixar", "quando você quiser"),
        ],
    ),
];

pub(crate) fn draw_settings(p: &egui::Painter, center: Pos2, u: f32) {
    let row_h = 45.0 * u;
    let top = center.y - 237.0 * u;
    // esquerda: imagem e som, e biblioteca; direita: emuladores e nuvem
    let mut y = [top, top];
    for (i, (group, items)) in SETTINGS.iter().enumerate() {
        let side = usize::from(i >= 2);
        let x = center.x + if side == 0 { -680.0 } else { 20.0 } * u;
        text(
            p,
            Pos2::new(x, y[side]),
            Align2::LEFT_CENTER,
            group,
            bold(24.0 * u),
            Color32::from_rgb(150, 140, 245),
        );
        y[side] += row_h;
        for (name, what) in *items {
            let line = Rect::from_min_size(
                Pos2::new(x, y[side] - (row_h - 6.0 * u) / 2.0),
                Vec2::new(660.0 * u, row_h - 6.0 * u),
            );
            p.rect_filled(line, cr(10.0 * u), Color32::from_white_alpha(12));
            text(
                p,
                Pos2::new(x + 18.0 * u, y[side]),
                Align2::LEFT_CENTER,
                name,
                reg(21.0 * u),
                Color32::WHITE,
            );
            text(
                p,
                Pos2::new(line.right() - 18.0 * u, y[side]),
                Align2::RIGHT_CENTER,
                what,
                reg(19.0 * u),
                Color32::from_gray(185),
            );
            y[side] += row_h;
        }
        y[side] += 14.0 * u;
    }
}

/// (videogame, cor, emuladores): sai da própria tabela do programa, para a tela nunca ficar desatualizada.
pub(crate) fn supported() -> Vec<(&'static str, [u8; 3], String)> {
    crate::systems::SYSTEMS
        .iter()
        .map(|s| {
            let names: Vec<&str> = s
                .emus
                .iter()
                .filter_map(|id| crate::emulators::by_id(id))
                // "Mesen (NES)" -> "Mesen": o videogame já está na mesma linha
                .map(|e| e.name.split(" (").next().unwrap_or(e.name))
                .collect();
            (s.name, s.color, names.join(" ou "))
        })
        .collect()
}

pub(crate) fn draw_systems(p: &egui::Painter, center: Pos2, u: f32) {
    let list = supported();
    let rows = list.len().div_ceil(2);
    let row_h = (520.0 / rows as f32).min(54.0) * u;
    let column = 700.0 * u;
    let top = center.y - row_h * (rows as f32 - 1.0) / 2.0;
    for (i, (name, color, emu)) in list.iter().enumerate() {
        let x = center.x - column + (i / rows) as f32 * column + 20.0 * u;
        let y = top + (i % rows) as f32 * row_h;
        let line = Rect::from_center_size(Pos2::new(x + 320.0 * u, y), Vec2::new(660.0 * u, row_h - 6.0 * u));
        p.rect_filled(line, cr(10.0 * u), Color32::from_white_alpha(12));
        p.circle_filled(Pos2::new(x + 14.0 * u, y), 7.0 * u, rgba(*color, 255));
        text(
            p,
            Pos2::new(x + 34.0 * u, y),
            Align2::LEFT_CENTER,
            name,
            reg(22.0 * u),
            Color32::WHITE,
        );
        text(
            p,
            Pos2::new(line.right() - 18.0 * u, y),
            Align2::RIGHT_CENTER,
            emu,
            bold(21.0 * u),
            Color32::from_gray(200),
        );
    }
}

pub(crate) fn draw_gamepad(p: &egui::Painter, center: Pos2, u: f32) {
    let at = |x: f32, y: f32| center + Vec2::new(x * u, y * u);
    let body = Color32::from_rgb(52, 54, 74);
    // gatilhos e botões de cima
    for side in [-1.0f32, 1.0] {
        p.rect_filled(
            Rect::from_center_size(at(side * 185.0, -205.0), Vec2::new(100.0 * u, 34.0 * u)),
            cr(14.0 * u),
            SHOULDER,
        );
        p.rect_filled(
            Rect::from_center_size(at(side * 170.0, -160.0), Vec2::new(150.0 * u, 34.0 * u)),
            cr(14.0 * u),
            SHOULDER,
        );
        // empunhaduras
        p.circle_filled(at(side * 185.0, 75.0), 100.0 * u, body);
    }
    p.rect_filled(
        Rect::from_center_size(at(0.0, -35.0), Vec2::new(490.0 * u, 210.0 * u)),
        cr(100.0 * u),
        body,
    );
    // analógicos
    for (x, y, color) in [(-160.0, -60.0, MOVE), (80.0, 40.0, AIM)] {
        p.circle_filled(at(x, y), 44.0 * u, Color32::from_rgb(24, 25, 38));
        p.circle_filled(at(x, y), 28.0 * u, color);
    }
    // direcional
    for size in [Vec2::new(88.0, 30.0), Vec2::new(30.0, 88.0)] {
        p.rect_filled(Rect::from_center_size(at(-80.0, 45.0), size * u), cr(7.0 * u), MOVE);
    }
    for (x, y, letter, color) in [
        (160.0, -98.0, "Y", YELLOW),
        (122.0, -60.0, "X", BLUE),
        (198.0, -60.0, "B", RED),
        (160.0, -22.0, "A", GREEN),
    ] {
        p.circle_filled(at(x, y), 21.0 * u, color);
        text(
            p,
            at(x, y),
            Align2::CENTER_CENTER,
            letter,
            bold(20.0 * u),
            Color32::from_rgb(12, 12, 20),
        );
    }
    for x in [-52.0, 52.0] {
        p.rect_filled(
            Rect::from_center_size(at(x, -85.0), Vec2::new(46.0 * u, 22.0 * u)),
            cr(11.0 * u),
            SYSTEM,
        );
    }
    // legendas, com uma linha até o botão
    let thin = Stroke::new(1.5_f32 * u, Color32::from_white_alpha(70));
    let label = |anchor: Pos2, align: Align2, button: &str, what: &str| {
        text(
            p,
            anchor + Vec2::new(0.0, -11.0 * u),
            align,
            button,
            bold(23.0 * u),
            Color32::WHITE,
        );
        text(
            p,
            anchor + Vec2::new(0.0, 15.0 * u),
            align,
            what,
            reg(19.0 * u),
            Color32::from_gray(175),
        );
    };
    for ((x, y), side, ty, button, what) in CALLOUTS {
        let end = at(side * 340.0, ty);
        p.line_segment([at(x, y), end], thin);
        let align = if side < 0.0 {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        };
        label(end + Vec2::new(side * 12.0 * u, 0.0), align, button, what);
    }
    for (x, button, what) in [(-52.0, "SELECT", "Buscar"), (52.0, "START", "Ajustes")] {
        p.line_segment([at(x, -85.0), at(x, -168.0)], thin);
        label(at(x, -196.0), Align2::CENTER_CENTER, button, what);
    }
    for (i, (button, what, color)) in FACE.into_iter().enumerate() {
        let y = -55.0 + i as f32 * 66.0;
        let c = at(362.0, y);
        p.circle_filled(c, 21.0 * u, color);
        text(
            p,
            c,
            Align2::CENTER_CENTER,
            button,
            bold(20.0 * u),
            Color32::from_rgb(12, 12, 20),
        );
        text(
            p,
            c + Vec2::new(36.0 * u, 0.0),
            Align2::LEFT_CENTER,
            what,
            reg(21.0 * u),
            Color32::WHITE,
        );
    }
    text(
        p,
        at(0.0, 250.0),
        Align2::CENTER_CENTER,
        "Durante o jogo: segure SELECT + START para abrir o menu",
        bold(22.0 * u),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_supported_console_is_listed_with_its_emulator() {
        let list = supported();
        assert_eq!(list.len(), crate::systems::SYSTEMS.len());
        assert!(
            list.iter().all(|(_, _, emu)| !emu.is_empty() && !emu.contains('(')),
            "{list:?}"
        );
        assert!(list.iter().any(|(n, _, e)| *n == "PlayStation 2" && e == "PCSX2"));
    }

    #[test]
    fn the_tour_names_every_resolution_the_settings_offer() {
        let what = SETTINGS[0].1[0].1;
        for r in ["720p", "1080p", "2K", "4K"] {
            assert!(what.contains(r), "{r}");
        }
    }

    #[test]
    fn the_tour_presents_the_ultra_performance_mode() {
        assert!(SETTINGS[0].1.iter().any(|(n, _)| *n == "Modo ultra desempenho"));
        // as duas listas da esquerda dividem a coluna: com mais linhas, os pontos da página passam por cima
        assert!(SETTINGS[0].1.len() + SETTINGS[1].1.len() <= 10);
    }

    #[test]
    fn the_drawn_keyboard_matches_the_keys_that_work() {
        for (key, button) in [("K", "A"), ("L", "B"), ("J", "X"), ("I", "Y"), ("Q", "LB"), ("E", "RB")] {
            let k = KEYBOARD.iter().find(|k| k.3 == key).unwrap();
            assert_eq!(k.4, button, "{key}");
        }
        assert!(KEYBOARD.iter().any(|k| k.3 == "Enter" && k.4.starts_with("Start")));
        assert!(KEYBOARD.iter().any(|k| k.3 == "Backspace" && k.4.starts_with("Select")));
    }
}
