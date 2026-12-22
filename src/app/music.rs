//! Música do jogo selecionado (PSP, PS3 e 3DS): toca depois de uma pausa na seleção e para ao trocar para um jogo sem
//! música, ao abrir o jogo ou ao desligar a opção.
use super::*;

/// Quanto tempo a seleção precisa ficar parada para a música começar (rolar a lista não toca nada).
const SETTLE: Duration = Duration::from_millis(700);
/// A abertura do Aurora toca sozinha nos primeiros segundos.
const AFTER_STARTUP: Duration = Duration::from_millis(3600);

impl App {
    pub(crate) fn tick_music(&mut self) {
        if !self.cfg.game_music {
            return;
        }
        if self.running.is_some() {
            if self.mus_playing.take().is_some() || self.mus_want.take().is_some() {
                crate::gamemusic::stop();
            }
            return;
        }
        // só a tela inicial decide; as outras telas deixam como está
        if self.screen != Screen::Home {
            return;
        }
        let want: Option<String> = self
            .selected()
            .and_then(|i| self.games.get(i))
            .filter(|g| crate::gamemusic::supported(&g.sys().id))
            .map(|g| g.id.clone());
        if want != self.mus_want {
            self.mus_want = want.clone();
            self.mus_since = Instant::now();
        }
        if self.mus_since.elapsed() < SETTLE {
            // volta a olhar quando a pausa terminar (sem gastar quadros à toa)
            self.ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        if want == self.mus_playing {
            return;
        }
        if std::env::var_os("AURORA_NOSPLASH").is_none() && self.mus_boot.elapsed() < AFTER_STARTUP {
            self.ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        match &want {
            Some(id) => {
                if let Some(g) = self.games.iter().find(|g| &g.id == id) {
                    crate::gamemusic::play_game(g.path.clone(), g.sys().id.to_string(), g.title.clone());
                }
            }
            None => crate::gamemusic::stop(),
        }
        self.mus_playing = want;
    }
}
