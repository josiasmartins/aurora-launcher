//! Entrada unificada: controle (gilrs) + teclado -> ações.
use gilrs::{Axis, Button, EventType, Gilrs};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    Fav,
    Letter,
    TabPrev,
    TabNext,
    PageUp,
    PageDown,
    Settings,
    Menu,
    Search,
}

pub struct Pad {
    gilrs: Option<Gilrs>,
    pub name: Option<String>,
    /// Todos os controles ligados (Xbox e SDL), até 8; a posição é a vaga do jogador.
    pub pads: Vec<crate::controllers::Controller>,
    dirs: [bool; 4], // up, down, left, right
    stick: [bool; 4],
    dpad: [bool; 4],
    held: Option<(usize, Instant, Instant)>,
    xi_prev: u32,
    xi_fresh: bool,
    xi_held: Option<(u32, Instant, Instant)>,
    name_check: Instant,
}

const DIR_ACTS: [Act; 4] = [Act::Up, Act::Down, Act::Left, Act::Right];

/// Teclado no Aurora: as mesmas teclas dos jogos (I J K L = os quatro botões, Q/E = LB/RB, 1/3 = LT/RT, Backspace =
/// Select), além de Enter/Esc e das teclas F de sempre. No teclado da tela (`osk`) as letras só digitam.
pub(crate) fn key_act(key: egui::Key, shift: bool, osk: bool) -> Option<Act> {
    use egui::Key;
    Some(match key {
        Key::ArrowUp => Act::Up,
        Key::ArrowDown => Act::Down,
        Key::ArrowLeft => Act::Left,
        Key::ArrowRight => Act::Right,
        Key::Enter => Act::Accept,
        Key::Escape => Act::Back,
        Key::F1 => Act::Settings,
        Key::F2 => Act::Fav,
        Key::F3 => Act::Letter,
        Key::F4 => Act::Menu,
        Key::F5 => Act::Search,
        Key::PageUp => Act::PageUp,
        Key::PageDown => Act::PageDown,
        Key::Tab if shift => Act::TabPrev,
        Key::Tab => Act::TabNext,
        _ if osk => return None,
        Key::K => Act::Accept,
        Key::L => Act::Back,
        Key::J => Act::Menu,
        Key::I => Act::Fav,
        Key::Q => Act::TabPrev,
        Key::E => Act::TabNext,
        Key::Num1 => Act::PageUp,
        Key::Num3 => Act::PageDown,
        Key::O => Act::Settings,
        Key::Backspace => Act::Search,
        _ => return None,
    })
}

/// A tecla que faz o papel de um botão, para os avisos na tela quando só o teclado está em uso.
pub(crate) fn key_name(button: &str) -> &str {
    match button {
        "A" => "Enter",
        "B" => "Esc",
        "X" => "J",
        "Y" => "I",
        "LB" => "Q",
        "RB" => "E",
        "SELECT" => "Backspace",
        "START" => "O",
        other => other,
    }
}

/// "A = atualizar" vira "Enter = atualizar" quando é o teclado que está em uso.
pub(crate) fn key_text(text: &str, keyboard: bool) -> String {
    if !keyboard {
        return text.to_string();
    }
    text.replace("A = ", "Enter = ")
        .replace("pressione A ", "pressione Enter ")
        .replace("— A para", "— Enter para")
}

/// Os ícones seguem o último aparelho usado: tecla apertada = teclado, botão do controle = controle.
pub(crate) fn keyboard_in_use(current: bool, key_pressed: bool, pad_used: bool) -> bool {
    if pad_used {
        false
    } else {
        current || key_pressed
    }
}

#[cfg(test)]
mod keyboard_tests {
    use super::*;
    use egui::Key;

    #[test]
    fn the_app_uses_the_same_keys_as_the_games() {
        for (key, act) in [
            (Key::K, Act::Accept),
            (Key::L, Act::Back),
            (Key::J, Act::Menu),
            (Key::I, Act::Fav),
            (Key::Q, Act::TabPrev),
            (Key::E, Act::TabNext),
            (Key::Backspace, Act::Search),
        ] {
            assert_eq!(key_act(key, false, false), Some(act), "{key:?}");
            assert_eq!(key_act(key, false, true), None, "no teclado da tela {key:?} só digita");
        }
        assert_eq!(key_act(Key::Enter, false, true), Some(Act::Accept));
    }

