//! Roteiro de botões para os testes de ponta a ponta (AURORA_SCRIPT).
use super::*;

/// A ação fecha a tela atual (START na Configuração, X nas Opções do jogo...)? Fechar toca o som de voltar, não o de abrir.
pub(crate) fn closes_screen(screen: Screen, a: Act) -> bool {
    matches!(
        (screen, a),
        (Screen::Settings, Act::Settings)
            | (Screen::Store, Act::Settings)
            | (Screen::Update, Act::Settings)
            | (Screen::Browser, Act::Settings)
            | (Screen::GameMenu, Act::Menu | Act::Settings)
            | (Screen::Details, Act::Menu | Act::Settings)
            | (Screen::Osk, Act::Settings | Act::Search)
    )
}

pub(crate) fn screen_name(s: Screen) -> &'static str {
    match s {
        Screen::Home => "home",
        Screen::Settings => "settings",
        Screen::Browser => "browser",
        Screen::Osk => "osk",
        Screen::GameMenu => "gamemenu",
        Screen::Details => "details",
        Screen::Pause => "pause",
        Screen::Store => "store",
        Screen::Update => "update",
        Screen::Runtime => "runtime",
        Screen::Bios => "bios",
        Screen::Tour => "tour",
    }
}

pub(crate) fn parse_act(n: &str) -> Option<Act> {
    Some(match n.trim().to_lowercase().as_str() {
        "up" => Act::Up,
        "down" => Act::Down,
        "left" => Act::Left,
        "right" => Act::Right,
        "accept" => Act::Accept,
        "back" => Act::Back,
        "fav" => Act::Fav,
        "letter" => Act::Letter,
        "tabprev" => Act::TabPrev,
        "tabnext" => Act::TabNext,
        "pageup" => Act::PageUp,
        "pagedown" => Act::PageDown,
        "settings" => Act::Settings,
        "menu" => Act::Menu,
        "search" => Act::Search,
        _ => return None,
    })
}

/// Roteiro de botões para testes de ponta a ponta: AURORA_SCRIPT="right,down,settings,to:FPS,accept,back".
/// Uma ação a cada 8 quadros. "to:texto" desce na lista de Configurações até a linha que contém o texto.
/// Ao terminar registra "script done" no debug.log.
pub(crate) static WAIT_UNTIL: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

pub(crate) static HOTKEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// O próximo passo do roteiro é o atalho SELECT+START (valido com o jogo aberto).
pub(crate) fn script_wants_hotkey() -> bool {
    std::env::var("AURORA_SCRIPT").is_ok_and(|s| s.contains("hotkey"))
}

pub(crate) fn script_next(settings_item: Option<&str>, running: bool) -> Option<Act> {
    use std::sync::Mutex;
    static Q: Mutex<Option<(std::collections::VecDeque<String>, bool, u32)>> = Mutex::new(None);
    if WAIT_UNTIL.lock().ok()?.is_some_and(|t| Instant::now() < t) {
        return None;
    }
    let mut g = Q.lock().ok()?;
    let q = g.get_or_insert_with(|| {
        let list = std::env::var("AURORA_SCRIPT").unwrap_or_default();
        (
            list.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            std::env::var_os("AURORA_SCRIPT").is_none(),
            0,
        )
    });
    while let Some(tok) = q.0.front().cloned() {
        if let Some(want) = tok.strip_prefix("to:") {
            let here = settings_item.unwrap_or("");
            if here.to_lowercase().contains(&want.to_lowercase()) || q.2 > 80 {
                q.0.pop_front();
                q.2 = 0;
                continue;
            }
            q.2 += 1;
            return Some(Act::Down);
        }
        if tok == "hotkey" {
            if !running {
                return None; // espera o jogo abrir
            }
            q.0.pop_front();
            HOTKEY.store(true, std::sync::atomic::Ordering::SeqCst);
            return None;
        }
        q.0.pop_front();
        if tok == "wait" {
            // um passo sem apertar nada, por tempo de relógio (o menu em jogo ignora botões por 0,7 s)
            *WAIT_UNTIL.lock().ok()? = Some(std::time::Instant::now() + Duration::from_millis(250));
            return None;
        }
        if let Some(a) = parse_act(&tok) {
            return Some(a);
        }
    }
    if !q.1 {
        q.1 = true;
        paths::dbg("script done");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub(crate) fn script_names_map_to_every_button() {
        for n in [
            "up", "down", "left", "right", "accept", "back", "fav", "letter", "tabprev", "tabnext", "pageup",
            "pagedown", "settings", "menu", "search",
        ] {
            assert!(parse_act(n).is_some(), "{n}");
        }
        assert!(parse_act("xyz").is_none());
    }

    #[test]
    pub(crate) fn leaving_a_screen_with_the_same_button_that_opens_it_sounds_like_going_back() {
        use crate::sound::{sfx_for, Sfx};
        let is = |s: Sfx, n: &str| format!("{s:?}") == n;
        // START abre a Configuração (som de abrir) e START dentro dela fecha (som de voltar)
        assert!(!closes_screen(Screen::Home, Act::Settings));
        assert!(is(
            sfx_for(Act::Settings, closes_screen(Screen::Home, Act::Settings)),
            "Open"
        ));
        assert!(closes_screen(Screen::Settings, Act::Settings));
        assert!(is(
            sfx_for(Act::Settings, closes_screen(Screen::Settings, Act::Settings)),
            "Back"
        ));
        // X abre as Opções do jogo e fecha de novo
        assert!(!closes_screen(Screen::Home, Act::Menu));
        assert!(closes_screen(Screen::GameMenu, Act::Menu));
        // dentro de Configurações, X/SELECT não fecham nada
        assert!(!closes_screen(Screen::Settings, Act::Menu) && !closes_screen(Screen::Settings, Act::Search));
        // B é sempre "voltar" por si só
        assert!(is(sfx_for(Act::Back, false), "Back"));
    }
}
