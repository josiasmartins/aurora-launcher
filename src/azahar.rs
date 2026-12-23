//! Azahar (3DS): de fábrica só o teclado está mapeado, então o controle não faz nada. O Azahar entende um mapeamento
//! SDL "para qualquer controle" (`api:controller` + `maptype:all`, sem GUID), que é o que ele mesmo grava no
//! "mapeamento automático" para controles Xbox: os botões seguem a posição no console (A do 3DS = botão da direita).
//! Só se mexe no que ainda é o padrão (`\default=true`): o que o usuário mapeou por conta própria fica como está.
use std::path::Path;

/// Botões do SDL (SDL_GameControllerButton): A 0, B 1, X 2, Y 3, Back 4, Start 6, LB 9, RB 10, cruz 11-14.
const WANTED: [(&str, &str); 16] = [
    ("button_a", "api:controller,button:1,engine:sdl,maptype:all"),
    ("button_b", "api:controller,button:0,engine:sdl,maptype:all"),
    ("button_x", "api:controller,button:3,engine:sdl,maptype:all"),
    ("button_y", "api:controller,button:2,engine:sdl,maptype:all"),
    ("button_up", "api:controller,button:11,engine:sdl,maptype:all"),
    ("button_down", "api:controller,button:12,engine:sdl,maptype:all"),
    ("button_left", "api:controller,button:13,engine:sdl,maptype:all"),
    ("button_right", "api:controller,button:14,engine:sdl,maptype:all"),
    ("button_l", "api:controller,button:9,engine:sdl,maptype:all"),
    ("button_r", "api:controller,button:10,engine:sdl,maptype:all"),
    ("button_start", "api:controller,button:6,engine:sdl,maptype:all"),
    ("button_select", "api:controller,button:4,engine:sdl,maptype:all"),
    (
        "button_zl",
        "api:controller,axis:4,direction:+,engine:sdl,maptype:all,threshold:0.5",
    ),
    (
        "button_zr",
        "api:controller,axis:5,direction:+,engine:sdl,maptype:all,threshold:0.5",
    ),
    ("circle_pad", "api:controller,axis_x:0,axis_y:1,engine:sdl,maptype:all"),
    ("c_stick", "api:controller,axis_x:2,axis_y:3,engine:sdl,maptype:all"),
];

/// Início e fim (exclusivo) das linhas da seção `[Controls]`, se ela existe.
/// Os mesmos botões no teclado (códigos de tecla do Qt).
fn keyboard_value(button: &str) -> String {
    const UP: u32 = 16777235;
    const DOWN: u32 = 16777237;
    const LEFT: u32 = 16777234;
    const RIGHT: u32 = 16777236;
    let key = |code: u32| format!("code:{code},engine:keyboard");
    // analógico feito de quatro teclas; dentro dele ':' vira "$0" e ',' vira "$1"
    let stick = |up: u32, down: u32, left: u32, right: u32| {
        let k = |c: u32| format!("code${}{c}$1engine$0keyboard", 0);
        format!(
            "down:{},engine:analog_from_button,left:{},right:{},up:{}",
            k(down),
            k(left),
            k(right),
            k(up)
        )
    };
    let ch = |c: char| key(c as u32);
    match button {
        "button_a" => ch('L'),
        "button_b" => ch('K'),
        "button_x" => ch('I'),
        "button_y" => ch('J'),
        "button_up" => ch('W'),
        "button_down" => ch('S'),
        "button_left" => ch('A'),
        "button_right" => ch('D'),
        "button_l" => ch('Q'),
        "button_r" => ch('E'),
        "button_zl" => ch('1'),
        "button_zr" => ch('3'),
        "button_start" => key(16777220),
        "button_select" => key(16777219),
        "circle_pad" => stick(UP, DOWN, LEFT, RIGHT),
        "c_stick" => stick('T' as u32, 'G' as u32, 'F' as u32, 'H' as u32),
        _ => String::new(),
    }
}

fn section(lines: &[String]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| l.trim() == "[Controls]")? + 1;
    let end = lines[start..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + i);
    Some((start, end))
}

fn value_of(lines: &[String], range: (usize, usize), key: &str) -> Option<String> {
    lines[range.0..range.1].iter().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

/// Troca ou acrescenta `key=value` na seção (o intervalo cresce junto).
fn set(lines: &mut Vec<String>, range: &mut (usize, usize), key: &str, value: &str) {
    let new = format!("{key}={value}");
    let hit = (range.0..range.1).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key));
    match hit {
        Some(i) => lines[i] = new,
        None => {
            lines.insert(range.1, new);
            range.1 += 1;
        }
    }
}