    #[test]
    fn the_icons_follow_the_last_device_used() {
        assert!(keyboard_in_use(false, true, false));
        assert!(keyboard_in_use(true, false, false));
        assert!(!keyboard_in_use(true, false, true));
        assert_eq!(key_name("A"), "Enter");
        assert_eq!(key_name("▲▼"), "▲▼");
        assert_eq!(key_text("A = remover", true), "Enter = remover");
        assert_eq!(key_text("A = remover", false), "A = remover");
    }
}

/// Rodando um roteiro (`AURORA_SCRIPT`)? Então a entrada real é ignorada.
fn scripted() -> bool {
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var_os("AURORA_SCRIPT").is_some())
}

/// Nome do controle para mostrar: o do gilrs, ou "Controle Xbox" se só o XInput o enxerga.
pub(crate) fn pick_name(gilrs: Option<String>, xinput_connected: bool) -> Option<String> {
    gilrs.or_else(|| xinput_connected.then(|| "Controle Xbox".to_string()))
}

/// O XInput entra quando o gilrs não vê nenhum controle, e só com a janela em foco
/// (sem foco o Aurora não deve reagir ao controle que está jogando outra coisa).
pub(crate) fn use_xinput(gilrs_has_pad: bool, focused: bool) -> bool {
    !gilrs_has_pad && focused
}

/// Botão do controle (gilrs) -> ação do menu. O direcional é tratado à parte (repetição automática).
pub(crate) fn button_act(b: Button) -> Option<Act> {
    Some(match b {
        Button::South => Act::Accept,
        Button::East => Act::Back,
        Button::North => Act::Fav,
        Button::West => Act::Menu,
        Button::Select => Act::Search,
        Button::LeftTrigger => Act::TabPrev,
        Button::RightTrigger => Act::TabNext,
        Button::LeftTrigger2 => Act::PageUp,
        Button::RightTrigger2 => Act::PageDown,
        Button::Start => Act::Settings,
        _ => return None,
    })
}

/// Botões do XInput (máscara de bits) -> ação.
pub(crate) const XI_BUTTONS: [(u32, Act); 8] = [
    (0x1000, Act::Accept),
    (0x2000, Act::Back),
    (0x8000, Act::Fav),
    (0x4000, Act::Menu),
    (0x0100, Act::TabPrev),
    (0x0200, Act::TabNext),
    (0x0010, Act::Settings),
    (0x0020, Act::Search),
];

/// Direções do XInput: direcional digital (bits baixos) ou analógico esquerdo (bits altos).
pub(crate) const XI_DIRS: [(u32, Act); 4] = [
    (0x1 | 0x10000, Act::Up),
    (0x2 | 0x20000, Act::Down),
    (0x4 | 0x40000, Act::Left),
    (0x8 | 0x80000, Act::Right),
];

/// Botões + analógico esquerdo numa só máscara.
pub(crate) fn xinput_mask(b: u16, lx: i16, ly: i16) -> u32 {
    let mut m = b as u32;
    if ly > 18000 {
        m |= 0x10000;
    }
    if ly < -18000 {
        m |= 0x20000;
    }
    if lx < -18000 {
        m |= 0x40000;
    }
    if lx > 18000 {
        m |= 0x80000;
    }
    m
}

/// Intervalo da repetição de uma direção segurada (None = ainda não repete).
pub(crate) fn repeat_interval_ms(held: Duration) -> Option<u64> {
    if held <= Duration::from_millis(380) {
        None
    } else if held > Duration::from_millis(1400) {
        Some(45)
    } else {
        Some(95)
    }
}

fn log_pads(pads: &[crate::controllers::Controller]) {
    let list: Vec<String> = pads.iter().map(|c| format!("{}:{}", c.kind_label(), c.name)).collect();
    crate::paths::dbg(&format!("controllers {}: {}", pads.len(), list.join(" | ")));
}

