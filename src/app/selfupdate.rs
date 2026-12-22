//! Atualização do próprio Aurora: tela com as novidades da versão e a troca do programa, sem sair do Aurora.
use super::*;
use crate::selfupdate::{self, AppRelease};

/// Estado da tela de atualização.
#[derive(Default)]
pub(crate) struct AppUpd {
    pub rel: Option<AppRelease>,
    pub error: Option<String>,
    pub scroll: usize,
    pub fetch_rx: Option<Receiver<Result<AppRelease, String>>>,
    pub prog: Option<Arc<crate::store::Progress>>,
    pub work_rx: Option<Receiver<Result<(), String>>>,
    pub applied: bool,
}

impl App {
    /// Abre a tela com as novidades da versão nova (busca as notas na hora).
    pub(crate) fn open_app_update(&mut self, ctx: &Context) {
        self.screen = Screen::Update;
        let mut st = AppUpd::default();
        let (tx, rx) = crossbeam_channel::unbounded();
        st.fetch_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(selfupdate::fetch_latest());
            ctx.request_repaint();
        });
        self.app_upd = Some(st);
    }

    pub(crate) fn poll_selfupdate(&mut self, ctx: &Context) {
        let Some(st) = self.app_upd.as_mut() else { return };
        if let Some(rx) = &st.fetch_rx {
            if let Ok(r) = rx.try_recv() {
                st.fetch_rx = None;
                match r {
                    Ok(rel) => {
                        crate::paths::dbg(&format!("update notes {}: {} lines", rel.tag, rel.notes.len()));
                        st.rel = Some(rel);
                    }
                    Err(e) => {
                        crate::paths::dbg(&format!("update error: {e}"));
                        st.error = Some(e);
                    }
                }
            }
        }
        let finished = st.work_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(r) = finished {
            st.work_rx = None;
            st.prog = None;
            match r {
                Ok(()) => {
                    crate::paths::dbg("update applied");
                    st.applied = true;
                    if std::env::var_os("AURORA_UPDATE_NORESTART").is_none() {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = std::process::Command::new(exe).spawn();
                        }
                        std::process::exit(0);
                    }
                }
                Err(e) => {
                    crate::paths::dbg(&format!("update error: {e}"));
                    st.error = Some(e);
                }
            }
            ctx.request_repaint();
        }
    }

    pub(crate) fn apply_update(&mut self, ctx: &Context, a: Act) {
        let Some(st) = self.app_upd.as_mut() else {
            self.screen = Screen::Settings;
            return;
        };
        let busy = st.work_rx.is_some();
        match a {
            Act::Back | Act::Settings if !busy => {
                self.app_upd = None;
                self.screen = Screen::Settings;
            }
            Act::Up => st.scroll = st.scroll.saturating_sub(1),
            Act::Down => st.scroll += 1,
            Act::PageUp => st.scroll = st.scroll.saturating_sub(8),
            Act::PageDown => st.scroll += 8,
            Act::Accept if !busy && !st.applied => {
                let Some(rel) = st.rel.clone() else { return };
                st.error = None;
                let prog = Arc::new(crate::store::Progress::default());
                st.prog = Some(prog.clone());
                let (tx, rx) = crossbeam_channel::unbounded();
                st.work_rx = Some(rx);
                let ctx = ctx.clone();
                crate::paths::dbg(&format!("update download {}", rel.tag));
                std::thread::spawn(move || {
                    let c2 = ctx.clone();
                    let r = selfupdate::download(&rel, &prog, &move || c2.request_repaint())
                        .and_then(|f| selfupdate::replace_current(&f))
                        .map(|_| selfupdate::update_installed_version(&rel.tag));
                    let _ = tx.send(r);
                    ctx.request_repaint();
                });
            }
            _ => {}
        }
    }

    pub(crate) fn draw_update(&mut self, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 252));
        let panel = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y - 10.0 * u),
            Vec2::new(1280.0 * u, 820.0 * u),
        );
        let Some(st) = self.app_upd.as_mut() else { return };
        let title = match &st.rel {
            Some(r) => format!("Aurora {} disponível", r.tag),
            None => "Atualização do Aurora".to_string(),
        };
        let mut tx = panel.left();
        if ICONS_OK.load(Ordering::Relaxed) {
            let b = Rect::from_min_size(Pos2::new(panel.left(), panel.top() - 76.0 * u), Vec2::splat(60.0 * u));
            p.rect_filled(b, cr(16.0 * u), rgba(accent, 200));
            text(
                p,
                b.center(),
                Align2::CENTER_CENTER,
                &'\u{E896}'.to_string(),
                egui::FontId::new(34.0 * u, egui::FontFamily::Name("icons".into())),
                Color32::WHITE,
            );
            tx = b.right() + 22.0 * u;
        }
        text(
            p,
            Pos2::new(tx, panel.top() - 14.0 * u),
            Align2::LEFT_BOTTOM,
            &title,
            bold(48.0 * u),
            Color32::WHITE,
        );
        text(
            p,
            Pos2::new(panel.right(), panel.top() - 22.0 * u),
            Align2::RIGHT_BOTTOM,
            &format!("Você usa a versão {}", env!("CARGO_PKG_VERSION")),
            reg(20.0 * u),
            Color32::from_gray(150),
        );
        let box_r = Rect::from_min_max(
            Pos2::new(panel.left(), panel.top() + 10.0 * u),
            Pos2::new(panel.right(), panel.bottom() - 120.0 * u),
        );
        p.rect_filled(box_r, cr(16.0 * u), Color32::from_white_alpha(12));
        let clip = p.with_clip_rect(box_r);
        text(
            &clip,
            Pos2::new(box_r.left() + 30.0 * u, box_r.top() + 24.0 * u),
            Align2::LEFT_TOP,
            "O que mudou",
            bold(26.0 * u),
            rgba(accent, 255),
        );
        let line_h = 40.0 * u;
        let top = box_r.top() + 78.0 * u;
        let vis = (((box_r.bottom() - top) / line_h) as usize).max(1);
        match &st.rel {
            Some(r) => {
                // as linhas longas quebram em várias (nada de "…"): o texto inteiro fica à vista
                let f = reg(23.0 * u);
                let width = box_r.width() - 80.0 * u;
                let lines: Vec<String> = r.notes.iter().flat_map(|l| wrap_line(p, l, &f, width)).collect();
                let max = lines.len().saturating_sub(vis);
                st.scroll = st.scroll.min(max);
                for (i, l) in lines.iter().skip(st.scroll).take(vis).enumerate() {
                    text(
                        &clip,
                        Pos2::new(box_r.left() + 30.0 * u, top + i as f32 * line_h),
                        Align2::LEFT_TOP,
                        l,
                        f.clone(),
                        Color32::from_gray(225),
                    );
                }
                if max > 0 {
                    text(
                        &clip,
                        Pos2::new(box_r.right() - 24.0 * u, box_r.bottom() - 16.0 * u),
                        Align2::RIGHT_BOTTOM,
                        "▲▼ rolar",
                        reg(18.0 * u),
                        Color32::from_gray(140),
                    );
                }
            }
            None if st.error.is_none() => {
                text(
                    &clip,
                    Pos2::new(box_r.left() + 30.0 * u, top),
                    Align2::LEFT_TOP,
                    "Buscando as novidades…",
                    reg(23.0 * u),
                    Color32::from_gray(180),
                );
            }
            None => {}
        }
        // rodapé: progresso, erro ou a ação
        let foot = Rect::from_min_max(
            Pos2::new(panel.left(), panel.bottom() - 96.0 * u),
            Pos2::new(panel.right(), panel.bottom() - 16.0 * u),
        );
        if let Some(e) = &st.error {
            text(
                p,
                foot.left_center(),
                Align2::LEFT_CENTER,
                &ellipsize(p, e, &reg(22.0 * u), foot.width()),
                reg(22.0 * u),
                Color32::from_rgb(255, 150, 90),
            );
        } else if st.applied {
            text(
                p,
                foot.left_center(),
                Align2::LEFT_CENTER,
                "Atualizado! O Aurora reabre sozinho.",
                bold(26.0 * u),
                Color32::from_rgb(120, 230, 150),
            );
        } else if let Some(pr) = &st.prog {
            let total = pr.total.load(Ordering::Relaxed).max(1);
            let done = pr.done.load(Ordering::Relaxed);
            let frac = (done as f32 / total as f32).clamp(0.0, 1.0);
            let label = if pr.phase.load(Ordering::Relaxed) == 0 {
                format!("Baixando… {} MB de {} MB", done >> 20, total >> 20)
            } else {
                "Conferindo o arquivo…".to_string()
            };
            text(
                p,
                Pos2::new(foot.left(), foot.top() + 14.0 * u),
                Align2::LEFT_CENTER,
                &label,
                reg(22.0 * u),
                Color32::from_gray(200),
            );
            let bar = Rect::from_min_size(
                Pos2::new(foot.left(), foot.top() + 40.0 * u),
                Vec2::new(foot.width(), 18.0 * u),
            );
            p.rect_filled(bar, cr(9.0 * u), Color32::from_white_alpha(25));
            p.rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, bar.height())),
                cr(9.0 * u),
                rgba(accent, 255),
            );
        } else if st.rel.is_some() {
            text(
                p,
                foot.left_center(),
                Align2::LEFT_CENTER,
                "Pressione A para atualizar agora. O Aurora baixa, troca e reabre sozinho.",
                reg(22.0 * u),
                Color32::from_gray(200),
            );
        }
    }
}

