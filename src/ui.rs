//! Primitivas de desenho reutilizáveis.
use egui::{
    epaint::Vertex, Align2, Color32, CornerRadius, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind, TextureId, Vec2,
};

pub const BG: Color32 = Color32::from_rgb(9, 9, 16);

pub fn cr(r: f32) -> CornerRadius {
    CornerRadius::same(r.clamp(0.0, 255.0) as u8)
}
pub fn rgba(c: [u8; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn reg(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn lerp_rgb(a: [f32; 3], b: [u8; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] as f32 - a[0]) * t,
        a[1] + (b[1] as f32 - a[1]) * t,
        a[2] + (b[2] as f32 - a[2]) * t,
    ]
}
pub fn to_u8(c: [f32; 3]) -> [u8; 3] {
    [c[0] as u8, c[1] as u8, c[2] as u8]
}

/// Retângulo com gradiente por canto (tl, tr, br, bl).
pub fn grad_rect(p: &Painter, r: Rect, c: [Color32; 4]) {
    let mut m = Mesh::default();
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    for i in 0..4 {
        m.vertices.push(Vertex {
            pos: pts[i],
            uv: egui::epaint::WHITE_UV,
            color: c[i],
        });
    }
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(Shape::mesh(m));
}

/// Desenha textura cobrindo `r` (corte central).
pub fn image_cover(p: &Painter, tex: TextureId, size: Vec2, r: Rect, tint: Color32) {
    let ar = size.x / size.y;
    let rar = r.width() / r.height();
    let uv = if ar > rar {
        let f = rar / ar;
        Rect::from_min_max(Pos2::new((1.0 - f) / 2.0, 0.0), Pos2::new((1.0 + f) / 2.0, 1.0))
    } else {
        let f = ar / rar;
        Rect::from_min_max(Pos2::new(0.0, (1.0 - f) / 2.0), Pos2::new(1.0, (1.0 + f) / 2.0))
    };
    p.image(tex, r, uv, tint);
}

pub fn text(p: &Painter, pos: Pos2, a: Align2, s: &str, font: FontId, c: Color32) -> Rect {
    p.text(pos, a, s, font, c)
}

pub fn text_width(p: &Painter, s: &str, font: &FontId) -> f32 {
    p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x
}

pub fn ellipsize(p: &Painter, s: &str, font: &FontId, max_w: f32) -> String {
    if text_width(p, s, font) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let t: String = chars.iter().collect::<String>() + "…";
        if text_width(p, &t, font) <= max_w {
            return t;
        }
    }
    "…".into()
}

pub fn shadow(p: &Painter, r: Rect, radius: f32, strength: u8) {
    for k in 1..=7 {
        let g = k as f32 * 5.0;
        p.rect_filled(
            r.expand(g).translate(Vec2::new(0.0, g * 0.6)),
            cr(radius + g),
            Color32::from_black_alpha(strength / (k as u8 + 1)),
        );
    }
}

pub fn glow(p: &Painter, r: Rect, radius: f32, c: [u8; 3]) {
    for k in 0..7 {
        let g = k as f32 * 4.0;
        let a = (90.0 * (1.0 - k as f32 / 7.0)) as u8;
        p.rect_stroke(
            r.expand(g),
            cr(radius + g),
            Stroke::new(3.0_f32, rgba(c, a)),
            StrokeKind::Outside,
        );
    }
}

/// Bolha de botão de controle (A/B/X/Y) ou etiqueta (LB/RB).
pub fn pad_button(p: &Painter, pos: Pos2, label: &str, u: f32) -> f32 {
    let r = 15.0 * u;
    let (col, pill) = match label {
        "A" => (Color32::from_rgb(76, 189, 96), false),
        "B" => (Color32::from_rgb(224, 74, 74), false),
        "X" => (Color32::from_rgb(70, 130, 235), false),
        "Y" => (Color32::from_rgb(242, 190, 50), false),
        _ => (Color32::from_rgb(90, 92, 110), true),
    };
    if pill {
        let w = text_width(p, label, &bold(13.0 * u)) + 20.0 * u;
        let rect = Rect::from_min_size(Pos2::new(pos.x, pos.y - r), Vec2::new(w, r * 2.0));
        p.rect_filled(rect, cr(r), col);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            bold(13.0 * u),
            Color32::WHITE,
        );
        w
    } else {
        let c = Pos2::new(pos.x + r, pos.y);
        p.circle_filled(c, r, col);
        p.text(
            c,
            Align2::CENTER_CENTER,
            label,
            bold(16.0 * u),
            Color32::from_rgb(12, 12, 20),
        );
        r * 2.0
    }
}