impl Pad {
    pub fn new() -> Pad {
        let gilrs = Gilrs::new().ok();
        let name = gilrs
            .as_ref()
            .and_then(|g| g.gamepads().next().map(|(_, p)| p.name().to_string()));
        let pads = crate::controllers::detect(gilrs.as_ref());
        log_pads(&pads);
        Pad {
            pads,
            gilrs,
            name,
            dirs: [false; 4],
            stick: [false; 4],
            dpad: [false; 4],
            held: None,
            xi_prev: 0,
            xi_fresh: true,
            xi_held: None,
            name_check: Instant::now() - Duration::from_secs(5),
        }
    }

    fn gilrs_has_pad(&self) -> bool {
        self.gilrs
            .as_ref()
            .is_some_and(|g| g.gamepads().any(|(_, p)| p.is_connected()))
    }

    /// O nome mostrado no topo acompanha o que existe de verdade (e não só os eventos de conexão,
    /// que se perdem enquanto o jogo roda ou a janela está sem foco).
    fn refresh_name(&mut self) {
        if self.name_check.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.name_check = Instant::now();
        let gilrs_name = self.gilrs.as_ref().and_then(|g| {
            g.gamepads()
                .find(|(_, p)| p.is_connected())
                .map(|(_, p)| p.name().to_string())
        });
        let now = crate::controllers::detect(self.gilrs.as_ref());
        if now != self.pads {
            log_pads(&now);
        }
        self.pads = now;
        let xi = gilrs_name.is_none() && self.pads.iter().any(|c| c.kind == crate::controllers::Kind::Xbox);
        self.name = pick_name(gilrs_name, xi);
        if std::env::var_os("AURORA_PADS").is_some() {
            self.name = self.pads.first().map(|c| c.name.clone());
        }
    }

    /// Entrada do menu do Aurora: eventos do gilrs e, se o Windows não os entrega (janela sem foco
    /// para o gilrs, controle que ele não reconhece), a leitura direta do XInput.
    pub fn poll_menu(&mut self, out: &mut Vec<Act>, focused: bool) {
        // execução com roteiro (testes): só vale o roteiro; o controle de verdade na mesa não interfere
        if scripted() {
            self.drain();
            return;
        }
        self.poll(out);
        self.refresh_name();
        if use_xinput(self.gilrs_has_pad(), focused) {
            self.poll_xinput(out);
        } else {
            self.xi_fresh = true; // ao voltar para o XInput, botões já pressionados não contam
        }
    }

    /// Descarta eventos (enquanto um jogo está rodando).
    pub fn drain(&mut self) {
        if let Some(g) = self.gilrs.as_mut() {
            while g.next_event().is_some() {}
        }
        self.dirs = [false; 4];
        self.stick = [false; 4];
        self.dpad = [false; 4];
        self.held = None;
        self.xi_fresh = true;
        self.xi_held = None;
        self.refresh_name();
    }

    /// Leitura por XInput: funciona mesmo sem foco (usada no menu em jogo).
    pub fn poll_xinput(&mut self, out: &mut Vec<Act>) {
        let (b, lx, ly) = crate::winutil::xinput_state();
        let m = xinput_mask(b, lx, ly);
        if self.xi_fresh {
            // botões ainda pressionados do atalho de abertura não contam como novos
            self.xi_prev = m;
            self.xi_fresh = false;
            return;
        }
        let new = m & !self.xi_prev;
        self.xi_prev = m;
        for (bit, act) in XI_BUTTONS {
            if new & bit != 0 {
                out.push(act);
            }
        }
        let dirs = XI_DIRS;
        let now = Instant::now();
        let mut active = None;
        for (mask, act) in dirs {
            if m & mask != 0 {
                active = Some(mask);
                if new & mask != 0 {
                    out.push(act);
                    self.xi_held = Some((mask, now, now));
                }
                break;
            }
        }
        match (active, self.xi_held) {
            (None, _) => self.xi_held = None,
            (Some(a), Some((hm, start, last)))
                if a == hm && now - start > Duration::from_millis(380) && now - last > Duration::from_millis(110) =>
            {
                if let Some((_, act)) = dirs.iter().find(|(mk, _)| *mk == a) {
                    out.push(*act);
                }
                self.xi_held = Some((hm, start, now));
            }
            _ => {}
        }
    }

