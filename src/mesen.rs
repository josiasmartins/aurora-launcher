//! Mesen (NES): primeira abertura sem o assistente.
//! Sem um `settings.json` o Mesen abre um assistente de configuração (uma janela). O Aurora cria o arquivo antes, no
//! modo portátil (ao lado do `Mesen.exe`), sem a checagem automática de atualizações. Com `ConfigUpgrade` igual a 1
//! ("primeira execução") o próprio Mesen liga os padrões dele na hora: controle Xbox e as setas do teclado. Quem já
//! tem `settings.json` fica como está.
use std::path::Path;

/// Versão do arquivo do Mesen 2 (campo `Version`); o Mesen atualiza sozinho ao salvar.
const CONFIG: &str = "{\n  \"Version\": \"2.1.1\",\n  \"ConfigUpgrade\": 1,\n  \"Preferences\": {\n    \"AutomaticallyCheckForUpdates\": false\n  }\n}\n";

/// Cria o `settings.json` ao lado do exe, se ainda não existe.
pub fn prepare(exe: &Path) {
    let Some(file) = exe.parent().map(|d| d.join("settings.json")) else {
        return;
    };
    if !file.exists() {
        let _ = std::fs::write(file, CONFIG);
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
