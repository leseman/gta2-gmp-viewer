//! A standalone read-only viewer for GTA2 GMP map files.

mod app;
mod gta1;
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
mod settings;
mod style;
mod zones;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([760.0, 520.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("icon.png"))
                    .expect("embedded application icon must be a valid PNG"),
            ),
        ..Default::default()
    };

    eframe::run_native(
        "GTA2 GMP Viewer",
        options,
        Box::new(move |_cc| Ok(Box::new(app::App::new(initial_path)))),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_icon_is_valid_png() {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("icon.png"))
            .expect("embedded application icon");
        assert_eq!((icon.width, icon.height), (512, 512));
        assert_eq!(icon.rgba.len(), 512 * 512 * 4);
    }
}
