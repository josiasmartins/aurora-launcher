//! Mesen (NES): primeira abertura sem o assistente.
//! Sem um `settings.json` o Mesen abre um assistente de configuração (uma janela). O Aurora cria o arquivo antes, no
//! modo portátil (ao lado do `Mesen.exe`), sem a checagem automática de atualizações. Com `ConfigUpgrade` igual a 1
//! ("primeira execução") o próprio Mesen liga os padrões dele na hora: controle Xbox e as setas do teclado. Quem já
//! tem `settings.json` fica como está, exceto por uma opção: nos Mesen instalados pela Loja o Aurora liga
//! `AllowBackgroundInput`. Sem ela o Mesen ignora o controle (e o teclado) sempre que a janela dele não é a ativa.
use std::path::Path;

/// Versão do arquivo do Mesen 2 (campo `Version`); o Mesen atualiza sozinho ao salvar.
const CONFIG: &str = "{\n  \"Version\": \"2.1.1\",\n  \"ConfigUpgrade\": 1,\n  \"Preferences\": {\n    \"AutomaticallyCheckForUpdates\": false,\n    \"AllowBackgroundInput\": true\n  }\n}\n";

/// Liga `Preferences.AllowBackgroundInput` num `settings.json` já existente. `None` se já estava ligada ou se o
/// arquivo não é um JSON de objeto (nesse caso nada é mudado).
pub fn with_background_input(json: &str) -> Option<String> {
    // o Mesen grava o settings.json em UTF-8 com BOM, que o serde_json rejeita
    let mut v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let root = v.as_object_mut()?;
    let prefs = root
        .entry("Preferences")
        .or_insert_with(|| serde_json::Value::Object(Default::default()))
        .as_object_mut()?;
    if prefs.get("AllowBackgroundInput") == Some(&serde_json::Value::Bool(true)) {
        return None;
    }
    prefs.insert("AllowBackgroundInput".into(), serde_json::Value::Bool(true));
    serde_json::to_string_pretty(&v).ok()
}

/// Cria o `settings.json` ao lado do exe, se ainda não existe. Num Mesen instalado pela Loja, garante também a
/// entrada em segundo plano (o resto do arquivo não é tocado).
pub fn prepare(exe: &Path) {
    let Some(file) = exe.parent().map(|d| d.join("settings.json")) else {
        return;
    };
    if !file.exists() {
        let _ = std::fs::write(file, CONFIG);
    } else if crate::store::is_managed(exe) {
        if let Some(new) = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| with_background_input(&t))
        {
            let _ = std::fs::write(&file, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_settings_file_is_valid_json_with_the_first_run_marker() {
        let v: serde_json::Value = serde_json::from_str(CONFIG).unwrap();
        assert_eq!(v["ConfigUpgrade"], 1);
        assert_eq!(v["Preferences"]["AutomaticallyCheckForUpdates"], false);
        // sem isto o Mesen ignora o controle quando a janela dele não é a ativa
        assert_eq!(v["Preferences"]["AllowBackgroundInput"], true);
    }

    #[test]
    fn background_input_is_turned_on_without_losing_the_rest() {
        let o = with_background_input(
            "{\"Version\":\"2.1.1\",\"Nes\":{\"Port1\":{\"Type\":\"NesController\"}},\"Preferences\":{\"AllowBackgroundInput\":false,\"Theme\":\"Dark\"}}",
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&o).unwrap();
        assert_eq!(v["Preferences"]["AllowBackgroundInput"], true);
        assert_eq!(v["Preferences"]["Theme"], "Dark");
        assert_eq!(v["Nes"]["Port1"]["Type"], "NesController");
        // sem a seção Preferences ela é criada
        let v: serde_json::Value = serde_json::from_str(&with_background_input("{\"a\":1}").unwrap()).unwrap();
        assert_eq!(v["Preferences"]["AllowBackgroundInput"], true);
        assert_eq!(v["a"], 1);
        // o arquivo que o próprio Mesen grava começa com BOM (UTF-8): tem que funcionar igual
        let o = with_background_input("\u{feff}{\"Preferences\":{\"AllowBackgroundInput\":false}}").unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&o).unwrap()["Preferences"]["AllowBackgroundInput"],
            true
        );
        // já ligado, ou lixo: nada a fazer
        assert_eq!(
            with_background_input("{\"Preferences\":{\"AllowBackgroundInput\":true}}"),
            None
        );
        assert_eq!(with_background_input("não é json"), None);
        assert_eq!(with_background_input("[1,2]"), None);
    }

    #[test]
    fn an_existing_settings_file_is_never_replaced() {
        let t = std::env::temp_dir().join(format!("aurora-mesen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        let exe = t.join("Mesen.exe");
        prepare(&exe);
        assert_eq!(std::fs::read_to_string(t.join("settings.json")).unwrap(), CONFIG);
        std::fs::write(t.join("settings.json"), "{\"meu\":true}").unwrap();
        prepare(&exe);
        assert_eq!(
            std::fs::read_to_string(t.join("settings.json")).unwrap(),
            "{\"meu\":true}"
        );
        let _ = std::fs::remove_dir_all(&t);
    }
}
