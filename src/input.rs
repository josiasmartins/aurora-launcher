//! Entrada unificada: controle (gilrs) + teclado -> ações.
use gilrs::{Axis, Button, EventType, Gilrs};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Up, Down, Left, Right, Accept, Back, Fav, Letter, TabPrev, TabNext, PageUp, PageDown, Settings, Menu, Search,
}

pub struct Pad {
    gilrs: Option<Gilrs>,
    pub name: Option<String>,
    dirs: [bool; 4], // up, down, left, right
    stick: [bool; 4],
    dpad: [bool; 4],
    held: Option<(usize, Instant, Instant)>,
    xi_prev: u32,
    xi_fresh: bool,
    xi_held: Option<(u32, Instant, Instant)>,
}

const DIR_ACTS: [Act; 4] = [Act::Up, Act::Down, Act::Left, Act::Right];

impl Pad {
    pub fn new() -> Pad {
        let gilrs = Gilrs::new().ok();
        let name = gilrs.as_ref().and_then(|g| g.gamepads().next().map(|(_, p)| p.name().to_string()));
        Pad { gilrs, name, dirs: [false; 4], stick: [false; 4], dpad: [false; 4], held: None, xi_prev: 0, xi_fresh: true, xi_held: None }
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
    }

    /// Leitura por XInput: funciona mesmo sem foco (usada no menu em jogo).
    pub fn poll_xinput(&mut self, out: &mut Vec<Act>) {
        let (b, lx, ly) = crate::winutil::xinput_state();
        let mut m = b as u32;
        if ly > 18000 { m |= 0x10000; }
        if ly < -18000 { m |= 0x20000; }
        if lx < -18000 { m |= 0x40000; }
        if lx > 18000 { m |= 0x80000; }
        if self.xi_fresh {
            // botões ainda pressionados do atalho de abertura não contam como novos
            self.xi_prev = m;
            self.xi_fresh = false;
            return;
        }
        let new = m & !self.xi_prev;
        self.xi_prev = m;
        for (bit, act) in [(0x1000u32, Act::Accept), (0x2000, Act::Back), (0x8000, Act::Fav), (0x4000, Act::Menu), (0x0100, Act::TabPrev), (0x0200, Act::TabNext), (0x0010, Act::Settings), (0x0020, Act::Search)] {
            if new & bit != 0 {
                out.push(act);
            }
        }
        let dirs = [(0x1u32 | 0x10000, Act::Up), (0x2 | 0x20000, Act::Down), (0x4 | 0x40000, Act::Left), (0x8 | 0x80000, Act::Right)];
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
            (Some(a), Some((hm, start, last))) if a == hm => {
                if now - start > Duration::from_millis(380) && now - last > Duration::from_millis(110) {
                    if let Some((_, act)) = dirs.iter().find(|(mk, _)| *mk == a) {
                        out.push(*act);
                    }
                    self.xi_held = Some((hm, start, now));
                }
            }
            _ => {}
        }
    }

    pub fn poll(&mut self, out: &mut Vec<Act>) {
        let Some(g) = self.gilrs.as_mut() else { return };
        while let Some(ev) = g.next_event() {
            if std::env::var_os("AURORA_LOG").is_some() {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crate::paths::data_dir().join("pad.log")) {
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
                    Button::South => out.push(Act::Accept),
                    Button::East => out.push(Act::Back),
                    Button::North => out.push(Act::Fav),
                    Button::West => out.push(Act::Menu),
                    Button::Select => out.push(Act::Search),
                    Button::LeftTrigger => out.push(Act::TabPrev),
                    Button::RightTrigger => out.push(Act::TabNext),
                    Button::LeftTrigger2 => out.push(Act::PageUp),
                    Button::RightTrigger2 => out.push(Act::PageDown),
                    Button::Start => out.push(Act::Settings),
                    _ => {}
                },
                EventType::ButtonReleased(b, _) => match b {
                    Button::DPadUp => self.dpad[0] = false,
                    Button::DPadDown => self.dpad[1] = false,
                    Button::DPadLeft => self.dpad[2] = false,
                    Button::DPadRight => self.dpad[3] = false,
                    _ => {}
                },
                EventType::AxisChanged(a, v, _) => match a {
                    Axis::LeftStickX => { self.stick[2] = v < -0.55; self.stick[3] = v > 0.55; }
                    Axis::LeftStickY => { self.stick[0] = v > 0.55; self.stick[1] = v < -0.55; }
                    Axis::DPadX => { self.dpad[2] = v < -0.5; self.dpad[3] = v > 0.5; }
                    Axis::DPadY => { self.dpad[0] = v > 0.5; self.dpad[1] = v < -0.5; }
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
                let interval = if held_for > Duration::from_millis(1400) { 45 } else { 95 };
                if held_for > Duration::from_millis(380) && now - last > Duration::from_millis(interval) {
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
