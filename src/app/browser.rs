//! Navegador de pastas e arquivos (adicionar pasta de jogos, escolher emulador).
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum FolderFor {
    Roms,
    Cloud,
}

#[derive(Clone, Copy, PartialEq)]
pub enum BrowseMode {
    Folder(FolderFor),
    Exe(&'static str),
    /// Arquivo de BIOS do PS2.
    Bios,
}

pub struct Browser {
    pub mode: BrowseMode,
    pub cwd: Option<PathBuf>,
    /// (rótulo, caminho, é pasta). O primeiro item (com cwd definido) é "Subir".
    pub entries: Vec<(String, Option<PathBuf>, bool)>,
    pub sel: usize,
}

impl Browser {
    pub(crate) fn new() -> Browser {
        Browser {
            mode: BrowseMode::Folder(FolderFor::Roms),
            cwd: None,
            entries: vec![],
            sel: 0,
        }
    }
}

impl App {
    // ---------------- navegador de pastas ----------------
    pub(crate) fn open_browser(&mut self, mode: BrowseMode) {
        self.browser = Browser {
            mode,
            cwd: None,
            entries: vec![],
            sel: 0,
        };
        if let BrowseMode::Exe(id) = mode {
            // começa perto do emulador já conhecido
            if let Some(p) = self.cfg.emu_path(id).and_then(|p| p.parent().map(|x| x.to_path_buf())) {
                self.browser.cwd = Some(p);
            }
        }
        if mode == BrowseMode::Bios {
            // começa onde estão os jogos: é o lugar mais provável
            self.browser.cwd = self.cfg.rom_dirs.first().filter(|d| d.is_dir()).cloned();
        }
        self.refresh_browser();
        self.screen = Screen::Browser;
        let (_, sub, hints) = browser_texts(mode);
        let labels: Vec<&str> = hints.iter().map(|h| h.1).collect();
        paths::dbg(&format!("browser hints: {} | {sub}", labels.join(", ")));
    }

    pub(crate) fn refresh_browser(&mut self) {
        let mut e: Vec<(String, Option<PathBuf>, bool)> = vec![];
        match self.browser.cwd.clone() {
            None => {
                for l in b'A'..=b'Z' {
                    let r = PathBuf::from(format!("{}:\\", l as char));
                    if r.exists() {
                        e.push((format!("Disco {}:", l as char), Some(r), true));
                    }
                }
            }
            Some(dir) => {
                e.push(("⬑  Subir um nível".into(), None, true));
                let exe_mode = matches!(self.browser.mode, BrowseMode::Exe(_));
                let mut dirs = vec![];
                let mut files = vec![];
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for it in rd.flatten().take(5000) {
                        let name = it.file_name().to_string_lossy().to_string();
                        if name.starts_with('$') || name.starts_with('.') {
                            continue;
                        }
                        let p = it.path();
                        if p.is_dir() {
                            dirs.push((name, p));
                        } else if (exe_mode && name.to_lowercase().ends_with(".exe"))
                            || (self.browser.mode == BrowseMode::Bios && crate::pcsx2::looks_like_bios(&p))
                        {
                            files.push((name, p));
                        }
                    }
                }
                dirs.sort_by_key(|(n, _)| n.to_lowercase());
                files.sort_by_key(|(n, _)| n.to_lowercase());
                e.extend(dirs.into_iter().map(|(n, p)| (format!("▸  {n}"), Some(p), true)));
                e.extend(files.into_iter().map(|(n, p)| (format!("●  {n}"), Some(p), false)));
            }
        }
        self.browser.entries = e;
        self.browser.sel = if self.browser.cwd.is_some() && self.browser.entries.len() > 1 {
            1
        } else {
            0
        };
    }

    pub(crate) fn browser_up(&mut self) {
        match self.browser.cwd.clone() {
            None => self.screen = self.browser_home(),
            Some(d) => {
                self.browser.cwd = d.parent().map(|p| p.to_path_buf());
                self.refresh_browser();
            }
        }
    }

    /// Para onde o navegador volta quando é fechado.
    fn browser_home(&self) -> Screen {
        match self.browser.mode {
            BrowseMode::Bios => Screen::Bios,
            _ => Screen::Settings,
        }
    }