/// Quebra `line` em linhas que cabem em `width`, separando nas palavras. As continuações entram com recuo
/// quando a linha é um item de lista ("• ").
fn wrap_line(p: &egui::Painter, line: &str, f: &egui::FontId, width: f32) -> Vec<String> {
    let w = |s: &str| crate::ui::text_width(p, s, f);
    wrap_words(line, width, w)
}

/// Parte do `wrap_line` que não depende da tela (testável): `measure` dá a largura de um texto.
pub(crate) fn wrap_words(line: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let indent = if line.starts_with("• ") { "   " } else { "" };
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    for word in line.split(' ') {
        let try_line = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if cur.is_empty() || measure(&try_line) <= width {
            cur = try_line;
        } else {
            out.push(std::mem::take(&mut cur));
            cur = format!("{indent}{word}");
        }
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    use super::wrap_words;

    #[test]
    fn long_notes_wrap_into_lines_that_fit_and_lose_nothing() {
        let line = "• Game details now match the right game and a very long sentence follows here until it is wider than the box";
        let m = |s: &str| s.chars().count() as f32; // 1 unidade por letra
        let out = wrap_words(line, 40.0, m);
        assert!(out.len() > 2, "{out:?}");
        assert!(out.iter().all(|l| m(l) <= 40.0), "toda linha cabe: {out:?}");
        assert!(
            out[1..].iter().all(|l| l.starts_with("   ")),
            "continuação recuada: {out:?}"
        );
        let joined = out.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        assert_eq!(joined, line, "nenhuma palavra se perde");
        assert_eq!(wrap_words("curta", 40.0, m), ["curta"]);
        assert_eq!(wrap_words("", 40.0, m), [""], "linha vazia continua vazia");
        // palavra maior que a largura não trava nem some
        assert_eq!(
            wrap_words("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa b", 10.0, m).len(),
            2
        );
    }
}
