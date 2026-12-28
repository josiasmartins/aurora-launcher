//! Abrir um jogo: prepara o emulador, os saves e acompanha a execução.
use super::*;

impl App {
    // ---------- lançamento ----------
    pub(crate) fn launch(&mut self, ctx: &Context, idx: usize) {
        crate::gamemusic::stop();
        self.mus_playing = None;
        self.mus_want = None;
        let g = self.games[idx].clone();
        let sys = g.sys();
        paths::dbg(&format!("launch {} ({})", g.title, sys.id));
        let mut chosen = None;
        for id in sys.emus {
            if let (Some(path), Some(emu)) = (self.cfg.emu_path(id), emulators::by_id(id)) {
                chosen = Some((path, emu));
                break;
            }
        }
        let Some((exe, emu)) = chosen else {
            paths::dbg("no emulator");
            // há na loja? abre direto nela, com o emulador certo selecionado
            if let Some(i) = crate::store::PKGS.iter().position(|p| sys.emus.contains(&p.id)) {
                let name = crate::store::PKGS[i].name;
                self.open_store(ctx);
                self.store_sel = i;
                self.toast(format!("{name} não está instalado — aperte A para baixar e instalar"));
            } else {
                let names: Vec<&str> = sys
                    .emus
                    .iter()
                    .filter_map(|id| emulators::by_id(id))
                    .map(|e| e.name)
                    .take(3)
                    .collect();
                self.toast(format!(
                    "Emulador não encontrado para {} ({}). Abra Configurações (Start).",
                    sys.name,
                    names.join(" / ")
                ));
            }
            return;
        };
        // sem o Visual C++ o Windows mostraria uma caixa de erro: o Aurora oferece instalar antes de abrir
        // (o Project64 já traz tudo dentro dele)
        if emu.id != "project64" && crate::vcredist::missing(exe.parent()) {
            self.ask_runtime(emu.name, runtime::Then::Launch(idx));
            return;
        }
        // emuladores de instância única (RPCS3 etc.): se já houver um aberto (ou travado), o Aurora o fecha
        if let Some(name) = exe.file_name().map(|n| n.to_string_lossy().to_string()) {
            if crate::winutil::process_running(&name) {
                if self.skip_kill {
                    self.skip_kill = false;
                    self.toast(format!(
                        "Não consegui fechar o {} anterior. Feche-o pelo Gerenciador de Tarefas.",
                        emu.name
                    ));
                    return;
                }
                if self.closing {
                    return;
                }
                self.closing = true;
                self.toast("Trocando de jogo…".to_string());
                let (tx, c2) = (self.relaunch_tx.clone(), ctx.clone());
                let lock = exe.parent().map(|d| d.join("RPCS3.buf"));
                std::thread::spawn(move || {
                    crate::winutil::close_by_name(&name);
                    if let Some(l) = lock {
                        let _ = std::fs::remove_file(l); // trava deixada por fechamento forçado
                    }
                    let _ = tx.send(idx);
                    c2.request_repaint();
                });
                return;
            }
            self.skip_kill = false;
        }
        // trava deixada pelo RPCS3 após fechamento forçado
        if emu.id == "rpcs3" {
            if let Some(d) = exe.parent() {
                let _ = std::fs::remove_file(d.join("RPCS3.buf"));
            }
        }
        if emu.id == "rpcs3" && crate::gfx::fix_rpcs3_pad(&exe) {
            self.toast("Controle Xbox configurado no RPCS3".to_string());
        }
        if ["duckstation", "rpcs3", "vita3k"].contains(&emu.id) && self.fw.is_some() {
            self.toast("Ainda preparando o console… o jogo abre em seguida".to_string());
            return;
        }
        // sem BIOS o PCSX2 abriria o assistente dele: quem pede o arquivo é a Aurora
        if emu.id == "pcsx2" && !crate::pcsx2::prepare(&exe, &self.cfg.rom_dirs) {
            self.ask_bios(idx, exe);
            return;
        }
        // o que falta além do jogo é baixado sozinho; o jogo abre quando terminar
        if emu.id == "duckstation" {
            if let Err(bios) = crate::duck::prepare(&exe, &self.cfg.rom_dirs) {
                self.fetch_firmware(ctx, idx, "Preparando o PS1…", move || {
                    crate::firmware::openbios(&bios)
                });
                return;
            }
        }
        if emu.id == "rpcs3" && crate::firmware::ps3_missing(&exe) {
            let (exe, work) = (exe.clone(), crate::paths::data_dir());
            self.fetch_firmware(ctx, idx, "Baixando o firmware oficial do PS3 (200 MB)…", move || {
                crate::firmware::progress_begin(1);
                crate::firmware::ps3_install(&exe, &work)
            });
            return;
        }
        if emu.id == "dolphin" {
            crate::dolphin::prepare(&exe, !self.pad.pads.is_empty());
        }
        if emu.id == "vita3k" {
            crate::vita::prepare(&exe);
            if crate::vita::firmware_missing(&exe) {
                let (exe, work) = (exe.clone(), crate::paths::data_dir());
                self.fetch_firmware(
                    ctx,
                    idx,
                    "Baixando o firmware oficial do PS Vita (190 MB)…",
                    move || crate::vita::install_firmware(&exe, &work),
                );
                return;
            }
        }
        if let Some(name) = self.cfg.player(0) {
            crate::xenia::apply_name(emu.id, &exe, name);
        }
        let mut logged: [Option<String>; 4] = Default::default();
        if emu.id == "xenia" {
            if self.setup_rx.is_some() {
                self.pending_launch = Some(idx);
                self.toast("Preparando seu usuário… o jogo abre em seguida".to_string());
                return;
            }
            if crate::xenia::prepare(&exe) {
                self.toast("Xenia pronto. Use apenas jogos que você possui.");
            }
            // cada controle ligado entra com o perfil escolhido; o que ainda não existe é criado agora, uma vez
            let mut pads = [true; 4];
            crate::winutil::xinput_poll(&mut pads, true);
            let existing = crate::xenia::first_profile(&exe);
            let content = crate::xenia::content_root(&exe);
            let mut missing = vec![];
            for i in 0..4 {
                if i > 0 && !pads[i] {
                    continue;
                }
                let name = match self.cfg.player(i) {
                    Some(n) => n.to_string(),
                    None if i == 0 => {
                        if let Some(x) = &existing {
                            if !self.cfg.xenia_profiles.values().any(|v| v == x) {
                                logged[0] = Some(x.clone()); // perfil que você já tinha no Xenia
                                continue;
                            }
                        }
                        crate::xenia::DEFAULT_NAME.to_string()
                    }
                    None => continue,
                };
                let known = self
                    .cfg
                    .xenia_profiles
                    .get(&name)
                    .filter(|x| content.as_ref().is_some_and(|c| crate::xenia::adopt(&exe, c, x)));
                match known {
                    Some(x) => logged[i] = Some(x.clone()),
                    None => missing.push(name),
                }
            }
            if !missing.is_empty() && !self.profile_tried {
                if let Some(target) = content.clone() {
                    self.profile_tried = true;
                    self.closing = true;
                    self.toast("Preparando seu usuário…".to_string());
                    let (tx, ptx, c2, exe2) = (
                        self.relaunch_tx.clone(),
                        self.profile_tx.clone(),
                        ctx.clone(),
                        exe.clone(),
                    );
                    std::thread::spawn(move || {
                        for name in missing {
                            if let Some(x) = crate::xenia::create_profile(&exe2, &name, &target) {
                                let _ = ptx.send((name, x));
                            }
                        }
                        let _ = tx.send(idx);
                        c2.request_repaint();
                    });
                    return;
                }
            }
            // nunca abrir o jogo na tela "You are not signed in": sem perfil do jogador, entra com o que existir
            if logged[0].is_none() {
                logged[0] = content.as_ref().and_then(|c| crate::xenia::profile_in(c));
            }
            crate::xenia::set_logged(&exe, &logged);
            crate::xenia::keyboard(&exe, !self.pad.pads.is_empty());
        }
        if emu.id == "rpcs3" {
            crate::gfx::rpcs3_keyboard(&exe, !self.pad.pads.is_empty());
        }
        if emu.id == "mesen" {
            crate::mesen::prepare(&exe);
        }
        if emu.id == "bsnes" {
            crate::bsnes::prepare(&exe);
        }
        if emu.id == "project64" {
            let xbox = self
                .pad
                .pads
                .iter()
                .filter(|c| c.kind == crate::controllers::Kind::Xbox)
                .count();
            crate::project64::prepare(&exe, self.cfg.fullscreen_games, xbox);
        }
        if emu.id == "blastem" {
            crate::blastem::prepare(&exe);
        }
        if emu.id == "mgba" {
            crate::mgba::prepare(&exe);
        }
        if emu.id == "azahar" {
            crate::azahar::prepare(&exe, !self.pad.pads.is_empty());
        }
        if emu.id == "rpcs3" {
            crate::firmware::quiet_gui(&exe);
        }
        if self.cfg.show_stats {
            crate::gfx::overlay_friendly(emu.id, &exe);
        }
        if emu.id == "ppsspp" {
            crate::gfx::ppsspp_quiet(&exe);
        }
        crate::keys2d::prepare(emu.id, &exe);
        // gráficos: perfil do jogo ou global
        let eff = g.gfx.unwrap_or(self.cfg.gfx_global);
        match crate::gfx::apply(emu.id, &exe, &eff, &mut self.cfg.gfx_saved) {
            Ok(n) => {
                if n > 0 {
                    self.cfg.save();
                }
            }
            Err(e) => {
                // só reclama de uma escolha do usuário; os emuladores leves não têm o que ajustar no modo ultra
                if !(crate::gfx::Gfx { ultra: false, ..eff }).is_default() {
                    self.toast(format!("Gráficos não aplicados: {e}"));
                }
            }
        }
        // saves: traz da nuvem o que estiver mais novo
        if self.cfg.cloud_auto && g.cloud_on() {
            if let Some(t) = self.cloud_target() {
                let gr = self.game_ref(idx);
                if let Err(e) = crate::cloud::restore_game(&t, emu.id, &exe, &gr) {
                    self.toast(format!("Nuvem: {e}"));
                }
            }
        }
        match emulators::build_command(&exe, emu, sys, &g.launch_path(), self.cfg.fullscreen_games) {
            Err(e) => self.toast(e),
            Ok(mut cmd) => match {
                cmd.args(crate::gfx::args(emu.id, &eff));
                for (i, x) in logged.iter().enumerate() {
                    if let Some(x) = x {
                        cmd.arg(format!("--logged_profile_slot_{i}_xuid={x}"));
                    }
                }
                cmd.spawn()
            } {
                Err(e) => self.toast(format!("Falha ao abrir {}: {e}", emu.name)),
                Ok(mut child) => {
                    if eff.ultra {
                        crate::winutil::raise_priority(&child);
                        paths::dbg("ultra: prioridade do emulador elevada");
                    }
                    if self.cfg.show_stats {
                        crate::stats::start(child.id());
                    }
                    let pid = child.id();
                    self.profile_tried = false;
                    if emu.id == "xenia" && self.cfg.fullscreen_games {
                        crate::winutil::ensure_fullscreen(pid);
                    }
                    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
                    crate::winutil::watch_game_windows(pid, alive.clone());
                    self.running = Some(Running {
                        pid,
                        game: idx,
                        since: Instant::now(),
                        emu: emu.id,
                        exe: exe.clone(),
                    });
                    self.running_flag.store(true, Ordering::Relaxed);
                    if emu.id == "mesen" {
                        self.bridge_pid.store(pid, Ordering::Relaxed);
                        paths::dbg(&format!("ponte controle->teclado ligada para o Mesen (pid {pid})"));
                    }
                    self.pad.drain();
                    let (tx, c2) = (self.exit_tx.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let _ = child.wait();
                        alive.store(false, Ordering::SeqCst);
                        crate::winutil::bring_to_front();
                        let _ = tx.send(());
                        c2.request_repaint();
                    });
                }
            },
        }
    }
}
