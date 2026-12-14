//! Opening, closing, recent-file, style, and export actions.

use super::*;

impl App {
    pub(super) fn load_path(&mut self, path: PathBuf) {
        self.path_input = path.to_string_lossy().into_owned();
        self.loaded_path = Some(path.clone());
        self.selected_cell = None;
        self.selected_face = None;
        self.error = None;
        self.status = Some(format!("Loading {}…", path.display()));

        match LoadedMap::load(&path) {
            Ok(loaded) => {
                let mesh_bounds = loaded.mesh.bounds;
                self.status = Some(format!("Loaded {}.", path.display()));
                self.loaded = Some(loaded);
                self.error = None;
                self.camera.fit(mesh_bounds);
                self.rebuild_rendered_mesh();
                self.overview_dirty = true;
                self.reset_animation_playback();
                self.remember_recent(path.clone());
                if self.style.is_none() {
                    self.try_load_matching_style(&path);
                }
                if self
                    .loaded
                    .as_ref()
                    .is_some_and(|loaded| loaded.gta1.is_some())
                {
                    let style_number = self
                        .loaded
                        .as_ref()
                        .and_then(|l| l.gta1.as_ref())
                        .map(|g| g.header().style)
                        .unwrap_or(0);
                    if self.style.is_some() {
                        self.status = Some(format!(
                            "Loaded {}. GTA1 CMP with style{style_number:03} tiles.",
                            path.display()
                        ));
                    } else {
                        self.status = Some(format!(
                            "Loaded {}. Place style{style_number:03}.g24 or .gry beside the map for tile textures.",
                            path.display()
                        ));
                    }
                }
            }
            Err(error) => {
                self.loaded = None;
                self.error = Some(error);
                self.status = None;
                self.loaded_path = Some(path);
                self.overview = MapOverview::default();
                self.overview_dirty = false;
            }
        }
    }

    pub(super) fn remember_recent(&mut self, path: PathBuf) {
        let path = match std::fs::canonicalize(&path) {
            Ok(path) => path,
            Err(_) => path,
        };
        self.recent_paths.retain(|old| *old != path);
        self.recent_paths.insert(0, path);
        self.recent_paths.truncate(crate::recent::RECENT_LIMIT);
        self.persist_recent();
    }

    fn persist_recent(&self) {
        if !cfg!(test) {
            crate::recent::save_recent(&self.recent_paths);
        }
    }

    pub(super) fn clear_recent(&mut self) {
        self.recent_paths.clear();
        self.persist_recent();
    }

    fn remember_style_recent(&mut self, path: PathBuf) {
        let path = match std::fs::canonicalize(&path) {
            Ok(path) => path,
            Err(_) => path,
        };
        self.recent_style_paths.retain(|old| *old != path);
        self.recent_style_paths.insert(0, path);
        self.recent_style_paths
            .truncate(crate::recent::RECENT_LIMIT);
        self.persist_recent_styles();
    }

    fn persist_recent_styles(&self) {
        if !cfg!(test) {
            crate::recent::save_recent_styles(&self.recent_style_paths);
        }
    }

    pub(super) fn clear_recent_styles(&mut self) {
        self.recent_style_paths.clear();
        self.persist_recent_styles();
    }

    pub(super) fn reload(&mut self) {
        if let Some(path) = self.loaded_path.clone() {
            self.load_path(path);
        } else if !self.path_input.trim().is_empty() {
            self.open_path_input();
        }
    }

    fn open_path_input(&mut self) {
        let path = PathBuf::from(self.path_input.trim());
        if path.as_os_str().is_empty() {
            self.error = Some("Enter a GMP file path or choose a file.".to_string());
            self.status = None;
            return;
        }
        self.load_path(path);
    }

    pub(super) fn export_mesh(&mut self, format: crate::mesh_export::ExportFormat) {
        if self.loaded.is_none() {
            return;
        }

        // Export the same accurate, currently filtered mesh shown in the viewer.
        self.sync_mesh_with_camera();
        if self.rendered_mesh_dirty {
            self.rebuild_rendered_mesh();
        }
        let mesh = self.rendered_mesh.clone();

        let source_path = self.loaded_path.clone();
        let source_stem = source_path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mesh".to_string());
        let source_directory = source_path
            .as_ref()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf);

