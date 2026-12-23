//! O teclado padrão do Aurora, igual em todos os consoles: o mesmo desenho que o DuckStation e o PCSX2 trazem de
//! fábrica (`GetKeyboardGenericBindingMapping`, `input_manager.cpp`). Setas no direcional, I J K L nos quatro botões
//! (na mesma posição em que ficam no controle), Enter no Start e Backspace no Select.

/// Tecla de cada botão, pelo nome que ele tem no controle do PlayStation: (botão, DuckStation, PCSX2).
pub const PS: [(&str, &str, &str); 24] = [
    ("Up", "UpArrow", "Up"),
    ("Down", "DownArrow", "Down"),
    ("Left", "LeftArrow", "Left"),
    ("Right", "RightArrow", "Right"),
    ("Triangle", "I", "I"),
    ("Circle", "L", "L"),
    ("Cross", "K", "K"),
    ("Square", "J", "J"),
    ("Start", "Enter", "Return"),
    ("Select", "Backspace", "Backspace"),
    ("L1", "Q", "Q"),
    ("L2", "1", "1"),
    ("L3", "2", "2"),
    ("R1", "E", "E"),
    ("R2", "3", "3"),
    ("R3", "4", "4"),
    ("LUp", "W", "W"),
    ("LRight", "D", "D"),
    ("LDown", "S", "S"),
    ("LLeft", "A", "A"),
    ("RUp", "T", "T"),
    ("RRight", "H", "H"),
    ("RDown", "G", "G"),
    ("RLeft", "F", "F"),
];

/// Acrescenta na seção `[section]` de um ini (DuckStation e PCSX2 aceitam a mesma chave repetida: controle E teclado)
/// a tecla dos botões que ainda não têm nenhuma. Tecla que o usuário escolheu fica. Devolve true se mudou algo.
pub fn add_to_ini(lines: &mut Vec<String>, section: &str, keys: &[(&str, &str)]) -> bool {
    let head = format!("[{section}]");
    let start = match lines.iter().position(|l| l.trim() == head) {
        Some(i) => i + 1,
        None => {
            lines.push(head);
            lines.len()
        }
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |n| start + n);
    let has: Vec<String> = lines[start..end]
        .iter()
        .filter_map(|l| l.split_once('='))
        .filter(|(_, v)| v.trim().starts_with("Keyboard/"))
        .map(|(k, _)| k.trim().to_string())
        .collect();
    let new: Vec<String> = keys
        .iter()
        .filter(|(b, _)| !has.iter().any(|h| h == b))
        .map(|(b, k)| format!("{b} = Keyboard/{k}"))
        .collect();
    let changed = !new.is_empty();
    lines.splice(end..end, new);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_is_used_twice() {
        for column in [1usize, 2] {
            let mut keys: Vec<&str> = PS.iter().map(|k| if column == 1 { k.1 } else { k.2 }).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), PS.len());
        }
    }

    #[test]
    fn the_keyboard_is_added_next_to_the_pad_once_and_a_user_key_stays() {
        let mut l: Vec<String> = ["[Pad1]", "Cross = SDL-0/A", "Circle = Keyboard/X", "[GPU]", "x = 1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(add_to_ini(&mut l, "Pad1", &[("Cross", "K"), ("Circle", "L")]));
        assert_eq!(
            l,
            [
                "[Pad1]",
                "Cross = SDL-0/A",
                "Circle = Keyboard/X",
                "Cross = Keyboard/K",
                "[GPU]",
                "x = 1"
            ]
        );
        assert!(!add_to_ini(&mut l, "Pad1", &[("Cross", "K"), ("Circle", "L")]));
    }
}