/// Uma tecla do teclado (quando é ele que está em uso, no lugar do botão do controle).
pub fn key_cap(p: &Painter, pos: Pos2, label: &str, u: f32) -> f32 {
    let r = 15.0 * u;
    let w = (text_width(p, label, &bold(13.0 * u)) + 18.0 * u).max(r * 2.0);
    let rect = Rect::from_min_size(Pos2::new(pos.x, pos.y - r), Vec2::new(w, r * 2.0));
    p.rect_filled(rect, cr(6.0 * u), Color32::from_rgb(150, 154, 172));
    let face = rect.shrink(2.0 * u).translate(Vec2::new(0.0, -u));
    p.rect_filled(face, cr(5.0 * u), Color32::from_rgb(232, 234, 242));
    p.text(
        face.center(),
        Align2::CENTER_CENTER,
        label,
        bold(13.0 * u),
        Color32::from_rgb(12, 12, 20),
    );
    w
}

pub fn triangle(p: &Painter, c: Pos2, s: f32, col: Color32) {
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(c.x - s * 0.55, c.y - s),
            Pos2::new(c.x - s * 0.55, c.y + s),
            Pos2::new(c.x + s * 0.95, c.y),
        ],
        col,
        Stroke::NONE,
    ));
}

pub fn star(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let mut pts = vec![];
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rr = if i % 2 == 0 { r } else { r * 0.45 };
        pts.push(Pos2::new(c.x + ang.cos() * rr, c.y + ang.sin() * rr));
    }
    p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

pub fn spinner(p: &Painter, c: Pos2, r: f32, t: f64, col: Color32) {
    let n = 28;
    let mut pts = vec![];
    let start = t as f32 * 5.0;
    for i in 0..=n {
        let a = start + i as f32 / n as f32 * 4.2;
        pts.push(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r));
    }
    p.add(Shape::line(pts, Stroke::new(r * 0.16, col)));
}

/// Imagem com cantos arredondados (malha texturizada), recorte "cover" central.
pub fn rounded_image(p: &Painter, tex: TextureId, size: Vec2, r: Rect, radius: f32, tint: Color32) {
    let ar = size.x / size.y;
    let rar = r.width() / r.height();
    let (u0, u1, v0, v1) = if ar > rar {
        let f = rar / ar;
        ((1.0 - f) / 2.0, (1.0 + f) / 2.0, 0.0, 1.0)
    } else {
        let f = ar / rar;
        (0.0, 1.0, (1.0 - f) / 2.0, (1.0 + f) / 2.0)
    };
    let uv_of = |pos: Pos2| {
        Pos2::new(
            u0 + (pos.x - r.left()) / r.width() * (u1 - u0),
            v0 + (pos.y - r.top()) / r.height() * (v1 - v0),
        )
    };
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut pts: Vec<Pos2> = vec![];
    let steps = 8;
    let corners = [
        (Pos2::new(r.right() - rad, r.top() + rad), -90.0f32),
        (Pos2::new(r.right() - rad, r.bottom() - rad), 0.0),
        (Pos2::new(r.left() + rad, r.bottom() - rad), 90.0),
        (Pos2::new(r.left() + rad, r.top() + rad), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=steps {
            let a = (start + 90.0 * i as f32 / steps as f32).to_radians();
            pts.push(Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad));
        }
    }
    let mut m = Mesh::with_texture(tex);
    let c = r.center();
    m.vertices.push(Vertex {
        pos: c,
        uv: uv_of(c),
        color: tint,
    });
    for q in &pts {
        m.vertices.push(Vertex {
            pos: *q,
            uv: uv_of(*q),
            color: tint,
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    p.add(Shape::mesh(m));
}
