#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod archives;
mod azahar;
mod blastem;
mod bsnes;
mod cloud;
mod config;
mod controllers;
mod covers;
mod covers3d;
mod details;
mod dolphin;
mod duck;
mod emulators;
mod firmware;
mod gamemusic;
mod gfx;
mod input;
mod keyboard;
mod keys2d;
mod library;
mod mesen;
mod mgba;
mod music3ds;
mod padkeys;
mod paths;
mod pcsx2;
mod project64;
mod selfupdate;
mod sound;
mod stats;
mod store;
#[cfg(test)]
mod suite;
mod systems;
mod ui;
mod ultra;
mod updates;
mod vcredist;
mod vita;
mod winutil;
mod xenia;

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let _ = std::fs::write(
            paths::data_dir().join("crash.log"),
            format!("{info}\n{}", std::backtrace::Backtrace::force_capture()),
        );
    }));
    selfupdate::cleanup_old();
    sound::init();
    let icon = image::load_from_memory(include_bytes!("../assets/icon256.png"))
        .ok()
        .map(|i| {
            let rgba = i.to_rgba8();
            egui::IconData {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            }
        });
    let mut vp = egui::ViewportBuilder::default()
        .with_title("Aurora")
        .with_inner_size([1600.0, 900.0])
        .with_min_inner_size([960.0, 540.0])
        // já abre em tela cheia (pedir só depois da janela aberta pode ser ignorado)
        .with_fullscreen(config::Config::load().window_fullscreen);
    if let Some(i) = icon {
        vp = vp.with_icon(std::sync::Arc::new(i));
    }
    let opts = eframe::NativeOptions {
        viewport: vp,
        vsync: true,
        ..Default::default()
    };
    eframe::run_native("Aurora", opts, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
