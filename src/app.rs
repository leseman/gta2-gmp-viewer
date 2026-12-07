//! Application state and egui scaffold.

use crate::inventory::{inspect_container, GmpInventory, MapSummary};
use crate::mesh::{extract_mesh_with_projection, Gta2Projection, Mesh3D};
use crate::render3d::{render_mesh, OrbitCamera};
use eframe::egui;
use gta2_rs::map::{face_flat, GmpMap};
use std::path::{Path, PathBuf};

/// A successfully read and parsed GMP file.
pub struct LoadedMap {
    pub path: PathBuf,
    pub inventory: GmpInventory,
    pub summary: MapSummary,
    /// Original map retained for later accurate slope extraction.
    #[allow(dead_code)]
    pub map: GmpMap,
    /// Cached renderer-independent mesh; not rebuilt every egui frame.
    pub mesh: Mesh3D,
    /// Camera x/y used for GTA2 `flat`-face culling in `mesh`.
    mesh_flat_camera: [f32; 2],
}

impl LoadedMap {
    fn load(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        Self::from_bytes(path.to_path_buf(), &data)
    }

    fn from_bytes(path: PathBuf, data: &[u8]) -> Result<Self, String> {
        let inventory = inspect_container(data)
            .map_err(|error| format!("could not inspect {}: {error}", path.display()))?;
        let map = gta2_rs::map::parse_gmp(data)
            .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
        let summary = MapSummary::from_map(&map);
        let mesh = extract_mesh_with_projection(&map, Gta2Projection::default());

        Ok(Self {
            path,
            inventory,
            summary,
            map,
            mesh,
            mesh_flat_camera: [0.0, 0.0],
        })
    }
}

pub struct App {
    path_input: String,
    loaded_path: Option<PathBuf>,
    loaded: Option<LoadedMap>,
    error: Option<String>,
    status: Option<String>,
    camera: OrbitCamera,
}

impl App {
    pub fn new(initial_path: Option<PathBuf>) -> Self {
        let mut app = Self {
            path_input: String::new(),
            loaded_path: None,
            loaded: None,
            error: None,
            status: Some("Choose a GTA2 .GMP map; no game data is bundled.".to_string()),
            camera: OrbitCamera::default(),
        };
        if let Some(path) = initial_path {
            app.load_path(path);
        }
        app
    }

    pub fn load_path(&mut self, path: PathBuf) {
        self.path_input = path.to_string_lossy().into_owned();
        self.loaded_path = Some(path.clone());
        self.error = None;
        self.status = Some(format!("Loading {}…", path.display()));

        match LoadedMap::load(&path) {
            Ok(loaded) => {
                let triangles = loaded.mesh.triangle_count();
                let skipped = loaded.mesh.skipped_cells;
                let mesh_bounds = loaded.mesh.bounds;
                self.status = Some(format!(
                    "Loaded {}. {triangles} triangle(s); {skipped} unresolved cell(s).",
                    path.display()
                ));
                self.loaded = Some(loaded);
                self.error = None;
                self.camera.fit(mesh_bounds);
            }
            Err(error) => {
                self.loaded = None;
                self.error = Some(error);
                self.status = None;
                self.loaded_path = Some(path);
            }
        }
    }

