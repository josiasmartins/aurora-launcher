//! Tela "falta a BIOS do PS2". Sem ela o PCSX2 abriria o próprio assistente: quem pede é a Aurora, pelo controle,
//! e o emulador só abre depois que houver BIOS. A Aurora não baixa BIOS; o arquivo é o do console do usuário.
use super::*;

pub(crate) struct Bios {
    /// Jogo que abre assim que a BIOS aparecer.
    pub game: usize,
    pub exe: PathBuf,
    pub sel: usize,
    pub error: Option<String>,
}

const CHOICES: [&str; 3] = ["Procurar o arquivo da BIOS", "Já coloquei, verificar de novo", "Voltar"];

impl App {
    pub(crate) fn ask_bios(&mut self, game: usize, exe: PathBuf) {
        crate::paths::dbg("bios missing");
        // ao verificar de novo a mesma tela continua, com o aviso
        let again = self.bios.as_ref().is_some_and(|b| b.game == game);
        self.bios = Some(Bios {
            game,
            exe,
            sel: 0,
            error: again.then(|| "Ainda não encontrei a BIOS.".to_string()),
        });
        self.screen = Screen::Bios;
    }

    fn retry_bios(&mut self, ctx: &Context) {
        let Some(game) = self.bios.as_ref().map(|b| b.game) else {
            return;
        };
        self.screen = Screen::Home;
        self.launch(ctx, game);
        if self.screen != Screen::Bios {
            self.bios = None;
        }
    }

    pub(crate) fn apply_bios(&mut self, ctx: &Context, a: Act) {
        let Some(st) = self.bios.as_mut() else {
            self.screen = Screen::Home;
            return;
        };
        match a {
            Act::Up => st.sel = (st.sel + CHOICES.len() - 1) % CHOICES.len(),
            Act::Down => st.sel = (st.sel + 1) % CHOICES.len(),
            Act::Accept => match st.sel {
                0 => self.open_browser(BrowseMode::Bios),
                1 => self.retry_bios(ctx),
                _ => {
                    self.bios = None;
                    self.screen = Screen::Home;
                }
            },
            Act::Back | Act::Settings => {
                self.bios = None;
                self.screen = Screen::Home;
            }
            _ => {}
        }
    }

    /// Arquivo escolhido no navegador.
    pub(crate) fn choose_bios(&mut self, ctx: &Context, file: PathBuf) {
        let Some(st) = self.bios.as_mut() else {
            self.screen = Screen::Home;
            return;
        };
        match crate::pcsx2::import_bios(&st.exe, &file) {
            Ok(()) => {
                crate::paths::dbg("bios imported");
                self.toast("BIOS pronta!");
                self.retry_bios(ctx);
            }
            Err(e) => {
                st.error = Some(format!("Não consegui copiar a BIOS: {e}"));
                self.screen = Screen::Bios;
            }
        }
    }

    pub(crate) fn draw_bios(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        let Some(st) = self.bios.as_ref() else { return };
        let note = st
            .error
            .clone()
            .unwrap_or_else(|| "Aceita arquivos .bin de 4 MB. A Aurora não baixa BIOS.".to_string());
        // duas linhas: uma terceira encostaria no primeiro botão
        let heading =
            format!("O PS2 só funciona com a BIOS do seu próprio console. Escolha o arquivo uma única vez.\n{note}");
        let rows: Vec<(String, String, bool)> = CHOICES.iter().map(|c| (c.to_string(), String::new(), false)).collect();
        if let Some(i) = self.draw_list(ui, p, rect, u, accent, "Falta a BIOS do PS2", &heading, &rows, st.sel) {
            if let Some(b) = self.bios.as_mut() {
                b.sel = i;
            }
            self.apply_bios(ui.ctx(), Act::Accept);
        }
    }
}
