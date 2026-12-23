//! Eventos de fundo: vigia do jogo aberto e o que fazer quando ele fecha.
use super::*;

/// Observa o controle (Select+Start / Guide) e o teclado (Ctrl+Alt+Q) enquanto um jogo roda.
/// Usa XInput direto: a leitura do gilrs só funciona com o Aurora em primeiro plano.
pub fn spawn_watcher(
    ctx: Context,
    tx: Sender<()>,
    running: Arc<AtomicBool>,
    bridge_pid: Arc<std::sync::atomic::AtomicU32>,
) {
    std::thread::spawn(move || {
        let mut latched = false;
        let mut conn = [true; 4];
        let mut next_scan = Instant::now();
        let mut last = 0u32;
        let mut pad_at: Option<Instant> = None;
        let mut held: std::collections::BTreeSet<u16> = Default::default();
        loop {
            // controle em uso: o ponteiro some (alguns programas movem o mouse junto com o analógico)
            if winutil::xinput_active(&conn) {
                pad_at = Some(Instant::now());
            }
            if pad_at.is_some_and(|t| t.elapsed() < Duration::from_millis(600)) {
                winutil::park_pointer();
            }
            if running.load(Ordering::Relaxed) {
                // jogo aberto: procura o atalho do menu (Select+Start / Guide / Ctrl+Alt+Q)
                std::thread::sleep(Duration::from_millis(30));
                let b = winutil::xinput_buttons();
                // Mesen: o controle vira teclado enquanto o jogo está na frente (o Mesen aceita o teclado, mas ignorava o controle)
                let pid = bridge_pid.load(Ordering::Relaxed);
                let want = if pid != 0 && winutil::foreground_pid() == pid {
                    let (_, lx, ly) = winutil::xinput_state();
                    crate::padkeys::desired_keys(b, lx, ly)
                } else {
                    Default::default()
                };
                let (press, release) = crate::padkeys::diff(&held, &want);
                for vk in release {
                    winutil::send_key(vk, false);
                    held.remove(&vk);
                }
                for vk in press {
                    winutil::send_key(vk, true);
                    held.insert(vk);
                }
                let combo = (b & 0x0030) == 0x0030 || (b & 0x0400) != 0 || winutil::menu_hotkey_down();
                if combo && !latched {
                    latched = true;
                    winutil::bring_to_front();
                    crate::paths::dbg(&format!(
                        "menu atalho: janela por cima de tudo = {}",
                        winutil::is_topmost()
                    ));
                    let _ = tx.send(());
                    ctx.request_repaint();
                }
                if !combo {
                    latched = false;
                }
                continue;
            }
            latched = false;
            for vk in std::mem::take(&mut held) {
                winutil::send_key(vk, false); // jogo fechou com tecla apertada: solta
            }
            // Aurora aberto: acorda a interface só quando o controle muda (assim ela pode ficar parada sem gastar CPU/GPU)
            let any = conn.iter().any(|c| *c);
            std::thread::sleep(Duration::from_millis(if any { 12 } else { 700 }));
            let rescan = Instant::now() >= next_scan;
            if rescan {
                next_scan = Instant::now() + Duration::from_secs(2);
            }
            let m = winutil::xinput_poll(&mut conn, rescan);
            if m != last {
                last = m;
                ctx.request_repaint();
            }
        }
    });
}

