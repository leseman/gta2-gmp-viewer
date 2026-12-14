//! GTA2 `.STY` style-file loading for tile rendering.

use gta2_rs::sty::{StyFile, StyTile};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LoadedStyle {
    pub path: PathBuf,
    pub name: String,
    pub tiles: Vec<StyTile>,
    /// Tiles in the style's `SPEC` water group, if present.
    pub water_tiles: Vec<u16>,
}

impl LoadedStyle {
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path)
            .map_err(|error| format!("could not read style {}: {error}", path.display()))?;

        let (tiles, water_tiles) = if data.len() >= 4 && &data[0..4] == b"GBST" {
            let sty = StyFile::parse(&data)
                .map_err(|error| format!("could not parse style {}: {error}", path.display()))?;
            let palette_data = sty.extract_palette_data();
            let tiles = sty.parse_tiles(&palette_data).map_err(|error| {
                format!("could not decode tiles in {}: {error}", path.display())
            })?;
            let water_tiles = (0..gta2_rs::sty::TILE_COUNT as u16)
                .filter(|&tile| sty.tile_groups.is_water(tile))
                .collect();
            (tiles, water_tiles)
        } else if crate::gta1::g24::is_g24(&data) {
            // GTA1 .G24 style: paged 64×64 indexed tiles + paged CLUTs.
            let g24 = crate::gta1::g24::parse(&data).map_err(|error| {
                format!("could not parse G24 style {}: {error}", path.display())
            })?;
            let tiles = crate::gta1::g24::decode_tiles(&g24).map_err(|error| {
                format!("could not decode tiles in {}: {error}", path.display())
            })?;
            // Water detection for GTA1 is deferred; the overview falls back to
            // surface classification.
            (tiles, Vec::new())
        } else if crate::gta1::g24::is_gry(&data) {
            // GTA1 .GRY (8-bit) style: flat RGB palette + remap tables.
            let gry = crate::gta1::g24::parse_gry(&data).map_err(|error| {
                format!("could not parse GRY style {}: {error}", path.display())
            })?;
            let tiles = crate::gta1::g24::decode_gry_tiles(&gry).map_err(|error| {
                format!("could not decode tiles in {}: {error}", path.display())
            })?;
            (tiles, Vec::new())
        } else {
            let ps1 = crate::ps1_style::decode(&data)
                .map_err(|error| format!("could not parse style {}: {error}", path.display()))?;
            (ps1.tiles, ps1.water_tiles)
        };

        if tiles.is_empty() {
            return Err(format!("style {} has no tiles", path.display()));
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        Ok(Self {
            path: path.to_path_buf(),
            name,
            tiles,
            water_tiles,
        })
    }
}

/// Find the `styleNNN.g24` (preferred) or `styleNNN.gry` file for a GTA1
/// `.CMP` map, using the style number from the CMP header. Looks in the same
/// directory as the map. `.g24` is preferred because it has full 24-bit colour.
pub fn gta1_style_path(map_path: &Path, style_number: u8) -> Option<PathBuf> {
    let directory = map_path.parent()?;
    for ext in ["g24", "gry"] {
        let wanted = format!("style{style_number:03}.{ext}");
        let entries = std::fs::read_dir(directory).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path
                .file_name()
                .map(|name| name.to_string_lossy().eq_ignore_ascii_case(&wanted))
                .unwrap_or(false)
            {
                return Some(path);
            }
        }
    }
    None
}

/// Find a case-insensitive `.sty` sibling named after the map (`ste.gmp` ->
/// `ste.sty`, `wil.gmp` -> `wil.sty`, including `WIL.STY` on case-sensitive
/// filesystems).
pub fn matching_style_path(map_path: &Path) -> Option<PathBuf> {
    let directory = map_path.parent()?;
    let stem = map_path.file_stem()?.to_string_lossy();

    let entries = std::fs::read_dir(directory).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let extension_is_sty = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("sty"));
        let stem_matches = path
            .file_stem()
            .map(|name| name.to_string_lossy().eq_ignore_ascii_case(&stem))
            .unwrap_or(false);
        if extension_is_sty && stem_matches {
            return Some(path);
        }
    }

    let direct = map_path.with_extension("sty");
    if direct.is_file() {
        return Some(direct);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_released_styles_when_test_data_is_set() {
        let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
            return;
        };
        let root = PathBuf::from(root);
        for name in ["wil.sty", "ste.sty", "bil.sty"] {
            let path = root.join(name);
            if !path.exists() {
                continue;
            }
            let style = LoadedStyle::load(&path)
                .unwrap_or_else(|error| panic!("{name} should load: {error}"));
            assert_eq!(style.tiles.len(), 992, "{name}");
            assert!(style
                .tiles
                .iter()
                .any(|tile| tile.pixels.iter().any(|p| *p != 0)));
            if name == "bil.sty" {
                assert!(style.water_tiles.contains(&608), "{name}");
            }
        }
    }

    #[test]
    fn matching_style_name_is_case_insensitive() {
        let directory = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("gmp-viewer-style-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let map = directory.join("wil.gmp");
        let style = directory.join("WIL.STY");
        std::fs::write(&style, b"").unwrap();
        assert_eq!(matching_style_path(&map), Some(style.clone()));
        let _ = std::fs::remove_dir_all(directory);
    }
}