/// O `qt-config.ini` com o controle mapeado, ou `None` se não há o que mudar.
#[cfg(test)]
pub fn with_controller(text: &str) -> Option<String> {
    with_input(text, true)
}

/// `pad`: há um controle ligado. O Azahar aceita uma coisa só por botão, então o Aurora troca entre os dois
/// conforme o que está ligado, sem tocar no que o usuário mapeou.
pub fn with_input(text: &str, pad: bool) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if section(&lines).is_none() {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("[Controls]".into());
    }
    let mut range = section(&lines)?;
    // o perfil de entrada em uso (o Azahar numera a partir de 1); sem nenhum, cria o "Default"
    let current: usize = value_of(&lines, range, "profile")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if value_of(&lines, range, "profiles\\size").is_none() {
        set(&mut lines, &mut range, "profile", "0");
        set(&mut lines, &mut range, "profiles\\1\\name", "Default");
        set(&mut lines, &mut range, "profiles\\size", "1");
    }
    let prefix = format!("profiles\\{}\\", current + 1);
    // quem já mapeou um controle por conta própria (qualquer botão em SDL) não é mexido
    let pad_values = |v: &str| WANTED.iter().any(|(_, w)| *w == v);
    if lines[range.0..range.1].iter().any(|l| {
        l.split_once('=').is_some_and(|(k, v)| {
            k.trim().starts_with(&prefix) && v.contains("engine:sdl") && !pad_values(v.trim().trim_matches('"'))
        })
    }) {
        return None; // controle mapeado pelo usuário
    }
    let before = lines.clone();
    for (key, value) in WANTED {
        let full = format!("{prefix}{key}");
        let is_default = value_of(&lines, range, &format!("{full}\\default")).is_none_or(|v| v == "true");
        let keys = keyboard_value(key);
        let new = if pad { value.to_string() } else { keys.clone() };
        let current = value_of(&lines, range, &full);
        // troca o padrão de fábrica e o que o próprio Aurora escreveu; o resto é do usuário
        let ours = current.as_deref().is_some_and(|c| c == value || c == keys);
        if !is_default && !ours {
            continue;
        }
        set(&mut lines, &mut range, &format!("{full}\\default"), "false");
        set(&mut lines, &mut range, &full, &format!("\"{new}\""));
    }
    (lines != before || text.lines().count() != before.len()).then(|| lines.join("\n") + "\n")
}

