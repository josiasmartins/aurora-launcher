#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod archives;
mod app_ext;
mod cloud;
mod sound;
mod stats;
mod store;
mod updates;
mod vita;
mod xenia;
mod firmware;
mod gfx;
mod mgba;
mod winutil;
mod config;
mod covers;
mod dolphin;
mod duck;
mod emulators;
mod input;
mod library;
mod paths;
mod pcsx2;
mod systems;
mod ui;
#[cfg(test)]
mod suite;

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let _ = std::fs::write(paths::data_dir().join("crash.log"), format!("{info}\n{}", std::backtrace::Backtrace::force_capture()));
    }));
    sound::init();
    let icon = image::load_from_memory(include_bytes!("../assets/icon256.png")).ok().map(|i| {
        let rgba = i.to_rgba8();
        egui::IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
    });
    let mut vp = egui::ViewportBuilder::default()
        .with_title("Aurora")
        .with_inner_size([1600.0, 900.0])
        .with_min_inner_size([960.0, 540.0]);
    if let Some(i) = icon {
        vp = vp.with_icon(std::sync::Arc::new(i));
    }
    let opts = eframe::NativeOptions { viewport: vp, vsync: true, ..Default::default() };
    eframe::run_native("Aurora", opts, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
