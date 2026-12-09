//! A standalone read-only viewer for GTA2 GMP map files.

mod app;
mod inventory;
mod mesh;
mod mesh_export;
#[cfg(target_os = "macos")]
mod native_menu;
mod overview;
mod ps1;
mod ps1_style;
mod recent;
mod render3d;
mod style;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "GTA2 GMP Viewer",
        options,
        Box::new(move |_cc| Ok(Box::new(app::App::new(initial_path)))),
    )
}