    pub(crate) fn choose_folder(&mut self, ctx: &Context, p: PathBuf, f: FolderFor) {
        match f {
            FolderFor::Roms => {
                if !self.cfg.rom_dirs.contains(&p) {
                    self.cfg.rom_dirs.push(p);
                    self.cfg.save();
                }
                self.start_scan(ctx);
                self.toast("Pasta adicionada. Procurando jogos…");
            }
            FolderFor::Cloud => {
                self.cfg.cloud_dir = Some(p);
                self.cfg.save();
                self.toast("Pasta de backup definida");
            }
        }
        self.screen = Screen::Settings;
    }

    pub(crate) fn apply_browser(&mut self, ctx: &Context, a: Act) {
        let n = self.browser.entries.len().max(1);
        match a {
            Act::Up => self.browser.sel = (self.browser.sel + n - 1) % n,
            Act::Down => self.browser.sel = (self.browser.sel + 1) % n,
            Act::PageUp => self.browser.sel = self.browser.sel.saturating_sub(8),
            Act::PageDown => self.browser.sel = (self.browser.sel + 8).min(n - 1),
            Act::Back | Act::Left => self.browser_up(),
            Act::Settings => self.screen = self.browser_home(),
            Act::Fav => {
                if let (BrowseMode::Folder(f), Some(d)) = (self.browser.mode, self.browser.cwd.clone()) {
                    self.choose_folder(ctx, d, f);
                }
            }
            Act::Menu => {
                if let (BrowseMode::Folder(f), Some((_, Some(p), true))) =
                    (self.browser.mode, self.browser.entries.get(self.browser.sel).cloned())
                {
                    self.choose_folder(ctx, p, f);
                }
            }
            Act::Accept | Act::Right => {
                let Some((_, path, is_dir)) = self.browser.entries.get(self.browser.sel).cloned() else {
                    return;
                };
                if is_dir {
                    match path {
                        None => self.browser_up(),
                        Some(p) => {
                            self.browser.cwd = Some(p);
                            self.refresh_browser();
                        }
                    }
                } else if let (Some(p), BrowseMode::Exe(id)) = (path.clone(), self.browser.mode) {
                    self.cfg
                        .emu_manual
                        .insert(id.to_string(), p.to_string_lossy().to_string());
                    self.cfg.save();
                    self.toast("Emulador definido");
                    self.screen = Screen::Settings;
                } else if let (Some(p), BrowseMode::Bios) = (path, self.browser.mode) {
                    self.choose_bios(ctx, p);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn draw_browser(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, u: f32, accent: [u8; 3]) {
        let (title, sub, _) = browser_texts(self.browser.mode);
        let path = self
            .browser
            .cwd
            .as_ref()
            .map(|c| c.display().to_string())
            .unwrap_or_else(|| "Este computador".into());
        let rows: Vec<(String, String, bool)> = self
            .browser
            .entries
            .iter()
            .map(|(l, _, _)| (l.clone(), String::new(), false))
            .collect();
        let heading = format!("{sub}\n{path}");
        if let Some(i) = self.draw_list(ui, p, rect, u, accent, title, &heading, &rows, self.browser.sel) {
            self.browser.sel = i;
            self.apply_browser(ui.ctx(), Act::Accept);
        }
    }

    // ---------------- lista genérica ----------------
    pub(crate) fn draw_list(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
        u: f32,
        accent: [u8; 3],
        title: &str,
        heading: &str,
        rows: &[(String, String, bool)],
        sel: usize,
    ) -> Option<usize> {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 6, 12, 242));
        let panel = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y + 20.0 * u),
            Vec2::new(1280.0 * u, 760.0 * u),
        );
        text(
            p,
            Pos2::new(panel.left(), panel.top() - 70.0 * u),
            Align2::LEFT_BOTTOM,
            title,
            bold(46.0 * u),
            Color32::WHITE,
        );
        for (i, l) in heading.lines().enumerate() {
            let f = reg(20.0 * u);
            let t = ellipsize(p, l, &f, panel.width());
            text(
                p,
                Pos2::new(panel.left(), panel.top() - 56.0 * u + i as f32 * 26.0 * u),
                Align2::LEFT_TOP,
                &t,
                f,
                Color32::from_gray(170),
            );
        }
        let row_h = 70.0 * u;
        let vis = ((panel.height() / row_h) as usize).max(3);
        let first = sel.saturating_sub(vis / 2).min(rows.len().saturating_sub(vis));
        let clip = p.with_clip_rect(panel.expand(30.0 * u));
        let mut clicked = None;
        for (n, (label, val, warn)) in rows.iter().enumerate().skip(first).take(vis) {
            let r = Rect::from_min_size(
                Pos2::new(panel.left(), panel.top() + 20.0 * u + (n - first) as f32 * row_h),
                Vec2::new(panel.width(), row_h - 8.0 * u),
            );
            let s = n == sel;
            clip.rect_filled(
                r,
                cr(16.0 * u),
                if s {
                    rgba(accent, 70)
                } else {
                    Color32::from_white_alpha(12)
                },
            );
            if s {
                clip.rect_stroke(
                    r,
                    cr(16.0 * u),
                    Stroke::new(2.5_f32, rgba(accent, 255)),
                    StrokeKind::Inside,
                );
            }
            let lf = bold(25.0 * u);
            let lab = ellipsize(p, label, &lf, panel.width() * if val.is_empty() { 0.92 } else { 0.5 });
            text(
                &clip,
                Pos2::new(r.left() + 26.0 * u, r.center().y),
                Align2::LEFT_CENTER,
                &lab,
                lf,
                Color32::WHITE,
            );
            if !val.is_empty() {
                let vf = reg(20.0 * u);
                let v = ellipsize(p, val, &vf, panel.width() * 0.44);
                let col = if *warn {
                    Color32::from_rgb(255, 150, 90)
                } else {
                    Color32::from_gray(175)
                };
                text(
                    &clip,
                    Pos2::new(r.right() - 26.0 * u, r.center().y),
                    Align2::RIGHT_CENTER,
                    &v,
                    vf,
                    col,
                );
            }
            if ui
                .interact(r, egui::Id::new(("list", title, n)), Sense::click())
                .clicked()
            {
                clicked = Some(n);
            }
        }
        if rows.len() > vis {
            text(
                p,
                Pos2::new(panel.right(), panel.bottom() + 28.0 * u),
                Align2::RIGHT_TOP,
                &format!("{} / {}", sel + 1, rows.len()),
                reg(18.0 * u),
                Color32::from_gray(130),
            );
        }
        clicked
    }
}

