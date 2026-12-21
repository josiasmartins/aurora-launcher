//! Capa em 3D: a capa plana vira uma caixa de jogo em perspectiva (lombada à esquerda, sombra e brilho).
//! A geometria é pura (testável); o desenho usa malhas do egui, sem baixar nada.
use egui::{epaint::Vertex, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureId, Vec2};

/// Largura da lombada em relação à altura da frente.
const SPINE: f32 = 0.085;
/// Quanto as bordas que "fogem" para o fundo encolhem (fração da altura, em cima e embaixo).
const FRONT_FAR: f32 = 0.03;
const SPINE_FAR: f32 = 0.055;
/// Faixas verticais da frente, para a textura não entortar na perspectiva.
const STRIPS: usize = 12;

/// Os quatro cantos de cada face: esquerda-cima, direita-cima, direita-baixo, esquerda-baixo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box3d {
    pub front: [Pos2; 4],
    pub spine: [Pos2; 4],
}

/// Encaixa a caixa em `r` mantendo a proporção `ar` (largura/altura) da capa.
pub fn layout(r: Rect, ar: f32) -> Box3d {
    let ar = ar.clamp(0.3, 3.0);
    // altura da frente: cabe em r na altura e, somando a lombada, na largura
    let fh = (r.height() * 0.94).min(r.width() / (ar + SPINE));
    let fw = fh * ar;
    let sw = fh * SPINE;
    let total_w = fw + sw;
    let left = r.center().x - total_w / 2.0;
    let top = r.center().y - fh / 2.0;
    let bottom = top + fh;
    let edge_x = left + sw; // aresta mais perto de quem olha: frente e lombada se encontram aqui
    let right = edge_x + fw;
    let fi = fh * FRONT_FAR;
    let si = fh * SPINE_FAR;
    Box3d {
        front: [
            Pos2::new(edge_x, top),
            Pos2::new(right, top + fi),
            Pos2::new(right, bottom - fi),
            Pos2::new(edge_x, bottom),
        ],
        spine: [
            Pos2::new(left, top + si),
            Pos2::new(edge_x, top),
            Pos2::new(edge_x, bottom),
            Pos2::new(left, bottom - si),
        ],
    }
}

impl Box3d {
    /// Contorno da caixa inteira, no sentido horário.
    pub fn outline(&self) -> Vec<Pos2> {
        vec![
            self.spine[0],
            self.front[0],
            self.front[1],
            self.front[2],
            self.front[3],
            self.spine[3],
        ]
    }
}

fn vertex(pos: Pos2, u: f32, v: f32, c: Color32) -> Vertex {
    Vertex {
        pos,
        uv: Pos2::new(u, v),
        color: c,
    }
}

