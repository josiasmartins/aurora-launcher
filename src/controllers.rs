//! Lista unificada dos controles ligados: Xbox (XInput) e qualquer outro tipo SDL/HID (PlayStation, Switch Pro,
//! genéricos…), até `MAX` ao mesmo tempo. A posição na lista é a vaga do jogador (Jogador 1 … Jogador 8).
use gilrs::Gilrs;

/// Quantos controles o Aurora aceita ao mesmo tempo.
pub const MAX: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Xbox,
    Sdl,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controller {
    pub kind: Kind,
    pub name: String,
}

impl Controller {
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            Kind::Xbox => "Xbox",
            Kind::Sdl => "SDL",
        }
    }
}

/// O gilrs também lista os controles Xbox; esses já vêm do XInput e não contam de novo.
fn is_xbox_name(n: &str) -> bool {
    let l = n.to_lowercase();
    l.contains("xbox") || l.contains("xinput")
}

/// Junta os controles Xbox ligados (XInput) com os demais vistos pelo gilrs. Passa de `MAX`? O excedente é ignorado.
pub fn merge(xinput: [bool; 4], others: &[String]) -> Vec<Controller> {
    let mut v: Vec<Controller> = xinput
        .iter()
        .filter(|c| **c)
        .map(|_| Controller {
            kind: Kind::Xbox,
            name: "Controle Xbox".into(),
        })
        .collect();
    for n in others.iter().filter(|n| !is_xbox_name(n)) {
        v.push(Controller {
            kind: Kind::Sdl,
            name: n.clone(),
        });
    }
    v.truncate(MAX);
    v
}

/// Só para testes: `AURORA_PADS="xbox,sdl:DualSense,sdl:Switch Pro"` finge esses controles ligados.
pub fn fake_from(spec: &str) -> Vec<Controller> {
    let mut v: Vec<Controller> = spec
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| match s.strip_prefix("sdl:") {
            Some(n) => Controller {
                kind: Kind::Sdl,
                name: n.to_string(),
            },
            None => Controller {
                kind: Kind::Xbox,
                name: "Controle Xbox".into(),
            },
        })
        .collect();
    v.truncate(MAX);
    v
}

/// Os controles ligados agora.
pub fn detect(gilrs: Option<&Gilrs>) -> Vec<Controller> {
    if let Ok(spec) = std::env::var("AURORA_PADS") {
        return fake_from(&spec);
    }
    let mut x = [false; 4];
    crate::winutil::xinput_poll(&mut x, true);
    let others: Vec<String> = gilrs
        .map(|g| {
            g.gamepads()
                .filter(|(_, p)| p.is_connected())
                .map(|(_, p)| p.name().to_string())
                .collect()
        })
        .unwrap_or_default();
    merge(x, &others)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[Controller]) -> Vec<(Kind, &str)> {
        v.iter().map(|c| (c.kind, c.name.as_str())).collect()
    }

    #[test]
    fn xbox_pads_come_first_and_sdl_pads_follow() {
        let v = merge([true, false, true, false], &["Wireless Controller".into()]);
        assert_eq!(
            names(&v),
            [
                (Kind::Xbox, "Controle Xbox"),
                (Kind::Xbox, "Controle Xbox"),
                (Kind::Sdl, "Wireless Controller")
            ]
        );
    }

    #[test]
    fn an_xbox_pad_that_gilrs_also_lists_is_not_counted_twice() {
        let v = merge(
            [true, false, false, false],
            &["Xbox 360 Controller".into(), "XInput Gamepad".into()],
        );
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn never_more_than_eight_controllers() {
        let many: Vec<String> = (0..12).map(|i| format!("Pad {i}")).collect();
        assert_eq!(merge([true; 4], &many).len(), MAX);
        assert_eq!(fake_from(&"xbox,".repeat(12)).len(), MAX);
    }

    #[test]
    fn the_test_hook_understands_xbox_and_sdl() {
        let v = fake_from("xbox, sdl:DualSense ,sdl:Switch Pro");
        assert_eq!(
            names(&v),
            [
                (Kind::Xbox, "Controle Xbox"),
                (Kind::Sdl, "DualSense"),
                (Kind::Sdl, "Switch Pro")
            ]
        );
        assert!(fake_from("").is_empty());
    }
}
