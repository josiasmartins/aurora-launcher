//! Contas dos emuladores, firmware e avisos de atualização.
use super::*;

impl App {
    // ---------------- contas nos emuladores, em segundo plano ----------------
    pub(crate) fn setup_accounts(&mut self, ctx: &Context) {
        if self.setup_rx.is_some() {
            return;
        }
        for id in ["rpcs3", "ppsspp"] {
            if let (Some(exe), Some(name)) = (self.cfg.emu_path(id), self.cfg.player(0)) {
                crate::xenia::apply_name(id, &exe, name);
            }
        }
        let Some(exe) = self.cfg.emu_path("xenia") else { return };
        if crate::vcredist::missing(exe.parent()) {
            return; // o Xenia nem abriria; a tela de instalação aparece quando o usuário for jogar
        }
        let Some(content) = crate::xenia::content_root(&exe) else {
            return;
        };
        let missing: Vec<String> = (0..4)
            .filter_map(|i| self.cfg.player(i))
            .filter(|n| {
                !self
                    .cfg
                    .xenia_profiles
                    .get(*n)
                    .is_some_and(|x| content.join(x).is_dir())
            })
            .map(str::to_string)
            .collect();
        if missing.is_empty() {
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        self.setup_rx = Some(rx);
        let (ptx, c2) = (self.profile_tx.clone(), ctx.clone());
        if crate::xenia::prepare(&exe) {
            self.toast("Xenia pronto. Use apenas jogos que você possui.");
        }
        std::thread::spawn(move || {
            for name in missing {
                if let Some(x) = crate::xenia::create_profile(&exe, &name, &content) {
                    let _ = ptx.send((name, x));
                }
            }
            let _ = tx.send(());
            c2.request_repaint();
        });
    }

    pub(crate) fn fetch_firmware(
        &mut self,
        ctx: &Context,
        game: usize,
        msg: &str,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.fw = Some((rx, game));
        self.toast(msg.to_string());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    // ---------------- avisos de versão nova ----------------
    pub(crate) fn check_updates(&mut self, ctx: &Context) {
        let installed: Vec<(String, bool)> = crate::store::PKGS
            .iter()
            .filter_map(|p| {
                self.cfg
                    .emu_path(p.id)
                    .map(|e| (p.id.to_string(), crate::store::is_managed(&e)))
            })
            .collect();
        let known = self.cfg.known_versions.clone();
        let (tx, rx) = crossbeam_channel::unbounded();
        self.updates_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::updates::check(&installed, &known));
            ctx.request_repaint();
        });
    }

    /// O botão de atualização da tela inicial: abre a do Aurora, ou a primeira da lista.
    pub(crate) fn open_pill_update(&mut self, ctx: &Context) {
        let i = self
            .updates
            .iter()
            .position(|u| u.id == crate::updates::APP_ID)
            .unwrap_or(0);
        self.focus_upd = false;
        if i < self.updates.len() {
            self.open_update(ctx, i);
        }
    }

    pub(crate) fn open_update(&mut self, ctx: &Context, i: usize) {
        let Some(up) = self.updates.get(i).cloned() else { return };
        if up.id == crate::updates::APP_ID {
            self.open_app_update(ctx); // novidades e atualização dentro do próprio Aurora
            return;
        } else if up.managed {
            self.open_store(ctx);
            if let Some(n) = crate::store::PKGS.iter().position(|p| p.id == up.id) {
                self.store_sel = n;
            }
            return; // o aviso sai quando a instalação terminar
        }
        // dispensado: só avisa de novo quando sair outra versão
        self.cfg.known_versions.insert(up.id.clone(), up.tag.clone());
        self.cfg.save();
        self.updates.remove(i);
    }
}
