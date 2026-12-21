use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    // AURORA_DATA permite rodar uma instância isolada (testes).
    let d = std::env::var_os("AURORA_DATA").map(PathBuf::from).unwrap_or_else(|| {
        directories::ProjectDirs::from("dev", "aurora", "Aurora")
            .map(|p| p.data_local_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    });
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn config_file() -> PathBuf {
    data_dir().join("config.toml")
}
pub fn library_file() -> PathBuf {
    data_dir().join("library.json")
}
pub fn covers_dir() -> PathBuf {
    let d = data_dir().join("covers");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn index_dir() -> PathBuf {
    let d = data_dir().join("index");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn cover_file(id: &str) -> PathBuf {
    covers_dir().join(format!("{id}.jpg"))
}

/// Log de diagnóstico (só com AURORA_LOG definido).
pub fn dbg(msg: &str) {
    if std::env::var_os("AURORA_LOG").is_some() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(data_dir().join("debug.log"))
        {
            let _ = writeln!(f, "{msg}");
        }
    }
}
