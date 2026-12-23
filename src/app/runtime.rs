//! Tela "falta um programa": aparece só quando o Visual C++ não está no PC. Um botão baixa e instala, e o Aurora
//! segue sozinho para o que o usuário pediu (abrir o jogo ou instalar o emulador).
use super::*;

/// O que fazer depois de instalado.
#[derive(Clone, Copy)]
pub(crate) enum Then {
    Launch(usize),
    StoreInstall,
}

pub(crate) struct Runtime {
    pub then: Then,
    /// Nome do emulador que precisa do programa.
    pub who: String,
    pub error: Option<String>,
    pub prog: Option<Arc<crate::store::Progress>>,
    pub rx: Option<Receiver<Result<(), String>>>,
}

impl App {
    pub(crate) fn ask_runtime(&mut self, who: &str, then: Then) {
        crate::paths::dbg(&format!("runtime missing for {who}"));
        self.runtime = Some(Runtime {
            then,
            who: who.to_string(),
            error: None,
            prog: None,
            rx: None,
        });
        self.screen = Screen::Runtime;
    }

    fn leave_runtime(&mut self) -> Option<Then> {
        let then = self.runtime.take().map(|r| r.then);
        self.screen = match then {
            Some(Then::StoreInstall) => Screen::Store,
            _ => Screen::Home,
        };
        then
    }

    pub(crate) fn apply_runtime(&mut self, ctx: &Context, a: Act) {
        let Some(st) = self.runtime.as_mut() else {
            self.screen = Screen::Home;
            return;
        };
        if st.rx.is_some() {
            return; // baixando ou instalando: espera
        }
        match a {
            Act::Back | Act::Settings => {
                self.leave_runtime();
            }
            Act::Accept => {
                st.error = None;
                let prog = Arc::new(crate::store::Progress::default());
                st.prog = Some(prog.clone());
                let (tx, rx) = crossbeam_channel::unbounded();
                st.rx = Some(rx);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let c2 = ctx.clone();
                    let _ = tx.send(crate::vcredist::install(&prog, &move || c2.request_repaint()));
                    ctx.request_repaint();
                });
            }
            _ => {}
        }
    }

    pub(crate) fn poll_runtime(&mut self, ctx: &Context) {
        let Some(st) = self.runtime.as_mut() else { return };
        let Some(r) = st.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        st.rx = None;
        st.prog = None;
        match r {
            Ok(()) => {
                crate::paths::dbg("runtime installed");
                self.toast("Pronto! Programa da Microsoft instalado.");
                match self.leave_runtime() {
                    Some(Then::Launch(i)) => self.launch(ctx, i),
                    Some(Then::StoreInstall) => self.apply_store(ctx, Act::Accept),
                    None => {}
                }
            }
            Err(e) => {
                crate::paths::dbg(&format!("runtime error: {e}"));
                st.error = Some(e);
            }
        }
        ctx.request_repaint();
    }

    pub(crate) fn draw_runtime(&mut self, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 250));
        let Some(st) = self.runtime.as_ref() else { return };
        let c = rect.center();
        let line = |y: f32, s: &str, f: egui::FontId, color: Color32| {
            text(p, Pos2::new(c.x, c.y + y * u), Align2::CENTER_CENTER, s, f, color);
        };
        line(-190.0, "Falta um programa da Microsoft", bold(52.0 * u), Color32::WHITE);
        line(
            -100.0,
            &format!("O {} precisa do Microsoft Visual C++ para abrir.", st.who),
            reg(30.0 * u),
            Color32::from_gray(225),
        );
        line(
            -55.0,
            "É gratuito, oficial da Microsoft, e só precisa instalar uma vez.",
            reg(26.0 * u),
            Color32::from_gray(170),
        );
        if let Some(pr) = &st.prog {
            let (done, total) = (pr.done.load(Ordering::Relaxed), pr.total.load(Ordering::Relaxed));
            let phase = pr.phase.load(Ordering::Relaxed);
            let label = match phase {
                0 => format!("Baixando… {} MB de {} MB", done >> 20, total.max(done) >> 20),
                1 => "Conferindo o arquivo…".to_string(),
                _ => "Instalando… se o Windows pedir permissão, escolha Sim.".to_string(),
            };
            line(40.0, &label, reg(28.0 * u), Color32::from_gray(220));
            let frac = if phase == 0 {
                (done as f32 / total.max(1) as f32).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let bar = Rect::from_center_size(Pos2::new(c.x, c.y + 100.0 * u), Vec2::new(720.0 * u, 18.0 * u));
            p.rect_filled(bar, cr(9.0 * u), Color32::from_white_alpha(25));
            p.rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, bar.height())),
                cr(9.0 * u),
                rgba(accent, 255),
            );
        } else {
            if let Some(e) = &st.error {
                line(20.0, e, reg(24.0 * u), Color32::from_rgb(255, 150, 90));
            }
            let b = Rect::from_center_size(Pos2::new(c.x, c.y + 100.0 * u), Vec2::new(520.0 * u, 76.0 * u));
            p.rect_filled(b, cr(18.0 * u), rgba(accent, 230));
            let label = if st.error.is_some() {
                "A  Tentar de novo"
            } else {
                "A  Baixar e instalar"
            };
            text(
                p,
                b.center(),
                Align2::CENTER_CENTER,
                label,
                bold(30.0 * u),
                Color32::WHITE,
            );
        }
    }
}
