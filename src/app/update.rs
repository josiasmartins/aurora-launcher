//! O laço de quadros do eframe (leitura do controle, telas e desenho).
use super::*;

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _f: &mut eframe::Frame) {
        self.frame += 1;
        self.tick_music();
        if self.frame == 1 {
            if std::env::var_os("AURORA_NOSPLASH").is_none() {
                self.splash_t0 = Some(Instant::now());
            }
            crate::sound::start_startup();
            self.check_updates(ctx);
        }
        // primeira abertura: depois da animação, o Aurora pede o usuário
        if self.splash_t0.is_none()
            && self.frame > 2
            && self.running.is_none()
            && self.screen == Screen::Home
            && !self.cfg.account_asked
        {
            self.cfg.account_asked = true;
            self.cfg.save();
            if self.cfg.player(0).is_none() {
                self.onboarding = true;
                self.search.clear();
                self.osk_name = Some(0);
                self.open_osk();
            } else {
                self.setup_accounts(ctx);
            }
        }
        // depois do usuário criado (ou depois de atualizar o Aurora), mostra uma vez como usar. Nos testes com
        // roteiro só quando pedido (AURORA_TOUR), para não entrar na frente dos botões deles
        if self.splash_t0.is_none()
            && self.frame > 3
            && self.running.is_none()
            && self.screen == Screen::Home
            && self.cfg.account_asked
            && !self.cfg.full_tour_done
            && (std::env::var_os("AURORA_SCRIPT").is_none() || std::env::var_os("AURORA_TOUR").is_some())
        {
            self.open_tour();
        }
        // ao abrir, vem para a frente: sem foco o Windows não entrega o controle ao app
        if self.frame == 20 && self.running.is_none() {
            crate::winutil::bring_to_front();
        }
        // o winit refaz o estilo da janela ao trocar de modo: confere de tempos em tempos
        if self.frame % 16 == 5 && crate::winutil::keep_fullscreen_composed(self.cfg.window_fullscreen) {
            paths::dbg("fullscreen kept composed");
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        self.poll_background(ctx);
        self.poll_events(ctx);
        let mut acts = self.gather_acts(ctx);
        // um único toque nunca vale dois: ações iguais que chegam coladas (controle + tecla simulada, ou dois eventos) viram uma só
        {
            let now = Instant::now();
            let mut keep = Vec::with_capacity(acts.len());
            for a in acts.drain(..) {
                if let Some((la, lt)) = self.last_act {
                    if la == a && now.duration_since(lt) < Duration::from_millis(40) {
                        continue;
                    }
                }
                self.last_act = Some((a, now));
                keep.push(a);
            }
            acts = keep;
        }
        if self.splash_t0.is_some() {
            // qualquer botão pula a abertura; enquanto ela roda, nada é acionado por baixo
            let started = self.splash_t0.map_or(0.0, |t| t.elapsed().as_secs_f32());
            let deliberate = acts.iter().any(|a| {
                matches!(
                    a,
                    Act::Accept | Act::Back | Act::Settings | Act::Menu | Act::Fav | Act::Search
                )
            });
            if deliberate && started > 0.8 && self.splash_skip.is_none() {
                self.splash_skip = Some(Instant::now());
            }
            acts.clear();
        }
        if std::env::var_os("AURORA_SCRIPT").is_some() {
            ctx.request_repaint_after(Duration::from_millis(60)); // o roteiro anda mesmo com o jogo aberto por cima
        }
        if self.splash_t0.is_none()
            && (self.running.is_none() || self.screen == Screen::Pause || script_wants_hotkey())
            && self.frame.is_multiple_of(8)
            && (!self.games.is_empty() || std::env::var_os("AURORA_SCRIPT_NOWAIT").is_some())
        {
            let at = match self.screen {
                Screen::Settings => self.items().get(self.set_sel).map(|(_, l, _)| l.clone()),
                Screen::GameMenu if self.menu_game < self.games.len() => {
                    self.menu_items().get(self.menu_sel).map(|(_, l, _)| l.clone())
                }
                _ => None,
            };
            let a = script_next(at.as_deref(), self.running.is_some());
            if HOTKEY.swap(false, std::sync::atomic::Ordering::SeqCst) && self.running.is_some() {
                // o mesmo que SELECT+START com o jogo aberto
                crate::winutil::show_over_everything();
                self.screen = Screen::Pause;
                self.pause_sel = 0;
                self.pause_at = Instant::now();
            }
            if let Some(a) = a {
                acts.push(a);
            }
        }
        if self.screen != self.last_screen_logged {
            self.last_screen_logged = self.screen;
            paths::dbg(&format!("screen {}", screen_name(self.screen)));
        }
        for a in acts {
            if std::env::var_os("AURORA_LOG").is_some() {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(paths::data_dir().join("input.log"))
                {
                    let _ = writeln!(f, "{} {:?}", self.frame, a);
                }
            }
            if self.running.is_none() || self.screen == Screen::Pause {
                crate::sound::play(crate::sound::sfx_for(a, closes_screen(self.screen, a)));
            }
            self.apply(ctx, a);
            if std::env::var_os("AURORA_LOG").is_some() {
                let tab = self.tabs.get(self.tab).map(|t| self.tab_label(*t)).unwrap_or_default();
                let sel = self.selected().map(|i| self.games[i].title.clone()).unwrap_or_default();
                let item = if self.screen == Screen::Settings {
                    self.items()
                        .get(self.set_sel)
                        .map(|(_, l, _)| l.clone())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                paths::dbg(&format!(
                    "act {a:?} -> {} | tab={tab} | sel={sel} | n={} | item={item}",
                    screen_name(self.screen),
                    self.view.len()
                ));
            }
        }
        if self.want_quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        let k = 1.0 - (-dt * 12.0).exp();
        let target = self.sel as f32;
        let mut animating = false;
        if (target - self.scroll).abs() > 0.002 {
            self.scroll += (target - self.scroll) * k;
            animating = true;
        } else {
            self.scroll = target;
        }
        if self.bg_t < 1.0 {
            self.bg_t = (self.bg_t + dt * 3.0).min(1.0);
            animating = true;
        }
        let sel_game = self.selected();
        let sel_id = sel_game.map(|i| self.games[i].id.clone());
        if sel_id != self.bg_cur {
            self.bg_prev = self.bg_cur.take();
            self.bg_cur = sel_id;
            self.bg_t = 0.0;
        }
        if let Some(i) = sel_game {
            let c = self.games[i].sys().color;
            let t = 1.0 - (-dt * 6.0).exp();
            let a = lerp_rgb(self.accent, c, t);
            if (a[0] - self.accent[0]).abs() + (a[1] - self.accent[1]).abs() + (a[2] - self.accent[2]).abs() > 0.5 {
                animating = true;
            }
            self.accent = a;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                self.draw(ui, rect);
            });

        // Repintura sob demanda: a interface só se redesenha quando algo muda.
        // O controle e as threads de fundo acordam a interface sozinhos (request_repaint).
        let busy = animating
            || self.pad.active()
            || self.scan_rx.is_some()
            || self.detect_rx.is_some()
            || !self.queued.is_empty()
            || self.toast.is_some()
            || self.splash_t0.is_some()
            || self.store_prog.is_some()
            || self.setup_rx.is_some()
            || self.fw.is_some();
        let ms = if self.running.is_some() {
            if self.screen == Screen::Pause {
                16
            } else if ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
                33 // girando o círculo de carregamento
            } else {
                1000 // janela atrás do jogo: praticamente parada
            }
        } else if busy {
            16
        } else {
            250 // parado: só um "bater de coração" lento (relógio, segurança)
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
}