    pub fn poll(&mut self, out: &mut Vec<Act>) {
        let Some(g) = self.gilrs.as_mut() else { return };
        while let Some(ev) = g.next_event() {
            if std::env::var_os("AURORA_LOG").is_some() {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(crate::paths::data_dir().join("pad.log"))
                {
                    let _ = writeln!(f, "{} {:?}", g.gamepad(ev.id).name(), ev.event);
                }
            }
            match ev.event {
                EventType::Connected => self.name = Some(g.gamepad(ev.id).name().to_string()),
                EventType::Disconnected => self.name = g.gamepads().next().map(|(_, p)| p.name().to_string()),
                EventType::ButtonPressed(b, _) => match b {
                    Button::DPadUp => self.dpad[0] = true,
                    Button::DPadDown => self.dpad[1] = true,
                    Button::DPadLeft => self.dpad[2] = true,
                    Button::DPadRight => self.dpad[3] = true,
                    other => out.extend(button_act(other)),
                },
                EventType::ButtonReleased(b, _) => match b {
                    Button::DPadUp => self.dpad[0] = false,
                    Button::DPadDown => self.dpad[1] = false,
                    Button::DPadLeft => self.dpad[2] = false,
                    Button::DPadRight => self.dpad[3] = false,
                    _ => {}
                },
                EventType::AxisChanged(a, v, _) => match a {
                    Axis::LeftStickX => {
                        self.stick[2] = v < -0.55;
                        self.stick[3] = v > 0.55;
                    }
                    Axis::LeftStickY => {
                        self.stick[0] = v > 0.55;
                        self.stick[1] = v < -0.55;
                    }
                    Axis::DPadX => {
                        self.dpad[2] = v < -0.5;
                        self.dpad[3] = v > 0.5;
                    }
                    Axis::DPadY => {
                        self.dpad[0] = v > 0.5;
                        self.dpad[1] = v < -0.5;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        // Direções com repetição automática.
        let now = Instant::now();
        let cur: [bool; 4] = std::array::from_fn(|i| self.dpad[i] || self.stick[i]);
        for i in 0..4 {
            if cur[i] && !self.dirs[i] {
                out.push(DIR_ACTS[i]);
                self.held = Some((i, now, now));
            }
        }
        self.dirs = cur;
        if let Some((i, start, last)) = self.held {
            if !cur[i] {
                self.held = None;
            } else {
                let held_for = now - start;
                if repeat_interval_ms(held_for).is_some_and(|ms| now - last > Duration::from_millis(ms)) {
                    out.push(DIR_ACTS[i]);
                    self.held = Some((i, start, now));
                }
            }
        }
    }

    pub fn active(&self) -> bool {
        self.held.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_action_is_reachable_from_the_pad() {
        // se alguém tirar um botão do mapa, a ação some do controle: este teste avisa
        let all = [
            Button::South,
            Button::East,
            Button::North,
            Button::West,
            Button::Select,
            Button::LeftTrigger,
            Button::RightTrigger,
            Button::LeftTrigger2,
            Button::RightTrigger2,
            Button::Start,
        ];
        let got: Vec<Act> = all.iter().filter_map(|&b| button_act(b)).collect();
        assert_eq!(got.len(), all.len());
        for a in [
            Act::Accept,
            Act::Back,
            Act::Fav,
            Act::Menu,
            Act::Search,
            Act::TabPrev,
            Act::TabNext,
            Act::PageUp,
            Act::PageDown,
            Act::Settings,
        ] {
            assert!(got.contains(&a), "{a:?} sem botão");
        }
    }

    #[test]
    fn pad_buttons_follow_the_console_convention() {
        assert_eq!(button_act(Button::South), Some(Act::Accept)); // A/X confirma
        assert_eq!(button_act(Button::East), Some(Act::Back)); // B/O volta
        assert_eq!(button_act(Button::Start), Some(Act::Settings));
        assert_eq!(button_act(Button::Mode), None);
        assert_eq!(button_act(Button::DPadUp), None); // o direcional repete: não é botão simples
    }

    #[test]
    fn xinput_buttons_are_unique_and_match_the_xinput_layout() {
        let mut bits: Vec<u32> = XI_BUTTONS.iter().map(|(b, _)| *b).collect();
        bits.sort();
        bits.dedup();
        assert_eq!(bits.len(), XI_BUTTONS.len());
        let find = |a| XI_BUTTONS.iter().find(|(_, x)| *x == a).unwrap().0;
        assert_eq!(find(Act::Accept), 0x1000); // XINPUT_GAMEPAD_A
        assert_eq!(find(Act::Back), 0x2000); // B
        assert_eq!(find(Act::Fav), 0x8000); // Y
        assert_eq!(find(Act::Menu), 0x4000); // X
        assert_eq!(find(Act::TabPrev), 0x0100); // LB
        assert_eq!(find(Act::TabNext), 0x0200); // RB
        assert_eq!(find(Act::Settings), 0x0010); // Start
        assert_eq!(find(Act::Search), 0x0020); // Back/Select
    }

    #[test]
    fn xinput_stick_becomes_direction_only_past_the_dead_zone() {
        assert_eq!(xinput_mask(0, 0, 0), 0);
        assert_eq!(xinput_mask(0, 17000, -17000), 0); // dentro da zona morta
        assert_ne!(xinput_mask(0, 0, 20000) & 0x10000, 0); // cima
        assert_ne!(xinput_mask(0, 0, -20000) & 0x20000, 0); // baixo
        assert_ne!(xinput_mask(0, -20000, 0) & 0x40000, 0); // esquerda
        assert_ne!(xinput_mask(0, 20000, 0) & 0x80000, 0); // direita
                                                           // o direcional digital e o analógico geram a mesma ação
        for (mask, act) in XI_DIRS {
            assert_eq!(mask & 0xF, mask & 0xFFFF);
            assert!(mask & 0xF0000 != 0, "{act:?}");
        }
        assert_eq!(xinput_mask(0x1000, 0, 0), 0x1000); // botões passam sem alteração
    }

    #[test]
    fn controller_label_never_says_none_while_a_pad_exists() {
        assert_eq!(pick_name(Some("Xbox One".into()), true).as_deref(), Some("Xbox One"));
        assert_eq!(
            pick_name(None, true).as_deref(),
            Some("Controle Xbox"),
            "gilrs perdeu o controle, mas o XInput o vê"
        );
        assert_eq!(pick_name(None, false), None);
    }

    #[test]
    fn xinput_takes_over_only_when_gilrs_is_blind_and_the_window_is_focused() {
        assert!(use_xinput(false, true));
        assert!(!use_xinput(true, true), "dois leitores = toque duplicado");
        assert!(!use_xinput(false, false), "sem foco não reage");
    }

    #[test]
    fn held_direction_repeats_after_a_delay_and_speeds_up() {
        assert_eq!(repeat_interval_ms(Duration::from_millis(100)), None);
        assert_eq!(repeat_interval_ms(Duration::from_millis(380)), None);
        assert_eq!(repeat_interval_ms(Duration::from_millis(500)), Some(95));
        assert_eq!(repeat_interval_ms(Duration::from_millis(2000)), Some(45));
    }

    #[test]
    fn xinput_ignores_buttons_held_when_opening_and_fires_once_per_press() {
        // reproduz o laço de poll_xinput sobre máscaras (sem depender de um controle ligado)
        let mut prev = 0x1000u32; // A ainda pressionado do atalho que abriu o menu
        let step = |prev: &mut u32, m: u32| -> Vec<Act> {
            let new = m & !*prev;
            *prev = m;
            XI_BUTTONS
                .iter()
                .filter(|(b, _)| new & b != 0)
                .map(|(_, a)| *a)
                .collect()
        };
        assert!(step(&mut prev, 0x1000).is_empty()); // segurar não repete
        assert!(step(&mut prev, 0).is_empty());
        assert_eq!(step(&mut prev, 0x1000), vec![Act::Accept]); // novo toque
        assert_eq!(step(&mut prev, 0x1000 | 0x2000), vec![Act::Back]); // só o novo botão
    }
}
