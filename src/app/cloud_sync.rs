//! Saves na nuvem: o que enviar e baixar, por jogo e de todos.
use super::*;

impl App {
    // ---------------- nuvem ----------------
    pub(crate) fn game_ref(&self, gi: usize) -> cloud::GameRef {
        let g = &self.games[gi];
        cloud::GameRef {
            system: g.sys().name.to_string(),
            title: g.title.clone(),
            code: library::game_code(g),
            rom: Some(g.path.clone()),
        }
    }

    /// Emulador que abre o jogo (preferido pelo sistema) com o caminho do exe.
    pub(crate) fn emu_for(&self, gi: usize) -> Option<(String, PathBuf)> {
        let sys = self.games[gi].sys();
        sys.emus
            .iter()
            .find_map(|id| self.cfg.emu_path(id).map(|p| (id.to_string(), p)))
    }

    /// Jobs de todos os jogos marcados para a nuvem.
    /// Jobs de todos os jogos marcados para a nuvem.
    pub(crate) fn cloud_jobs(&self) -> Vec<(String, PathBuf, cloud::GameRef)> {
        (0..self.games.len())
            .filter(|&i| self.games[i].cloud_on())
            .filter_map(|i| self.emu_for(i).map(|(e, p)| (e, p, self.game_ref(i))))
            .collect()
    }

    /// Destino dos saves: a pasta sincronizada (OneDrive ou Dropbox).
    pub(crate) fn cloud_target(&self) -> Option<cloud::Target> {
        self.cfg.cloud_dir.clone().map(cloud::Target::Folder)
    }

    pub(crate) fn cloud_job(&mut self, restore: bool, emus: Vec<(String, PathBuf, cloud::GameRef)>, announce: bool) {
        let Some(t) = self.cloud_target() else {
            self.toast("Defina a pasta da nuvem em Configurações.");
            return;
        };
        if announce {
            self.toast(if restore {
                "Baixando saves da nuvem…"
            } else {
                "Enviando saves para a nuvem…"
            });
        }
        let tx = self.cloud_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_sync_running(dir);
            let mut n = 0;
            let mut err = None;
            for (id, exe, g) in &emus {
                match if restore {
                    cloud::restore_game(&t, id, exe, g)
                } else {
                    cloud::backup_game(&t, id, exe, g)
                } {
                    Ok(k) => n += k,
                    Err(e) => err = Some(e),
                }
            }
            let _ = tx.send(match err {
                Some(e) => format!("Nuvem: {e}"),
                None if restore => format!("Download concluído: {n} arquivo(s)"),
                None => format!("Backup na nuvem concluído: {n} arquivo(s)"),
            });
            ctx.request_repaint();
        });
    }

    /// Sincronização silenciosa: baixa o que está mais novo na nuvem e envia o que está mais novo aqui.
    pub(crate) fn cloud_sync_all(&mut self) {
        let Some(t) = self.cloud_target() else { return };
        let emus: Vec<(String, PathBuf)> = emulators::EMUS
            .iter()
            .filter_map(|e| self.cfg.emu_path(e.id).map(|p| (e.id.to_string(), p)))
            .collect();
        let jobs = self.cloud_jobs();
        let (tx, ctx) = (self.cloud_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_sync_running(dir);
            let mut down = cloud::restore_everything(&t, &emus).map(|r| r.1).unwrap_or(0);
            // jogos que já estão na biblioteca: traz o save deles também (inclui os que ficam ao lado da ROM)
            down += jobs
                .iter()
                .map(|(id, exe, g)| cloud::restore_game(&t, id, exe, g).unwrap_or(0))
                .sum::<usize>();
            let up: usize = jobs
                .iter()
                .map(|(id, exe, g)| cloud::backup_game(&t, id, exe, g).unwrap_or(0))
                .sum();
            if down + up > 0 {
                let _ = tx.send(format!("Nuvem sincronizada: {down} baixado(s), {up} enviado(s)"));
                ctx.request_repaint();
            }
        });
    }

    /// Com o jogo aberto: a cada poucos segundos copia para a pasta da nuvem o save que o emulador acabou de gravar.
    /// Assim o OneDrive/Dropbox já enxerga o arquivo na hora, sem esperar o jogo fechar.
    pub(crate) fn cloud_live_tick(&mut self) {
        let Some(r) = self.running.as_ref() else { return };
        let every = if std::env::var_os("AURORA_DATA").is_some() {
            1
        } else {
            15
        };
        if !self.cfg.cloud_auto
            || self.cloud_live_last.elapsed() < Duration::from_secs(every)
            || self.cloud_live_busy.load(Ordering::Relaxed)
            || !self.games.get(r.game).is_some_and(|g| g.cloud_on())
        {
            return;
        }
        let Some(t) = self.cloud_target() else { return };
        self.cloud_live_last = Instant::now();
        self.cloud_live_busy.store(true, Ordering::Relaxed);
        let (emu, exe, gr) = (r.emu.to_string(), r.exe.clone(), self.game_ref(r.game));
        let (tx, ctx, busy) = (self.cloud_tx.clone(), self.ctx.clone(), self.cloud_live_busy.clone());
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_sync_running(dir);
            let n = cloud::backup_game(&t, &emu, &exe, &gr).unwrap_or(0);
            if n > 0 {
                crate::paths::dbg(&format!("cloud live: {n} arquivo(s) enviados com o jogo aberto"));
                let _ = tx.send("Save enviado para a nuvem".into());
                ctx.request_repaint();
            }
            busy.store(false, Ordering::Relaxed);
        });
    }

    /// Baixa da nuvem os saves de TODOS os jogos guardados lá (serve para um PC novo).
    pub(crate) fn cloud_restore_all(&mut self) {
        let Some(t) = self.cloud_target() else {
            self.toast("Defina a pasta da nuvem em Configurações.");
            return;
        };
        self.toast("Baixando saves da nuvem…");
        let emus: Vec<(String, PathBuf)> = emulators::EMUS
            .iter()
            .filter_map(|e| self.cfg.emu_path(e.id).map(|p| (e.id.to_string(), p)))
            .collect();
        let jobs = self.cloud_jobs();
        let (tx, ctx) = (self.cloud_tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let cloud::Target::Folder(dir) = &t;
            cloud::ensure_sync_running(dir);
            // saves que ficam ao lado da ROM (GBA etc.) só se sabe onde pôr olhando o jogo da biblioteca
            let by_game: usize = jobs
                .iter()
                .map(|(id, exe, g)| cloud::restore_game(&t, id, exe, g).unwrap_or(0))
                .sum();
            let m = match cloud::restore_everything(&t, &emus) {
                Ok((games, files, none)) => {
                    let files = files + by_game;
                    let mut m = format!("Nuvem: {games} jogo(s) verificados, {files} arquivo(s) baixados");
                    if none > 0 {
                        m += &format!(" ({none} sem o emulador instalado)");
                    }
                    m
                }
                Err(e) => format!("Nuvem: {e}"),
            };
            let _ = tx.send(m);
            ctx.request_repaint();
        });
    }
}