fn lerp(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// Quadrilátero com textura em faixas verticais (u0..u1 na horizontal, v 0..1), cor `c`.
fn textured_quad(p: &Painter, tex: TextureId, q: [Pos2; 4], u0: f32, u1: f32, strips: usize, c: Color32) {
    let mut m = Mesh::with_texture(tex);
    for i in 0..=strips {
        let t = i as f32 / strips as f32;
        let u = u0 + (u1 - u0) * t;
        m.vertices.push(vertex(lerp(q[0], q[1], t), u, 0.0, c));
        m.vertices.push(vertex(lerp(q[3], q[2], t), u, 1.0, c));
    }
    for i in 0..strips as u32 {
        let k = i * 2;
        m.indices.extend_from_slice(&[k, k + 1, k + 2, k + 1, k + 3, k + 2]);
    }
    p.add(Shape::mesh(m));
}

/// Quadrilátero liso com cor por canto (esquerda-cima, direita-cima, direita-baixo, esquerda-baixo).
fn color_quad(p: &Painter, q: [Pos2; 4], c: [Color32; 4]) {
    let mut m = Mesh::default();
    for i in 0..4 {
        m.vertices
            .push(vertex(q[i], egui::epaint::WHITE_UV.x, egui::epaint::WHITE_UV.y, c[i]));
    }
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(Shape::mesh(m));
}

/// Desenha a capa `tex` (de tamanho `size`) como caixa 3D dentro de `r`. `tint` escurece quando o cartão não está em foco.
pub fn draw(p: &Painter, tex: TextureId, size: Vec2, r: Rect, tint: Color32) -> Box3d {
    let b = layout(r, size.x / size.y);
    // sombra no chão, embaixo da caixa
    let base = Rect::from_min_max(
        Pos2::new(b.spine[3].x + 4.0, b.front[3].y - 2.0),
        Pos2::new(b.front[2].x + 6.0, b.front[3].y + r.height() * 0.035),
    );
    for k in 0..5 {
        let g = k as f32 * 3.0;
        p.rect_filled(
            base.expand(g),
            egui::CornerRadius::same((base.height() / 2.0 + g) as u8),
            Color32::from_black_alpha(55 - k as u8 * 9),
        );
    }
    // lombada: a borda esquerda da própria capa, esticada e escurecida
    let dark = |f: f32| {
        Color32::from_rgba_unmultiplied(
            (tint.r() as f32 * f) as u8,
            (tint.g() as f32 * f) as u8,
            (tint.b() as f32 * f) as u8,
            tint.a(),
        )
    };
    textured_quad(p, tex, b.spine, 0.0, 0.05, 1, dark(0.55));
    color_quad(
        p,
        b.spine,
        [
            Color32::from_black_alpha(10),
            Color32::from_black_alpha(90),
            Color32::from_black_alpha(90),
            Color32::from_black_alpha(10),
        ],
    );
    // frente
    textured_quad(p, tex, b.front, 0.0, 1.0, STRIPS, tint);
    // brilho em diagonal, mais forte no canto de cima à esquerda
    color_quad(
        p,
        b.front,
        [
            Color32::from_white_alpha(46),
            Color32::from_white_alpha(8),
            Color32::from_white_alpha(0),
            Color32::from_white_alpha(14),
        ],
    );
    // sombra suave perto da lombada, dá volume
    let fw = b.front[1].x - b.front[0].x;
    let shade = [
        b.front[0],
        lerp(b.front[0], b.front[1], 0.06),
        lerp(b.front[3], b.front[2], 0.06),
        b.front[3],
    ];
    let _ = fw;
    color_quad(
        p,
        shade,
        [
            Color32::from_black_alpha(70),
            Color32::from_black_alpha(0),
            Color32::from_black_alpha(0),
            Color32::from_black_alpha(70),
        ],
    );
    // arestas
    let edge = Stroke::new(1.0_f32, Color32::from_white_alpha(70));
    p.add(Shape::line(vec![b.front[0], b.front[3]], edge));
    p.add(Shape::line(
        vec![b.spine[0], b.front[0], b.front[1]],
        Stroke::new(1.0_f32, Color32::from_white_alpha(90)),
    ));
    b
}

/// Contorno de seleção (brilho colorido + linha branca) seguindo o formato da caixa.
pub fn highlight(p: &Painter, b: &Box3d, accent: Color32) {
    let pts = b.outline();
    for k in (1..=5).rev() {
        let a = (70.0 / k as f32) as u8;
        p.add(Shape::closed_line(
            pts.clone(),
            Stroke::new(
                2.0 + k as f32 * 3.0,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a),
            ),
        ));
    }
    p.add(Shape::closed_line(pts, Stroke::new(3.0_f32, Color32::WHITE)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(300.0, 420.0))
    }

    fn inside(r: Rect, pts: &[Pos2]) -> bool {
        pts.iter().all(|p| r.expand(0.01).contains(*p))
    }

    #[test]
    fn the_box_always_fits_inside_the_card_for_any_cover_shape() {
        for ar in [0.5, 0.7, 0.9, 1.0, 1.4, 1.59] {
            let b = layout(rect(), ar);
            assert!(inside(rect(), &b.outline()), "ar {ar}: {b:?}");
        }
    }

    #[test]
    fn the_spine_is_on_the_left_and_shares_the_near_edge_with_the_front() {
        let b = layout(rect(), 0.75);
        assert_eq!(b.spine[1], b.front[0]);
        assert_eq!(b.spine[2], b.front[3]);
        assert!(b.spine[0].x < b.spine[1].x && b.front[0].x < b.front[1].x);
    }

    #[test]
    fn the_far_edges_are_shorter_so_it_looks_like_perspective() {
        let b = layout(rect(), 0.75);
        let near = b.front[3].y - b.front[0].y;
        assert!(b.front[2].y - b.front[1].y < near, "a frente encolhe para a direita");
        assert!(b.spine[3].y - b.spine[0].y < near, "a lombada encolhe para a esquerda");
    }

    #[test]
    fn the_front_keeps_the_cover_proportion() {
        let b = layout(rect(), 0.75);
        let w = b.front[1].x - b.front[0].x;
        let h = b.front[3].y - b.front[0].y;
        assert!((w / h - 0.75).abs() < 0.01, "{}", w / h);
    }

    #[test]
    fn the_box_is_centered_in_the_card() {
        let b = layout(rect(), 0.75);
        let o = b.outline();
        let (l, r) = (
            o.iter().map(|p| p.x).fold(f32::MAX, f32::min),
            o.iter().map(|p| p.x).fold(f32::MIN, f32::max),
        );
        assert!(((l + r) / 2.0 - rect().center().x).abs() < 0.5);
    }
}
