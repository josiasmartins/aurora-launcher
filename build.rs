fn main() {
    #[cfg(windows)]
    {
        if std::path::Path::new("assets/icon.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "Aurora");
            res.set("FileDescription", "Aurora - Game Launcher");
            // Não falha o build se o compilador de recursos não estiver disponível.
            let _ = res.compile();
        }
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}