/// Título, texto do topo e atalhos do rodapé do navegador. Os atalhos de "usar pasta" só existem
/// quando se escolhe uma pasta: escolhendo um arquivo, eles não fazem nada.
pub(crate) fn browser_texts(mode: BrowseMode) -> (&'static str, &'static str, &'static [(&'static str, &'static str)]) {
    const FOLDER: &[(&str, &str)] = &[
        ("A", "Abrir"),
        ("B", "Subir"),
        ("Y", "Usar pasta atual"),
        ("X", "Usar destacada"),
    ];
    const FILE: &[(&str, &str)] = &[("A", "Abrir"), ("B", "Subir")];
    const PICK: &str = "A abrir  ·  Y usar a pasta atual  ·  X usar a pasta destacada  ·  B voltar";
    match mode {
        BrowseMode::Folder(FolderFor::Roms) => ("Escolher pasta de jogos", PICK, FOLDER),
        BrowseMode::Folder(FolderFor::Cloud) => ("Escolher a pasta da nuvem", PICK, FOLDER),
        BrowseMode::Exe(_) => (
            "Escolher o executável do emulador",
            "Escolha o arquivo .exe do emulador.",
            FILE,
        ),
        BrowseMode::Bios => (
            "Escolher a BIOS do PS2",
            "Escolha o arquivo .bin de 4 MB copiado do seu PS2.",
            FILE,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_a_file_offers_no_folder_shortcut_and_names_no_controller_button() {
        for mode in [BrowseMode::Bios, BrowseMode::Exe("pcsx2")] {
            let (_, sub, hints) = browser_texts(mode);
            assert_eq!(hints, [("A", "Abrir"), ("B", "Subir")]);
            assert!(!sub.starts_with("A ") && !sub.contains("B voltar"), "{sub}");
        }
    }

    #[test]
    fn picking_a_folder_keeps_the_folder_shortcuts() {
        for mode in [
            BrowseMode::Folder(FolderFor::Roms),
            BrowseMode::Folder(FolderFor::Cloud),
        ] {
            let (_, _, hints) = browser_texts(mode);
            assert!(hints.contains(&("Y", "Usar pasta atual")) && hints.contains(&("X", "Usar destacada")));
        }
    }
}
