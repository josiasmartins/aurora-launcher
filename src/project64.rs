//! Project64 (Nintendo 64): configuração feita pelo Aurora antes de abrir o jogo.
//! De fábrica ele mostra uma tela de boas-vindas para escolher o idioma, abre em janela e só tem o teclado mapeado.
//! O Aurora escolhe o idioma, liga a tela cheia e usa o plugin N-Rage em modo XInput, que já traz o mapa do controle
//! Xbox (analógico, C no direcional direito, Z no gatilho esquerdo). Fontes: `AppInit.cpp`, `Language.cpp` e
//! `nragev20/FileAccess.cpp` do projeto oficial.
//!
//! Tela cheia: o plugin de vídeo troca o modo do monitor (`ChangeDisplaySettings`, `ScreenResolution.cpp`) e, sem
//! escolha salva, pega o ÚLTIMO modo listado com a resolução atual, seja qual for a frequência. Num monitor real isso
//! foi de 60 para 29 Hz e derrubou o sinal (tela preta). O Aurora aponta o plugin para o modo que já está em uso.
use std::path::Path;

/// Só com o nome em inglês a tela de boas-vindas não aparece (testado na 4.0; o nome em português não casa).
const LANGUAGE: &str = "English";
const NRAGE: &str = "Input\\PJ64_NRage.dll";

/// Modo de vídeo: (largura, altura, frequência, bits por pixel).
type Mode = (u32, u32, u32, u32);

/// Posição do modo atual na lista como o plugin a monta: só 32 bits, sem repetir o vizinho igual.
fn mode_index(modes: &[Mode], current: (u32, u32, u32)) -> Option<usize> {
    let mut list: Vec<(u32, u32, u32)> = Vec::new();
    for &(w, h, hz, bpp) in modes {
        if bpp == 32 && list.last() != Some(&(w, h, hz)) {
            list.push((w, h, hz));
        }
    }
    list.iter().position(|&m| m == current)
}

/// "1920x1080@60" -> (1920, 1080, 60)
fn parse_mode(t: &str) -> Option<(u32, u32, u32)> {
    let (size, hz) = t.trim().split_once('@')?;
    let (w, h) = size.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?, hz.parse().ok()?))
}

/// Modos do monitor principal e o que está em uso. `AURORA_DISPLAY` ("atual|modo,modo,...") simula um monitor.
fn display_modes() -> Option<(Vec<Mode>, (u32, u32, u32))> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    if let Ok(fake) = std::env::var("AURORA_DISPLAY") {
        let (current, list) = fake.split_once('|')?;
        let modes = list.split(',').filter_map(parse_mode).map(|(w, h, f)| (w, h, f, 32));
        return Some((modes.collect(), parse_mode(current)?));
    }
    let read = |i: u32| -> Option<Mode> {
        let mut m: DEVMODEW = unsafe { std::mem::zeroed() };
        m.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), i, &mut m) } != 0;
        ok.then_some((m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency, m.dmBitsPerPel))
    };
    let (w, h, f, _) = read(ENUM_CURRENT_SETTINGS)?;
    Some(((0..).map_while(read).collect(), (w, h, f)))
}

/// Índice para `[Video] FullScreenRes` com que a tela cheia não troca o modo do monitor.
fn current_mode_index() -> Option<usize> {
    let (modes, current) = display_modes()?;
    mode_index(&modes, current)
}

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
/// já escolheu fica. Sem saber o modo do monitor (`mode` = None), a tela cheia dele fica desligada.
pub fn settings(current: &str, fullscreen: bool, mode: Option<usize>) -> String {
    let t = set(current, "Settings", "Current Language", LANGUAGE, false);
    let auto = if fullscreen && mode.is_some() { "1" } else { "0" };
    let t = set(&t, "Settings", "Auto Full Screen", auto, true);
    // vale mesmo por cima de outra escolha: trocar de modo derruba o sinal de alguns monitores
    let t = match mode {
        Some(i) => set(&t, "Video", "FullScreenRes", &i.to_string(), true),
        None => t,
    };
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
    let new = settings(&current, fullscreen, current_mode_index());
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
        let t = settings("", true, Some(3));
        for line in [
            "Current Language=English",
            "Auto Full Screen=1",
            "Force Interpreter CPU=1",
            "Controller Dll=Input\\PJ64_NRage.dll",
        ] {
            assert!(t.lines().any(|l| l == line), "{line}\n{t}");
        }
        assert_eq!(settings(&t, true, Some(3)), t, "aplicar de novo não muda nada");
    }

    #[test]
    fn what_the_user_chose_stays_except_fullscreen_which_follows_aurora() {
        let user = "[Settings]\r\nCurrent Language=Português (Brasil)\r\nAuto Full Screen=1\r\n[Plugin]\r\nController Dll=Input\\Project64-Input.dll\r\n";
        let t = settings(user, false, Some(3));
        assert!(t.contains("Current Language=Português (Brasil)"));
        assert!(t.contains("Controller Dll=Input\\Project64-Input.dll"));
        assert!(t.contains("Auto Full Screen=0") && !t.contains("Auto Full Screen=1"));
        assert_eq!(t.matches("[Settings]").count(), 1);
    }

    fn modes(hz: &[u32]) -> Vec<Mode> {
        hz.iter().map(|&f| (1920, 1080, f, 32)).collect()
    }

    #[test]
    fn the_index_points_at_the_mode_in_use_not_at_the_last_one() {
        // o monitor em que a tela apagou: o último 1080p da lista é o de 29 Hz
        let portable = modes(&[60, 59, 50, 24, 23, 25, 30, 29]);
        assert_eq!(mode_index(&portable, (1920, 1080, 60)), Some(0));
        assert_eq!(mode_index(&portable, (1920, 1080, 29)), Some(7));
        // tela de notebook: 144 Hz no meio da lista
        assert_eq!(mode_index(&modes(&[60, 144, 120, 100, 75]), (1920, 1080, 144)), Some(1));
        // o plugin ignora 16 bits e os vizinhos repetidos
        let mixed = [
            (640, 480, 60, 16),
            (640, 480, 60, 32),
            (640, 480, 60, 32),
            (1920, 1080, 60, 32),
        ];
        assert_eq!(mode_index(&mixed, (1920, 1080, 60)), Some(1));
        assert_eq!(mode_index(&portable, (2560, 1440, 60)), None);
    }

    #[test]
    fn fullscreen_uses_that_index_and_stays_off_when_the_mode_is_unknown() {
        let t = settings("[Video]\nFullScreenRes=7\nresolution=8\n", true, Some(0));
        assert!(t.contains("FullScreenRes=0") && t.contains("resolution=8"), "{t}");
        let t = settings("", true, None);
        assert!(t.contains("Auto Full Screen=0") && !t.contains("FullScreenRes"), "{t}");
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
