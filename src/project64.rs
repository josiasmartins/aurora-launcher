//! Project64 (Nintendo 64): configuração feita pelo Aurora antes de abrir o jogo.
//! De fábrica ele mostra uma tela de boas-vindas para escolher o idioma, abre em janela e só tem o teclado mapeado.
//! O Aurora escolhe o idioma, liga a tela cheia e usa o plugin N-Rage em modo XInput, que já traz o mapa do controle
//! Xbox (analógico, C no direcional direito, Z no gatilho esquerdo). Fontes: `AppInit.cpp`, `Language.cpp` e
//! `nragev20/FileAccess.cpp` do projeto oficial.
use std::path::Path;

/// Só com o nome em inglês a tela de boas-vindas não aparece (testado na 4.0; o nome em português não casa).
const LANGUAGE: &str = "English";
const NRAGE: &str = "Input\\PJ64_NRage.dll";

/// Define `chave=valor` na seção. `overwrite = false` respeita o que já estiver escrito.
fn set(text: &str, section: &str, key: &str, value: &str, overwrite: bool) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = format!("[{section}]");
    let Some(start) = lines.iter().position(|l| l.trim() == header) else {
        lines.push(header);
        lines.push(format!("{key}={value}"));
        return lines.join("\n") + "\n";
    };
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + 1 + i);
    match (start + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
        Some(i) if overwrite => lines[i] = format!("{key}={value}"),
        Some(_) => {}
        None => lines.insert(end, format!("{key}={value}")),
    }
    lines.join("\n") + "\n"
}

/// `Config/Project64.cfg` com o que o Aurora precisa. A tela cheia segue a opção do Aurora; o resto que o usuário
/// já escolheu fica.
pub fn settings(current: &str, fullscreen: bool) -> String {
    let t = set(current, "Settings", "Current Language", LANGUAGE, false);
    let t = set(
        &t,
        "Settings",
        "Auto Full Screen",
        if fullscreen { "1" } else { "0" },
        true,
    );
    let t = set(&t, "Settings", "Enable Discord RPC", "0", false);
    // o recompilador da 4.0 (build 6807) deixa a tela preta (testado com o Mario Kart 64); o interpretador roda bem
    let t = set(&t, "Settings", "Force Interpreter CPU", "1", false);
    set(&t, "Plugin", "Controller Dll", NRAGE, false)
}

/// `Config/NRage.ini` do Aurora: `pads` controles Xbox ligados, sem os avisos por cima do jogo.
pub fn pad_config(pads: usize) -> String {
    let mut t = String::from("[General]\nShowMessages=0\n");
    for i in 1..=4 {
        // o N-Rage vem com um Memory Pak no controle, mas sem arquivo: abriria uma caixa de aviso em cima do jogo
        let plugged = u8::from(i <= pads.clamp(1, 4));
        t += &format!("[Controller {i}]\nPlugged={plugged}\nxInput=1\nPakType=1\nMemPakFile=Aurora{i}.mpk\n");
    }
    t
}

/// O arquivo pode ser reescrito? Só se não existe ou se é um dos que o Aurora gera.
fn ours(current: Option<&str>) -> bool {
    current.is_none_or(|c| (1..=4).any(|n| c.replace("\r\n", "\n") == pad_config(n)))
}

pub fn prepare(exe: &Path, fullscreen: bool, pads: usize) {
    let Some(dir) = exe.parent() else { return };
    let cfg = dir.join("Config");
    let _ = std::fs::create_dir_all(&cfg);
    let file = cfg.join("Project64.cfg");
    let current = std::fs::read_to_string(&file).unwrap_or_default();
    let new = settings(&current, fullscreen);
    if new != current.replace("\r\n", "\n") {
        let _ = std::fs::write(&file, new);
    }
    // o plugin não cria a pasta dos Memory Paks: sem ela, outra caixa de erro
    let _ = std::fs::create_dir_all(dir.join("MemPaks"));
    let ini = cfg.join("NRage.ini");
    if ours(std::fs::read_to_string(&ini).ok().as_deref()) {
        let _ = std::fs::write(&ini, pad_config(pads));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_install_gets_language_fullscreen_and_the_xbox_plugin() {
        let t = settings("", true);
        for line in [
            "Current Language=English",
            "Auto Full Screen=1",
            "Force Interpreter CPU=1",
            "Controller Dll=Input\\PJ64_NRage.dll",
        ] {
            assert!(t.lines().any(|l| l == line), "{line}\n{t}");
        }
        assert_eq!(settings(&t, true), t, "aplicar de novo não muda nada");
    }

    #[test]
    fn what_the_user_chose_stays_except_fullscreen_which_follows_aurora() {
        let user = "[Settings]\r\nCurrent Language=Português (Brasil)\r\nAuto Full Screen=1\r\n[Plugin]\r\nController Dll=Input\\Project64-Input.dll\r\n";
        let t = settings(user, false);
        assert!(t.contains("Current Language=Português (Brasil)"));
        assert!(t.contains("Controller Dll=Input\\Project64-Input.dll"));
        assert!(t.contains("Auto Full Screen=0") && !t.contains("Auto Full Screen=1"));
        assert_eq!(t.matches("[Settings]").count(), 1);
    }

    #[test]
    fn every_pad_has_a_memory_pak_file_of_its_own() {
        let t = pad_config(1);
        for i in 1..=4 {
            assert!(t.contains(&format!("PakType=1\nMemPakFile=Aurora{i}.mpk")), "{t}");
        }
    }

    #[test]
    fn as_many_pads_are_plugged_as_are_connected_and_a_user_file_is_left_alone() {
        assert_eq!(
            pad_config(0).matches("Plugged=1").count(),
            1,
            "o jogador 1 sempre existe"
        );
        assert_eq!(pad_config(2).matches("Plugged=1").count(), 2);
        assert_eq!(pad_config(9).matches("Plugged=1").count(), 4);
        assert!(ours(None) && ours(Some(&pad_config(3).replace('\n', "\r\n"))));
        assert!(!ours(Some("[General]\nLanguage=22\n")));
    }
}