    fn reload(&mut self) {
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

    fn browse_for_file(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open a GTA2 GMP map")
            .add_filter("GTA2 GMP maps", &["gmp", "GMP"])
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

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("GTA2 GMP Viewer");
            ui.separator();
            if ui.button("Open GMP…").clicked() {
                self.browse_for_file();
            }
            if ui
                .add_enabled(
                    self.loaded_path.is_some() || !self.path_input.trim().is_empty(),
                    egui::Button::new("Reload"),
                )
                .clicked()
            {
                self.reload();
            }
        });
    }

    fn map_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Map");
        ui.add_space(4.0);

        let mut open = false;
        ui.horizontal(|ui| {
            ui.label("File");
            if ui.button("Browse…").clicked() {
                self.browse_for_file();
            }
        });
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.path_input)
                .hint_text("path/to/map.gmp")
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            open = true;
        }
        if ui.button("Open path").clicked() {
            open = true;
        }
        if open {
            self.open_path_input();
        }

        ui.separator();
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        } else if let Some(status) = &self.status {
            ui.small(status);
        }

        let Some(loaded) = &self.loaded else {
            ui.add_space(12.0);
            ui.label("No map loaded.");
            ui.small("CMAP legacy maps and DMAP maps are read through GTA2-RE.");
            return;
        };

        ui.add_space(12.0);
        ui.heading("Container");
        stat_row(ui, "File", file_name(&loaded.path));
        stat_row(ui, "Path", loaded.path.display().to_string());
        stat_row(ui, "Version", loaded.inventory.version_code.to_string());
        stat_row(
            ui,
            "File size",
            format!("{} bytes", loaded.inventory.file_len),
        );
        stat_row(
            ui,
            "Compression",
            if loaded.inventory.has_dmap() {
                "DMAP (preferred)".to_string()
            } else if loaded.inventory.has_cmap() {
                "CMAP (legacy)".to_string()
            } else {
                "neither CMAP nor DMAP".to_string()
            },
        );
        stat_row(ui, "Chunks", loaded.inventory.chunks.len().to_string());

        ui.add_space(12.0);
        ui.heading("Blocks");
        let summary = &loaded.summary;
        stat_row(ui, "Distinct blocks", summary.num_blocks.to_string());
        stat_row(
            ui,
            "Referenced blocks",
            summary.referenced_blocks.to_string(),
        );
        stat_row(ui, "Occupied cells", summary.occupied_cells.to_string());
        stat_row(ui, "Occupied columns", summary.occupied_columns.to_string());
        stat_row(
            ui,
            "Z range",
            match (summary.min_z, summary.max_z) {
                (Some(min), Some(max)) => format!("{min}…{max}"),
                _ => "empty".to_string(),
            },
        );
        stat_row(
            ui,
            "Drawn face words",
            format!(
                "L {}  R {}  N {}  S {}  lid {}",
                summary.nonzero_tile_face_words[0],
                summary.nonzero_tile_face_words[1],
                summary.nonzero_tile_face_words[2],
                summary.nonzero_tile_face_words[3],
                summary.nonzero_tile_face_words[4]
            ),
        );

        ui.add_space(12.0);
        ui.heading("Other chunks");
        stat_row(ui, "Zones", summary.zones.to_string());
        stat_row(ui, "Map objects", summary.map_objects.to_string());
        stat_row(ui, "Lights", summary.lights.to_string());
        stat_row(ui, "Tile animations", summary.tile_animations.to_string());

        ui.add_space(12.0);
        ui.heading("Slope indexes");
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .id_salt("slopes")
            .show(ui, |ui| {
                if summary.slope_index_counts.is_empty() {
                    ui.small("No referenced blocks.");
                }
                for (&slope, &count) in &summary.slope_index_counts {
                    stat_row(ui, &format!("Slope {slope}"), count.to_string());
                }
            });

        ui.add_space(12.0);
        ui.heading("Chunk inventory");
        egui::ScrollArea::vertical()
            .max_height(240.0)
            .id_salt("chunks")
            .show(ui, |ui| {
                for chunk in &loaded.inventory.chunks {
                    let label = format!(
                        "{}  {} byte(s)  @ {}",
                        chunk.name(),
                        chunk.size,
                        chunk.offset
                    );
                    ui.small(label);
                }
            });
    }

    /// Rebuild only maps that need GTA2 `flat` culling, and only when the
    /// camera x/y inputs changed. Orbiting in place keeps the cached mesh.
    fn sync_mesh_with_camera(&mut self) {
        let flat_camera = [self.camera.target[0], self.camera.target[1]];
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        let has_flat = map_has_flat_faces(&loaded.map);
        let has_diagonal = map_has_diagonal_walls(&loaded.map);
        if !has_flat && !has_diagonal {
            return;
        }
        // Diagonal inclusion is projected-angle dependent; rebuild diagonal
        // maps when the rendering camera changes. Ordinary `flat` maps only
        // need rebuilding when GTA2's camera x/y inputs change.
        if !has_diagonal && loaded.mesh_flat_camera == flat_camera {
            return;
        }
        let projection = Gta2Projection {
            cam_x: flat_camera[0],
            cam_y: flat_camera[1],
            cam_z: self.camera.target[2],
            screen_scale: 1.0,
            center_x: 0.0,
            center_y: 0.0,
        };
        loaded.mesh = extract_mesh_with_projection(&loaded.map, projection);
        loaded.mesh_flat_camera = flat_camera;
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Mesh");
                if let Some(loaded) = &self.loaded {
                    let stats = loaded.mesh.stats();
                    let bounds = loaded.mesh.bounds;
                    let skipped = loaded.mesh.skipped_cells;
                    ui.separator();
                    ui.small(format!(
                        "{} triangles · {} vertices · {} edges · {skipped} unresolved cell(s)",
                        stats.triangles, stats.vertices, stats.edges
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Reset").clicked() {
                            self.camera.reset();
                            self.camera.fit(bounds);
                        }
                        if ui.button("Fit").clicked() {
                            self.camera.fit(bounds);
                        }
                        // Right-to-left layout: insert in reverse visual order.
                        if ui.button("+").on_hover_text("Zoom in").clicked() {
                            self.camera.zoom_in();
                        }
                        if ui.button("-").on_hover_text("Zoom out").clicked() {
                            self.camera.zoom_out();
                        }
                    });
                }
            });
            ui.separator();

            self.sync_mesh_with_camera();
            if let Some(loaded) = &self.loaded {
                let mesh = &loaded.mesh;
                render_mesh(ui, mesh, &mut self.camera);
            } else if let Some(error) = &self.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label("Open a GMP file to inspect its map.");
                    ui.small("Drag a .GMP map onto this window or use Open GMP…");
                });
            }
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dropped = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .first()
                .map(|file| file.path().to_path_buf())
        });
        if let Some(path) = dropped {
            self.load_path(path);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));

        egui::Panel::left("map-panel")
            .resizable(true)
            .default_size(360.0)
            .min_size(280.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.map_panel(ui));
            });

        self.viewport(ui);
    }
}

fn map_has_diagonal_walls(map: &GmpMap) -> bool {
    map.blocks
        .iter()
        .any(|block| (45..=48).contains(&(block.slope_type >> 2)))
}

fn map_has_flat_faces(map: &GmpMap) -> bool {
    map.blocks.iter().any(|block| {
        face_flat(block.left)
            || face_flat(block.right)
            || face_flat(block.top)
            || face_flat(block.bottom)
    })
}

fn stat_row(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(value.into());
        });
    });
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests;
