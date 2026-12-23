//! BlastEm (Mega Drive): configuração própria do Aurora.
//! De fábrica o botão Guide e a tecla Esc abrem o menu do BlastEm (uma tela dentro do emulador). No Aurora o menu é o
//! do próprio Aurora, então esses atalhos são tirados. O controle (Xbox, PlayStation e outros pelo SDL) já vem
//! mapeado de fábrica pelo BlastEm.
use std::path::{Path, PathBuf};

const MARK: &str = "# Aurora: configuração do BlastEm (sem o menu do emulador)";

/// Pasta de dados do BlastEm (config, saves e savestates por jogo).
pub fn data_dir() -> PathBuf {
    // instância isolada (testes): nunca mexe na pasta de verdade do BlastEm
    if let Some(d) = std::env::var_os("AURORA_DATA") {
        return PathBuf::from(d).join("blastem-userdata");
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("blastem")
}

/// Tira do arquivo de configuração tudo que abre o menu do emulador e liga o vsync.
pub fn strip_menu(cfg: &str) -> String {
    let mut out = String::from(MARK);
    out.push('\n');
    for l in cfg.lines() {
        let t = l.trim();
        if t.split_whitespace().last() == Some("ui.menu") {
            continue;
        }
        if t == "vsync off" {
            out.push_str(&l.replace("vsync off", "vsync on"));
        } else {
            out.push_str(l);
        }
        out.push('\n');
    }
    out
}

/// Cria `blastem.cfg` (a partir do `default.cfg` da instalação) se ainda não existe ou se foi o Aurora que o fez.
/// Um arquivo que o usuário mexeu à mão fica como está.
pub fn prepare(exe: &Path) {
    prepare_in(exe, &data_dir());
}

fn prepare_in(exe: &Path, dir: &Path) {
    let Some(default) = exe
        .parent()
        .and_then(|d| std::fs::read_to_string(d.join("default.cfg")).ok())
    else {
        return;
    };
    let file = dir.join("blastem.cfg");
    if let Ok(cur) = std::fs::read_to_string(&file) {
        if !cur.starts_with(MARK) {
            return;
        }
    }
    let new = crate::keys2d::blastem_text(&strip_menu(&default));
    if std::fs::read_to_string(&file).ok().as_deref() != Some(new.as_str()) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&file, new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "bindings {\n\tkeys {\n\t\tesc ui.menu\n\t\tup gamepads.1.up\n\t}\n\tpads {\n\t\tbuttons {\n\t\t\tguide ui.menu\n\t\t\ta gamepads.n.a\n\t\t}\n\t\taxes {\n\t\t\tlefttrigger ui.menu\n\t\t}\n\t}\n}\nvideo {\n\tvsync off\n\tfullscreen off\n}\n";

    #[test]
    fn the_emulator_menu_shortcuts_are_removed_and_the_pad_stays() {
        let o = strip_menu(CFG);
        assert!(o.starts_with(MARK));
        assert!(!o.contains("ui.menu"), "{o}");
        assert!(o.contains("up gamepads.1.up") && o.contains("a gamepads.n.a"));
        assert!(o.contains("vsync on") && o.contains("fullscreen off"));
    }

    #[test]
    fn a_config_the_user_edited_is_left_alone() {
        let t = std::env::temp_dir().join(format!("aurora-bl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let data = t.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(t.join("emu")).unwrap();
        std::fs::write(t.join("emu/default.cfg"), CFG).unwrap();
        let exe = t.join("emu/blastem.exe");
        prepare_in(&exe, &data);
        let f = data.join("blastem.cfg");
        assert!(std::fs::read_to_string(&f).unwrap().starts_with(MARK));
        std::fs::write(&f, "meu arquivo\n").unwrap();
        prepare_in(&exe, &data);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "meu arquivo\n");
        let _ = std::fs::remove_dir_all(&t);
    }
}
