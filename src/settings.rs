//! Persistent per-user viewer settings.
//!
//! Small key=value file next to the recent-maps file; currently only the
//! render mode is persisted so it survives application restarts.

use crate::render3d::RenderMode;
use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "settings.txt";

fn settings_file_path() -> Option<PathBuf> {
    Some(
        crate::recent::config_root()?
            .join(crate::recent::APP_DIRECTORY)
            .join(SETTINGS_FILE),
    )
}

pub fn load_render_mode() -> Option<RenderMode> {
    load_render_mode_from(&settings_file_path()?)
}

pub fn save_render_mode(mode: RenderMode) {
    if let Some(path) = settings_file_path() {
        let _ = save_render_mode_to(&path, mode);
    }
}

pub(crate) fn load_render_mode_from(path: &Path) -> Option<RenderMode> {
    let contents = std::fs::read_to_string(path).ok()?;
    for line in contents.lines() {
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "render_mode" {
                return RenderMode::from_str(value.trim());
            }
        }
    }
    None
}

pub(crate) fn save_render_mode_to(path: &Path, mode: RenderMode) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, format!("render_mode={}\n", mode.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_file(name: &str) -> PathBuf {
        let directory = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let unique = format!("gmp-viewer-settings-{}-{name}", std::process::id());
        let directory = directory.join(unique);
        let _ = std::fs::remove_dir_all(&directory);
        directory.join(SETTINGS_FILE)
    }

    #[test]
    fn render_mode_round_trips_through_the_settings_file() {
        let path = temporary_file("roundtrip");
        for mode in [
            RenderMode::Wireframe,
            RenderMode::Solid,
            RenderMode::Tiles,
            RenderMode::TopDown,
        ] {
            save_render_mode_to(&path, mode).expect("save settings");
            assert_eq!(load_render_mode_from(&path), Some(mode));
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_or_unknown_settings_fall_back_to_none() {
        let path = temporary_file("missing");
        assert_eq!(load_render_mode_from(&path), None);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "render_mode=banana\nother=1\n").unwrap();
        assert_eq!(load_render_mode_from(&path), None);
        std::fs::write(&path, "other=1\n").unwrap();
        assert_eq!(load_render_mode_from(&path), None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