        let mut dialog = rfd::FileDialog::new()
            .set_title(format.title())
            .add_filter(format.filter_name(), &[format.extension()])
            .set_file_name(format!("{source_stem}.{}", format.extension()));
        if let Some(directory) = source_directory {
            dialog = dialog.set_directory(directory);
        }

        let Some(mut output_path) = dialog.save_file() else {
            return;
        };
        ensure_extension(&mut output_path, format.extension());

        let result = match format {
            crate::mesh_export::ExportFormat::Obj => {
                crate::mesh_export::export_obj(&mesh, &output_path)
            }
            crate::mesh_export::ExportFormat::Gltf => {
                crate::mesh_export::export_gltf(&mesh, &output_path)
            }
        };
        match result {
            Ok(()) => {
                self.error = None;
                self.status = Some(format!("Exported {}.", output_path.display()));
            }
            Err(error) => {
                self.error = Some(format!(
                    "could not export {}: {error}",
                    output_path.display()
                ));
                self.status = None;
            }
        }
    }

    pub(super) fn browse_for_style(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open a style file")
            .add_filter(
                "Supported styles",
                &["sty", "STY", "g24", "G24", "gry", "GRY"],
            )
            .add_filter("GTA2 Style", &["sty", "STY"])
            .add_filter("GTA1 G24 Style (24-bit)", &["g24", "G24"])
            .add_filter("GTA1 GRY Style (8-bit)", &["gry", "GRY"])
            .add_filter("All files", &["*"]);
        let current_directory = self
            .style
            .as_ref()
            .and_then(|style| style.path.parent())
            .map(Path::to_path_buf)
            .or_else(|| {
                self.loaded_path
                    .as_ref()
                    .and_then(|path| path.parent())
                    .map(Path::to_path_buf)
            });
        if let Some(directory) = current_directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(path) = dialog.pick_file() {
            self.load_style_path(path);
        }
    }

    pub(super) fn load_style_path(&mut self, path: PathBuf) {
        match crate::style::LoadedStyle::load(&path) {
            Ok(style) => {
                self.remember_style_recent(path.clone());
                self.style = Some(style);
                self.style_texture = None;
                self.overview_dirty = true;
                self.style_error = None;
            }
            Err(error) => {
                self.style_error = Some(error.clone());
                self.status = None;
            }
        }
    }

    fn try_load_matching_style(&mut self, map_path: &Path) {
        // GTA1 CMP maps use styleNNN.g24 (or .gry) based on the CMP header's style number.
        if let Some(loaded) = &self.loaded {
            if let Some(gta1) = &loaded.gta1 {
                let style_number = gta1.header().style;
                if let Some(style_path) = crate::style::gta1_style_path(map_path, style_number) {
                    self.load_style_path(style_path);
                    return;
                }
            }
        }
        if let Some(style_path) = crate::style::matching_style_path(map_path) {
            self.load_style_path(style_path);
        }
    }

    pub(super) fn browse_for_file(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open a GTA2 GMP or GTA1 CMP map")
            .add_filter("Supported maps", &["gmp", "GMP", "cmp", "CMP"])
            .add_filter("GTA2 GMP maps", &["gmp", "GMP"])
            .add_filter("GTA1 CMP maps", &["cmp", "CMP"])
            .add_filter("All files", &["*"]);
        let current_directory = self
            .loaded_path
            .as_ref()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf);
        if let Some(directory) = current_directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(path) = dialog.pick_file() {
            self.load_path(path);
        }
    }

    pub(super) fn close_map(&mut self) {
        self.loaded = None;
        self.loaded_path = None;
        self.rendered_mesh = Mesh3D::default();
        self.rendered_mesh_dirty = false;
        self.animation_tiles = gta2_rs::tile_anim::TileAnimations::default();
        self.animation_accumulator = 0.0;
        self.last_animation_time = None;
        self.overview = MapOverview::default();
        self.overview_dirty = false;
        self.error = None;
        self.status =
            Some("Choose a GTA2 .GMP or GTA1 .CMP map; no game data is bundled.".to_string());
        self.path_input.clear();
        self.selected_cell = None;
        self.selected_face = None;
        self.camera = OrbitCamera::default();
        self.show_map_info = false;
        self.show_map_dimensions = false;
        self.show_go_to = false;
    }
}