impl App {
    // ---------------- eventos em segundo plano ----------------
    pub(crate) fn poll_events(&mut self, ctx: &Context) {
        self.poll_store();
        self.poll_selfupdate(ctx);
        self.poll_runtime(ctx);
        if self.screen == Screen::Pause && self.running.is_some() {
            // o bsnes volta ao topo sozinho a cada poucos segundos: o menu se reafirma sem roubar o foco
            ctx.request_repaint_after(Duration::from_millis(100));
            if self.top_at.elapsed() >= Duration::from_millis(100) {
                self.top_at = Instant::now();
                winutil::keep_on_top();
                self.menu_checks += 1;
                if self.menu_checks % 3 == 0 {
                    paths::dbg(&format!("menu visivel = {}", winutil::menu_visible()));
                }
            }
        }
        while self.sig_rx.try_recv().is_ok() {
            if self.running.is_some() {
                self.screen = Screen::Pause;
                self.pause_sel = 0;
                self.pause_at = Instant::now();
            }
        }
        if self.exit_rx.try_recv().is_ok() {
            self.handle_exit(ctx);
        }
        while let Ok((name, xuid)) = self.profile_rx.try_recv() {
            self.cfg.xenia_profiles.insert(name, xuid);
            self.cfg.save();
        }
        if let Some((result, game)) = self.fw.as_ref().and_then(|(r, g)| r.try_recv().ok().map(|x| (x, *g))) {
            self.fw = None;
            match result {
                Ok(()) => {
                    let _ = self.relaunch_tx.send(game);
                }
                Err(e) => self.toast(e),
            }
        }
        if self.setup_rx.as_ref().is_some_and(|r| r.try_recv().is_ok()) {
            self.setup_rx = None;
            while let Ok((name, xuid)) = self.profile_rx.try_recv() {
                self.cfg.xenia_profiles.insert(name, xuid);
                self.cfg.save();
            }
            if let Some(i) = self.pending_launch.take() {
                // o perfil chega antes (mesma ordem de envio)
                let _ = self.relaunch_tx.send(i);
            }
        }
        if let Some((ups, base)) = self.updates_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.updates_rx = None;
            if !base.is_empty() {
                self.cfg.known_versions.extend(base);
                self.cfg.save();
            }
            if let Some(u) = ups.first() {
                self.toast(if ups.len() == 1 {
                    format!(
                        "Nova versão: {} {} — use ▲ ▲ no início ou veja em Configurações",
                        u.name, u.tag
                    )
                } else {
                    format!("{} atualizações disponíveis — veja em Configurações", ups.len())
                });
            }
            self.updates = ups;
        }
        while let Ok(i) = self.relaunch_rx.try_recv() {
            self.closing = false;
            self.skip_kill = true;
            self.launch(ctx, i);
        }
        while let Ok(m) = self.cloud_rx.try_recv() {
            self.toast(m);
        }
        self.cloud_live_tick();
        // ao abrir: puxa da nuvem o que for mais novo e envia o que só existe aqui (tudo automático)
        if !self.cloud_boot && self.cfg.cloud_auto && self.cloud_target().is_some() && self.running.is_none() {
            self.cloud_boot = true;
            self.cloud_sync_all();
        }
        // serviço instalado mas sem conta: avisa uma vez, para o jogador saber o que falta
        if !self.cloud_login_told && self.cloud_check.elapsed() > Duration::from_secs(2) && self.cfg.cloud_dir.is_none()
        {
            self.cloud_login_told = true;
            let login = cloud::login_needed();
            if let Some(n) = login.first() {
                crate::paths::dbg(&format!("cloud login needed: {}", login.join(", ")));
                self.toast(format!(
                    "Abra o {n} e entre na sua conta para guardar os saves na nuvem"
                ));
            }
        }
        // conecta sozinho assim que o OneDrive ou o Dropbox aparecer
        if self.cfg.cloud_dir.as_ref().is_none_or(|p| !p.is_dir())
            && self.cloud_check.elapsed() > Duration::from_secs(5)
        {
            self.cloud_check = Instant::now();
            if let Some(d) = cloud::detect_drive() {
                let nome = cloud::provider_name(&d);
                self.cfg.cloud_dir = Some(d);
                self.cfg.save();
                self.toast(format!("{nome} conectado"));
            }
        }
    }

    pub(crate) fn handle_exit(&mut self, ctx: &Context) {
        let Some(r) = self.running.take() else { return };
        self.running_flag.store(false, Ordering::Relaxed);
        self.bridge_pid.store(0, Ordering::Relaxed);
        self.quiet_until = Some(std::time::Instant::now() + Duration::from_millis(1500));
        let secs = r.since.elapsed().as_secs();
        paths::dbg(&format!("exited after {secs}s"));
        if let Some(g) = self.games.get_mut(r.game) {
            g.last_played = crate::app::now_secs();
            if secs > 10 {
                g.play_secs += secs;
            }
        }
        library::save(&self.games);
        let keep = self.selected_id();
        self.rebuild_view(keep);
        if self.screen == Screen::Pause {
            self.screen = Screen::Home;
        }
        winutil::release_topmost();
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // instância isolada (testes): o "emulador" de mentira roda ~2 s
        let min_run = if std::env::var_os("AURORA_DATA").is_some() {
            1
        } else {
            4
        };
        if secs < min_run {
            let why = if r.emu == "vita3k" {
                crate::vita::failure_reason(&r.exe)
            } else {
                None
            };
            self.toast(why.unwrap_or_else(|| {
                "O emulador fechou logo ao abrir. Verifique o caminho em Configurações.".to_string()
            }));
        } else if self.cfg.cloud_auto
            && self.cloud_target().is_some()
            && self.games.get(r.game).is_some_and(|g| g.cloud_on())
        {
            let gr = self.game_ref(r.game);
            self.cloud_job(false, vec![(r.emu.to_string(), r.exe.clone(), gr)], false);
        }
    }
}