/// Antes de abrir o Azahar: liga o controle.
pub fn prepare(exe: &Path, pad: bool) {
    let Some(file) = crate::gfx::config_path("azahar", exe) else {
        return;
    };
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    if let Some(new) = with_input(&old, pad) {
        if let Some(d) = file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // guarda a cópia do arquivo original, como as outras mudanças do Aurora no Azahar
        let bak = file.with_extension("ini.aurora.bak");
        if !old.is_empty() && !bak.exists() {
            let _ = std::fs::write(&bak, &old);
        }
        let _ = std::fs::write(&file, new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O trecho de verdade do `qt-config.ini` do Azahar com os padrões (só teclado), como no PC do usuário.
    const FACTORY: &str = "[Controls]\nuse_artic_base_controller\\default=true\nuse_artic_base_controller=false\n\
profile\\default=true\nprofile=0\nprofiles\\1\\name\\default=false\nprofiles\\1\\name=Default\n\
profiles\\1\\button_a\\default=true\nprofiles\\1\\button_a=\"code:65,engine:keyboard\"\n\
profiles\\1\\button_b\\default=true\nprofiles\\1\\button_b=\"code:83,engine:keyboard\"\n\
profiles\\1\\circle_pad\\default=true\nprofiles\\1\\circle_pad=\"engine:analog_from_button,up:code$016777235\"\n\
profiles\\1\\c_stick\\default=true\nprofiles\\1\\c_stick=\"engine:analog_from_button\"\n\
profiles\\size=1\n\n[Camera]\ncamera_inner_name=blank\n";

    fn line<'a>(t: &'a str, key: &str) -> Option<&'a str> {
        t.lines().find_map(|l| l.strip_prefix(&format!("{key}=")))
    }

    #[test]
    fn the_factory_keyboard_profile_gets_the_controller_mapped() {
        let new = with_controller(FACTORY).expect("tinha só teclado");
        assert_eq!(
            line(&new, "profiles\\1\\button_a"),
            Some("\"api:controller,button:1,engine:sdl,maptype:all\""),
            "A do 3DS = botão da direita (B do SDL)"
        );
        assert_eq!(
            line(&new, "profiles\\1\\button_b"),
            Some("\"api:controller,button:0,engine:sdl,maptype:all\"")
        );
        assert_eq!(
            line(&new, "profiles\\1\\button_a\\default"),
            Some("false"),
            "senão o Azahar ignora o valor"
        );
        assert!(line(&new, "profiles\\1\\circle_pad")
            .unwrap()
            .contains("axis_x:0,axis_y:1"));
        assert!(line(&new, "profiles\\1\\c_stick")
            .unwrap()
            .contains("axis_x:2,axis_y:3"));
        assert!(
            line(&new, "profiles\\1\\button_zl").unwrap().contains("axis:4"),
            "gatilho como eixo"
        );
        for (k, _) in WANTED {
            assert!(new.contains(&format!("profiles\\1\\{k}\\default=false")), "{k}");
            assert!(
                line(&new, &format!("profiles\\1\\{k}")).unwrap().contains("engine:sdl"),
                "{k}"
            );
        }
        // o resto do arquivo não muda de lugar
        assert!(new.contains("profiles\\size=1\n") && new.contains("[Camera]\ncamera_inner_name=blank"));
        assert_eq!(new.matches("[Controls]").count(), 1);
    }

    #[test]
    fn it_is_applied_once_and_never_overrides_what_the_user_mapped() {
        let new = with_controller(FACTORY).unwrap();
        assert!(with_controller(&new).is_none(), "segunda vez: nada a fazer");
        // o usuário já mapeou o controle dele (por GUID): nada é tocado
        let own = FACTORY.replace(
            "profiles\\1\\button_a\\default=true\nprofiles\\1\\button_a=\"code:65,engine:keyboard\"",
            "profiles\\1\\button_a\\default=false\nprofiles\\1\\button_a=\"button:0,engine:sdl,guid:0300,port:0\"",
        );
        assert!(with_controller(&own).is_none());
        // um botão que o usuário personalizou no teclado continua dele; os outros viram controle
        let custom = FACTORY.replace(
            "profiles\\1\\button_b\\default=true\nprofiles\\1\\button_b=\"code:83,engine:keyboard\"",
            "profiles\\1\\button_b\\default=false\nprofiles\\1\\button_b=\"code:90,engine:keyboard\"",
        );
        let out = with_controller(&custom).unwrap();
        assert_eq!(line(&out, "profiles\\1\\button_b"), Some("\"code:90,engine:keyboard\""));
        assert!(line(&out, "profiles\\1\\button_a").unwrap().contains("engine:sdl"));
    }

    #[test]
    fn without_a_pad_the_keyboard_is_mapped_and_the_pad_comes_back_later() {
        let pad = with_input(FACTORY, true).unwrap();
        let keys = with_input(&pad, false).expect("sem controle: teclado");
        assert_eq!(
            line(&keys, "profiles\\1\\button_a"),
            Some("\"code:76,engine:keyboard\"")
        );
        assert!(line(&keys, "profiles\\1\\circle_pad")
            .unwrap()
            .contains("up:code$016777235$1engine$0keyboard"));
        assert!(with_input(&keys, false).is_none());
        let back = with_input(&keys, true).expect("o controle voltou");
        assert!(line(&back, "profiles\\1\\button_a").unwrap().contains("engine:sdl"));
    }

    #[test]
    fn the_profile_in_use_is_the_one_that_changes() {
        let two = "[Controls]\nprofile=1\nprofiles\\1\\name=A\nprofiles\\2\\name=B\nprofiles\\size=2\n";
        let out = with_controller(two).unwrap();
        assert!(
            line(&out, "profiles\\2\\button_a").is_some(),
            "perfil 1 (índice) = profiles\\2"
        );
        assert!(line(&out, "profiles\\1\\button_a").is_none());
    }

    #[test]
    fn a_missing_file_or_section_gets_a_default_profile_with_the_controller() {
        for start in ["", "[UI]\nfoo=1\n"] {
            let out = with_controller(start).unwrap();
            assert!(out.contains("[Controls]") && out.contains("profiles\\size=1"), "{out}");
            assert_eq!(line(&out, "profiles\\1\\name"), Some("Default"));
            assert!(line(&out, "profiles\\1\\button_start").unwrap().contains("button:6"));
            assert!(out.starts_with(start.trim_end()) || start.is_empty());
            assert!(with_controller(&out).is_none());
        }
    }

    /// Arquivo real do usuário: `AURORA_REAL_AZAHAR_INI=caminho cargo test ... -- --ignored`.
    #[test]
    #[ignore]
    fn real_azahar_config_gets_the_controller() {
        let Some(p) = std::env::var_os("AURORA_REAL_AZAHAR_INI") else {
            return;
        };
        let text = std::fs::read_to_string(p).unwrap();
        // o arquivo real pode já ter sido ajustado (então não há o que mudar); senão só tem teclado
        let Some(new) = with_controller(&text) else {
            assert!(text.contains("engine:sdl"), "sem mudança e sem controle mapeado");
            println!("o arquivo real já tem o controle mapeado");
            return;
        };
        let (a, b) = (text.lines().count(), new.lines().count());
        println!("linhas: {a} -> {b}");
        for (k, _) in WANTED {
            assert!(new.contains(&format!("profiles\\1\\{k}\\default=false")), "{k}");
        }
        // fora da seção [Controls] nada muda
        let outside = |t: &str| {
            let mut inside = false;
            t.lines()
                .filter(|l| {
                    if l.starts_with('[') {
                        inside = l.trim() == "[Controls]";
                    }
                    !inside
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(outside(&text), outside(&new), "só a seção [Controls] mudou");
        assert!(with_controller(&new).is_none());
    }

    #[test]
    fn a_windows_file_with_crlf_line_endings_is_mapped_the_same() {
        let crlf = FACTORY.replace('\n', "\r\n");
        let new = with_controller(&crlf).expect("CRLF também");
        assert!(
            !new.contains('\r'),
            "o arquivo volta com quebras simples, que o Qt lê igual"
        );
        assert!(line(&new, "profiles\\1\\button_a").unwrap().contains("engine:sdl"));
        assert!(new.contains("[Camera]\ncamera_inner_name=blank"));
    }

    #[test]
    fn buttons_the_aurora_menu_uses_or_the_console_lacks_stay_on_the_keyboard() {
        // Home (Guide, que abre o menu do Aurora), Power, Debug e GPIO14 não entram na lista
        let keys: Vec<&str> = WANTED.iter().map(|(k, _)| *k).collect();
        for k in ["button_home", "button_power", "button_debug", "button_gpio14"] {
            assert!(!keys.contains(&k), "{k}");
        }
        let with_home = FACTORY.replace(
            "profiles\\size=1",
            "profiles\\1\\button_home\\default=true\nprofiles\\1\\button_home=\"code:66,engine:keyboard\"\nprofiles\\size=1",
        );
        let out = with_controller(&with_home).unwrap();
        assert_eq!(
            line(&out, "profiles\\1\\button_home"),
            Some("\"code:66,engine:keyboard\"")
        );
        assert_eq!(line(&out, "profiles\\1\\button_home\\default"), Some("true"));
    }

    #[test]
    fn every_mapped_button_uses_the_official_sdl_numbers() {
        // SDL_GameControllerButton: A0 B1 X2 Y3 Back4 Start6 LB9 RB10 cima11 baixo12 esquerda13 direita14
        let want = [
            ("button_a", "button:1"),
            ("button_b", "button:0"),
            ("button_x", "button:3"),
            ("button_y", "button:2"),
            ("button_select", "button:4"),
            ("button_start", "button:6"),
            ("button_l", "button:9"),
            ("button_r", "button:10"),
            ("button_up", "button:11"),
            ("button_down", "button:12"),
            ("button_left", "button:13"),
            ("button_right", "button:14"),
            ("button_zl", "axis:4"),
            ("button_zr", "axis:5"),
        ];
        for (key, frag) in want {
            let v = WANTED.iter().find(|(k, _)| *k == key).unwrap().1;
            assert!(v.contains(frag), "{key}: {v}");
            assert!(
                v.contains("api:controller") && v.contains("maptype:all"),
                "{key}: sem GUID, vale para qualquer controle"
            );
        }
    }
}
