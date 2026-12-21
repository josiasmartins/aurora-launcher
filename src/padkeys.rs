//! Ponte controle -> teclado para o Mesen (NES).
//!
//! No PC do usuário o Mesen aceitava o teclado mas ignorava o controle, sem nenhum aviso (o Mesen não tem log de
//! entrada). O teclado é o caminho que funciona, então com o Mesen aberto e em primeiro plano o Aurora aperta as
//! teclas que o Mesen usa por padrão para o controle 1: setas, S = A, A = B, Q = Select, W = Start.

use std::collections::BTreeSet;

pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_A: u16 = 0x41;
pub const VK_Q: u16 = 0x51;
pub const VK_S: u16 = 0x53;
pub const VK_W: u16 = 0x57;

/// Zona morta do analógico (de 32767) para virar direção.
const STICK: i16 = 16000;

/// Teclas que devem estar apertadas para este estado do controle XInput (botões, analógico esquerdo X e Y).
/// Padrão do Mesen para o NES: A do console = botão B do controle (direita), B do console = botão A (baixo).
pub fn desired_keys(buttons: u16, lx: i16, ly: i16) -> BTreeSet<u16> {
    let mut k = BTreeSet::new();
    let mut when = |on: bool, vk: u16| {
        if on {
            k.insert(vk);
        }
    };
    when(buttons & 0x0001 != 0 || ly > STICK, VK_UP);
    when(buttons & 0x0002 != 0 || ly < -STICK, VK_DOWN);
    when(buttons & 0x0004 != 0 || lx < -STICK, VK_LEFT);
    when(buttons & 0x0008 != 0 || lx > STICK, VK_RIGHT);
    when(buttons & 0x0010 != 0, VK_W); // Start
    when(buttons & 0x0020 != 0, VK_Q); // Back = Select
    when(buttons & 0x2000 != 0, VK_S); // controle B -> A do NES
    when(buttons & 0x1000 != 0, VK_A); // controle A -> B do NES
    k
}

/// O que apertar e o que soltar para ir de `held` até `want`: (apertar, soltar).
pub fn diff(held: &BTreeSet<u16>, want: &BTreeSet<u16>) -> (Vec<u16>, Vec<u16>) {
    (
        want.difference(held).copied().collect(),
        held.difference(want).copied().collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[u16]) -> BTreeSet<u16> {
        v.iter().copied().collect()
    }

    #[test]
    fn dpad_and_buttons_become_the_mesen_default_keys() {
        assert_eq!(desired_keys(0, 0, 0), set(&[]));
        assert_eq!(desired_keys(0x0001, 0, 0), set(&[VK_UP]));
        assert_eq!(desired_keys(0x0002 | 0x0008, 0, 0), set(&[VK_DOWN, VK_RIGHT]));
        assert_eq!(desired_keys(0x0010, 0, 0), set(&[VK_W]), "Start");
        assert_eq!(desired_keys(0x0020, 0, 0), set(&[VK_Q]), "Select");
        assert_eq!(
            desired_keys(0x2000, 0, 0),
            set(&[VK_S]),
            "botão B do controle = A do NES"
        );
        assert_eq!(
            desired_keys(0x1000, 0, 0),
            set(&[VK_A]),
            "botão A do controle = B do NES"
        );
        // SELECT + START juntos (menu do Aurora) também chegam como Q + W: não atrapalha o jogo
        assert_eq!(desired_keys(0x0030, 0, 0), set(&[VK_W, VK_Q]));
    }

    #[test]
    fn the_left_stick_works_like_the_dpad_with_a_dead_zone() {
        assert_eq!(desired_keys(0, 0, 32000), set(&[VK_UP]));
        assert_eq!(desired_keys(0, -32000, 0), set(&[VK_LEFT]));
        assert_eq!(desired_keys(0, 32000, -32000), set(&[VK_RIGHT, VK_DOWN]));
        assert_eq!(
            desired_keys(0, 8000, -8000),
            set(&[]),
            "analógico solto/fraco não aperta nada"
        );
        // cruz e analógico na mesma direção: uma tecla só
        assert_eq!(desired_keys(0x0001, 0, 32000), set(&[VK_UP]));
    }

    #[test]
    fn only_the_changes_are_sent() {
        let (down, up) = diff(&set(&[VK_UP]), &set(&[VK_UP, VK_S]));
        assert_eq!((down, up), (vec![VK_S], vec![]));
        let (down, up) = diff(&set(&[VK_UP, VK_S]), &set(&[VK_S]));
        assert_eq!((down, up), (vec![], vec![VK_UP]));
        let (down, up) = diff(&set(&[VK_W]), &set(&[VK_W]));
        assert!(down.is_empty() && up.is_empty(), "nada mudou, nada a enviar");
    }
}
