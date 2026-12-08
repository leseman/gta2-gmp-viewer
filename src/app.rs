//! Application state and egui scaffold.

use crate::inventory::{inspect_container, GmpInventory, MapSummary};
use crate::mesh::{
    extract_mesh_with_projection, extract_mesh_with_projection_filtered, Bounds3, Gta2Projection,
    Mesh3D, MeshFilter,
};
use crate::render3d::{render_mesh_with_mode_and_selection_and_style, OrbitCamera, RenderMode};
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
    /// `RGEN` routefinding metadata from PC GTA2 or PlayStation maps.
    pub rgen: Option<crate::ps1::Rgen>,
    /// `PSXM` PC-to-PlayStation tile mapping table.
    pub psxm: Option<crate::ps1::Psxm>,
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
        let mut rgen = None;
        let mut psxm = None;
        let (inventory, map) = if data.len() >= 4 && &data[0..4] == b"GBMP" {
            let inventory = inspect_container(data)
                .map_err(|error| format!("could not inspect {}: {error}", path.display()))?;
            let map = gta2_rs::map::parse_gmp(data)
                .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
            if let Some(payload) = inventory_chunk_payload(data, &inventory, b"RGEN") {
                rgen = Some(crate::ps1::parse_rgen(payload).map_err(|error| {
                    format!("could not parse RGEN {}: {error}", path.display())
                })?);
            }
            if let Some(payload) = inventory_chunk_payload(data, &inventory, b"PSXM") {
                psxm = Some(crate::ps1::parse_psxm(payload).map_err(|error| {
                    format!("could not parse PSXM {}: {error}", path.display())
                })?);
            }
            (inventory, map)
        } else if crate::ps1::is_psx_gmp(data) {
            let details = crate::ps1::parse_psx_gmp_with_metadata(data)
                .map_err(|error| format!("could not parse PS1 {}: {error}", path.display()))?;
            let inventory = GmpInventory {
                file_type: *b"CMAP",
                version_code: 0,
                chunks: details.chunks,
                file_len: data.len(),
            };
            rgen = details.rgen;
            psxm = details.psxm;
            (inventory, details.map)
        } else {
            return Err(format!(
                "could not inspect {}: not a valid PC GBMP or PlayStation CMAP GMP file",
                path.display()
            ));
        };
        let summary = MapSummary::from_map(&map);
        let mesh = extract_mesh_with_projection(&map, Gta2Projection::default());

        Ok(Self {
            path,
            inventory,
            summary,
            map,
            mesh,
            rgen,
            psxm,
            mesh_flat_camera: [0.0, 0.0],
        })
    }
}

fn startup_path(initial_path: Option<PathBuf>, recent_paths: &[PathBuf]) -> Option<PathBuf> {
    if initial_path.is_some() {
        return initial_path;
    }
    recent_paths.first().cloned()
}

fn inventory_chunk_payload<'a>(
    data: &'a [u8],
    inventory: &GmpInventory,
    name: &[u8; 4],
) -> Option<&'a [u8]> {
    let chunk = inventory
        .chunks
        .iter()
        .find(|chunk| &chunk.chunk_type == name)?;
    let end = chunk.payload_offset.checked_add(chunk.size as usize)?;
    data.get(chunk.payload_offset..end)
}

pub struct App {
    path_input: String,
    loaded_path: Option<PathBuf>,
    loaded: Option<LoadedMap>,
    error: Option<String>,
    status: Option<String>,
    camera: OrbitCamera,
    render_mode: RenderMode,
    filter: MeshFilter,
    rendered_mesh: Mesh3D,
    rendered_mesh_dirty: bool,
    style: Option<crate::style::LoadedStyle>,
    style_texture: Option<egui::TextureHandle>,
    style_error: Option<String>,
    recent_paths: Vec<PathBuf>,
    selected_cell: Option<[i32; 3]>,
    show_map_info: bool,
    show_map_dimensions: bool,
    show_go_to: bool,
    show_controls: bool,
    go_to_input: [i32; 3],
    #[cfg(target_os = "macos")]
    native_menu: Option<crate::native_menu::NativeMenu>,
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
            render_mode: RenderMode::Wireframe,
            filter: MeshFilter::default(),
            rendered_mesh: Mesh3D::default(),
            rendered_mesh_dirty: false,
            style: None,
            style_texture: None,
            style_error: None,
            recent_paths: if cfg!(test) {
                Vec::new()
            } else {
                crate::recent::load_recent()
            },
            selected_cell: None,
            show_map_info: false,
            show_map_dimensions: false,
            show_go_to: false,
            show_controls: false,
            go_to_input: [0, 0, 0],
            #[cfg(target_os = "macos")]
            native_menu: None,
        };
        #[cfg(target_os = "macos")]
        if !cfg!(test) {
            match crate::native_menu::NativeMenu::install() {
                Ok(menu) => app.native_menu = Some(menu),
                Err(error) => app.error = Some(format!("could not create native menu: {error}")),
            }
        }
        if let Some(path) = startup_path(initial_path, &app.recent_paths) {
            app.load_path(path);
        }
        app
    }

    pub fn load_path(&mut self, path: PathBuf) {
        self.path_input = path.to_string_lossy().into_owned();
        self.loaded_path = Some(path.clone());
        self.selected_cell = None;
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
                self.remember_recent(path.clone());
                if self.style.is_none() {
                    self.try_load_matching_style(&path);
                }
            }
            Err(error) => {
                self.loaded = None;
                self.error = Some(error);
                self.status = None;
                self.loaded_path = Some(path);
            }
        }
    }

    fn remember_recent(&mut self, path: PathBuf) {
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

    fn clear_recent(&mut self) {
        self.recent_paths.clear();
        self.persist_recent();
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

    fn export_mesh(&mut self, format: crate::mesh_export::ExportFormat) {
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

    fn browse_for_style(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Open a GTA2 Style file")
            .add_filter("GTA2 Style", &["sty", "STY"])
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

    fn load_style_path(&mut self, path: PathBuf) {
        match crate::style::LoadedStyle::load(&path) {
            Ok(style) => {
                self.style = Some(style);
                self.style_texture = None;
                self.style_error = None;
                self.status = Some(format!("Loaded style {}.", path.display()));
            }
            Err(error) => {
                self.style_error = Some(error.clone());
                self.status = None;
            }
        }
    }

    fn try_load_matching_style(&mut self, map_path: &Path) {
        if let Some(style_path) = crate::style::matching_style_path(map_path) {
            self.load_style_path(style_path);
        }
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

    #[cfg(not(target_os = "macos"))]
    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.heading("GTA2 GMP Viewer");
            ui.separator();

            ui.menu_button("File", |ui| {
                if ui.button("Open map…").clicked() {
                    self.browse_for_file();
                    ui.close();
                }
                if ui.button("Open Style…").clicked() {
                    self.browse_for_style();
                    ui.close();
                }
                ui.menu_button("Open recent", |ui| {
                    if self.recent_paths.is_empty() {
                        ui.add_enabled(false, egui::Button::new("No recent maps"));
                    }
                    let recent = self.recent_paths.clone();
                    for (index, path) in recent.iter().take(crate::recent::RECENT_LIMIT).enumerate()
                    {
                        let label = recent_label(path, index);
                        if ui
                            .button(label)
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            self.load_path(path.clone());
                            ui.close();
                        }
                    }
                    if !recent.is_empty() {
                        ui.separator();
                        if ui.button("Clear recent").clicked() {
                            self.clear_recent();
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Export", |ui| {
                    if ui
                        .add_enabled(
                            self.loaded.is_some(),
                            egui::Button::new(crate::mesh_export::ExportFormat::Obj.label()),
                        )
                        .clicked()
                    {
                        self.export_mesh(crate::mesh_export::ExportFormat::Obj);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.loaded.is_some(),
                            egui::Button::new(crate::mesh_export::ExportFormat::Gltf.label()),
                        )
                        .clicked()
                    {
                        self.export_mesh(crate::mesh_export::ExportFormat::Gltf);
                        ui.close();
                    }
                });
                if ui
                    .add_enabled(self.loaded.is_some(), egui::Button::new("Close map"))
                    .clicked()
                {
                    self.close_map();
                    ui.close();
                }
                if ui
                    .add_enabled(self.loaded.is_some(), egui::Button::new("Reload map"))
                    .clicked()
                {
                    self.reload();
                    ui.close();
                }
            });

            let bounds = self
                .rendered_mesh
                .bounds
                .or_else(|| self.loaded.as_ref().and_then(|loaded| loaded.mesh.bounds));
            let has_map = self.loaded.is_some();
            ui.menu_button("Edit", |ui| {
                if ui.button("Go to").clicked() {
                    self.open_go_to();
                    ui.close();
                }
                if ui
                    .add_enabled(has_map, egui::Button::new("Map dimensions"))
                    .clicked()
                {
                    self.show_map_dimensions = true;
                    ui.close();
                }
            });

            ui.menu_button("View", |ui| {
                if ui
                    .add_enabled(has_map, egui::Button::new("Zoom in"))
                    .clicked()
                {
                    self.camera.zoom_in();
                    ui.close();
                }
                if ui
                    .add_enabled(has_map, egui::Button::new("Zoom out"))
                    .clicked()
                {
                    self.camera.zoom_out();
                    ui.close();
                }
                if ui.add_enabled(has_map, egui::Button::new("Fit")).clicked() {
                    self.camera.fit(bounds);
                    ui.close();
                }
                if ui
                    .add_enabled(has_map, egui::Button::new("Reset"))
                    .clicked()
                {
                    self.camera.reset();
                    self.camera.fit(bounds);
                    ui.close();
                }
                ui.separator();
                ui.menu_button("Render", |ui| {
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::Wireframe,
                        RenderMode::Wireframe.label(),
                    );
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::Solid,
                        RenderMode::Solid.label(),
                    );
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::Tiles,
                        RenderMode::Tiles.label(),
                    );
                });
            });

            ui.menu_button("Map", |ui| {
                if ui
                    .add_enabled(has_map, egui::Button::new("Show map info"))
                    .clicked()
                {
                    self.show_map_info = true;
                    ui.close();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Controls").clicked() {
                    self.show_controls = true;
                    ui.close();
                }
            });
        });
    }

    #[cfg(target_os = "macos")]
    fn handle_native_menu(&mut self) {
        let Some(menu) = &self.native_menu else {
            return;
        };
        menu.set_map_loaded(self.loaded.is_some());
        menu.set_recent(&self.recent_paths);
        menu.set_render_mode(self.render_mode);
        let actions = menu.drain_actions();
        for action in actions {
            match action {
                crate::native_menu::NativeMenuAction::OpenMap => self.browse_for_file(),
                crate::native_menu::NativeMenuAction::OpenStyle => self.browse_for_style(),
                crate::native_menu::NativeMenuAction::OpenRecent(index) => {
                    if let Some(path) = self.recent_paths.get(index).cloned() {
                        self.load_path(path);
                    }
                }
                crate::native_menu::NativeMenuAction::ClearRecent => self.clear_recent(),
                crate::native_menu::NativeMenuAction::GoTo => self.open_go_to(),
                crate::native_menu::NativeMenuAction::ExportObj => {
                    self.export_mesh(crate::mesh_export::ExportFormat::Obj);
                }
                crate::native_menu::NativeMenuAction::ExportGltf => {
                    self.export_mesh(crate::mesh_export::ExportFormat::Gltf);
                }
                crate::native_menu::NativeMenuAction::CloseMap => self.close_map(),
                crate::native_menu::NativeMenuAction::ReloadMap => self.reload(),
                crate::native_menu::NativeMenuAction::ZoomIn => self.camera.zoom_in(),
                crate::native_menu::NativeMenuAction::ZoomOut => self.camera.zoom_out(),
                crate::native_menu::NativeMenuAction::Fit => {
                    let bounds = self
                        .rendered_mesh
                        .bounds
                        .or_else(|| self.loaded.as_ref().and_then(|loaded| loaded.mesh.bounds));
                    self.camera.fit(bounds);
                }
                crate::native_menu::NativeMenuAction::Reset => {
                    let bounds = self
                        .rendered_mesh
                        .bounds
                        .or_else(|| self.loaded.as_ref().and_then(|loaded| loaded.mesh.bounds));
                    self.camera.reset();
                    self.camera.fit(bounds);
                }
                crate::native_menu::NativeMenuAction::RenderWireframe => {
                    self.render_mode = RenderMode::Wireframe;
                }
                crate::native_menu::NativeMenuAction::RenderSolid => {
                    self.render_mode = RenderMode::Solid;
                }
                crate::native_menu::NativeMenuAction::RenderTiles => {
                    self.render_mode = RenderMode::Tiles;
                }
                crate::native_menu::NativeMenuAction::ShowMapInfo => self.show_map_info = true,
                crate::native_menu::NativeMenuAction::MapDimensions => {
                    self.show_map_dimensions = true
                }
                crate::native_menu::NativeMenuAction::Controls => self.show_controls = true,
            }
        }
    }

    fn open_go_to(&mut self) {
        self.go_to_input = self.selected_cell.unwrap_or([0, 0, 0]);
        self.show_go_to = true;
    }

    fn select_cell(&mut self, cell: [i32; 3]) {
        let cell = [
            cell[0].clamp(0, 255),
            cell[1].clamp(0, 255),
            cell[2].clamp(0, 7),
        ];
        self.selected_cell = Some(cell);

        let [x, y, z] = cell;
        let x = x as f32;
        let y = y as f32;
        let z = z as f32;
        self.camera.fit(Some(Bounds3 {
            min: [x, y, z],
            max: [x + 1.0, y + 1.0, z + 1.0],
        }));
    }

    fn close_map(&mut self) {
        self.loaded = None;
        self.loaded_path = None;
        self.rendered_mesh = Mesh3D::default();
        self.rendered_mesh_dirty = false;
        self.error = None;
        self.status = Some("Choose a GTA2 .GMP map; no game data is bundled.".to_string());
        self.path_input.clear();
        self.selected_cell = None;
        self.camera = OrbitCamera::default();
        self.show_map_info = false;
        self.show_map_dimensions = false;
        self.show_go_to = false;
    }

    fn render_map_dimensions(&mut self, ui: &mut egui::Ui) {
        let mut filter = self.filter;
        let original = filter;

        ui.add(
            egui::Slider::new(&mut filter.x_min, 0..=255)
                .text("X min")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.x_max, 0..=255)
                .text("X max")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.y_min, 0..=255)
                .text("Y min")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.y_max, 0..=255)
                .text("Y max")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.z_min, 0..=7)
                .text("Z min")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.z_max, 0..=7)
                .text("Z max")
                .clamping(egui::SliderClamping::Always),
        );

        if filter.x_min > filter.x_max {
            filter.x_min = filter.x_max;
        }
        if filter.y_min > filter.y_max {
            filter.y_min = filter.y_max;
        }
        if filter.z_min > filter.z_max {
            filter.z_min = filter.z_max;
        }

        ui.separator();
        if ui.button("Reset dimensions").clicked() {
            filter.reset();
        }

        if filter != original {
            self.filter = filter;
            self.selected_cell = None;
            self.rendered_mesh_dirty = true;
        }
    }

    fn map_panel(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Selected block")
            .default_open(true)
            .show(ui, |ui| {
                if let Some(loaded) = &self.loaded {
                    if let Some(cell) = self.selected_cell {
                        render_cell_inspection(ui, &loaded.map, cell);
                        if ui.button("Clear selection").clicked() {
                            self.selected_cell = None;
                        }
                    } else {
                        render_cell_inspection_placeholder(ui);
                        ui.small("Click a rendered block in the map.");
                    }
                } else {
                    render_cell_inspection_placeholder(ui);
                    ui.small("Open a map, then click a rendered block.");
                }
            });

        ui.add_space(8.0);
    }
}

fn render_mesh_stats(ui: &mut egui::Ui, mesh: &Mesh3D) {
    ui.heading("Rendered mesh");
    let stats = mesh.stats();
    stat_row(ui, "Triangles", stats.triangles.to_string());
    stat_row(ui, "Vertices", stats.vertices.to_string());
    stat_row(ui, "Edges", stats.edges.to_string());
    stat_row(ui, "Cells", stats.cells.to_string());
    stat_row(ui, "Emitted cells", stats.blocks.to_string());
    stat_row(ui, "Unresolved cells", mesh.skipped_cells.to_string());
}

fn render_extra_metadata(ui: &mut egui::Ui, loaded: &LoadedMap) {
    ui.heading("Zone inventory");
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .id_salt("zones")
        .show(ui, |ui| {
            if loaded.map.zones.is_empty() {
                ui.small("No zones.");
            }
            for zone in &loaded.map.zones {
                let name = if zone.name.is_empty() {
                    "(unnamed)".to_string()
                } else {
                    zone.name.clone()
                };
                let details = format!(
                    "type {} · x{} y{} · {}×{}",
                    zone.zone_type, zone.x, zone.y, zone.w, zone.h
                );
                stat_row(ui, &name, details);
            }
        });

    ui.add_space(12.0);
    ui.heading("Tile animations");
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .id_salt("animations")
        .show(ui, |ui| {
            if loaded.map.tile_animations.is_empty() {
                ui.small("No tile animations.");
            }
            for (index, animation) in loaded.map.tile_animations.iter().enumerate() {
                let details = format!(
                    "base {} · rate {} · repeat {} · {} frame(s)",
                    animation.base,
                    animation.frame_rate,
                    animation.repeat,
                    animation.tiles.len()
                );
                stat_row(ui, &format!("Animation {index}"), details);
            }
        });

    ui.add_space(12.0);
    ui.heading("Map objects (MOBJ)");
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .id_salt("map-objects")
        .show(ui, |ui| {
            if loaded.map.map_objects.is_empty() {
                ui.small("No map objects.");
            }
            for (index, object) in loaded.map.map_objects.iter().enumerate() {
                let details = format!(
                    "type {} · x{:.3} y{:.3} · rotation {:.1}°",
                    object.object_type, object.x, object.y, object.rotation
                );
                stat_row(ui, &format!("Object {index}"), details);
            }
        });

    ui.add_space(12.0);
    ui.heading("Static lights (LGHT)");
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .id_salt("lights")
        .show(ui, |ui| {
            if loaded.map.lights.is_empty() {
                ui.small("No static lights.");
            }
            for (index, light) in loaded.map.lights.iter().enumerate() {
                let [r, g, b] = light.color;
                let details = format!(
                    "RGB {r:.3} {g:.3} {b:.3} · pos {:.3},{:.3},{:.3} · radius {:.3} · intensity {:.3}",
                    light.x, light.y, light.z, light.radius, light.intensity
                );
                stat_row(ui, &format!("Light {index}"), details);
                stat_row(
                    ui,
                    "Timing",
                    format!(
                        "jitter {} · on {} · off {}",
                        light.jitter, light.on_time, light.off_time
                    ),
                );
            }
        });

    ui.add_space(12.0);
    ui.heading("Route finding (RGEN)");
    if let Some(rgen) = &loaded.rgen {
        stat_row(ui, "Junctions", rgen.junction_count.to_string());
        stat_row(
            ui,
            "Horizontal segments",
            rgen.horizontal_segment_count.to_string(),
        );
        stat_row(
            ui,
            "Vertical segments",
            rgen.vertical_segment_count.to_string(),
        );
        if let Some(junction) = rgen.junctions.first() {
            stat_row(
                ui,
                "First junction",
                format!(
                    "n{} s{} e{} w{} · ({}, {})–({}, {})",
                    junction.north.junction_id,
                    junction.south.junction_id,
                    junction.east.junction_id,
                    junction.west.junction_id,
                    junction.min_x,
                    junction.min_y,
                    junction.max_x,
                    junction.max_y
                ),
            );
        }
    } else {
        ui.small("No RGEN chunk.");
    }

    ui.add_space(12.0);
    ui.heading("PlayStation tile mapping (PSXM)");
    if let Some(psxm) = &loaded.psxm {
        let nonzero = psxm.mappings.iter().filter(|m| m.psx_tile != 0).count();
        let max_tile = psxm.mappings.iter().map(|m| m.psx_tile).max().unwrap_or(0);
        let reserved = psxm.mappings.iter().filter(|m| m.reserved != 0).count();
        stat_row(ui, "Entries", psxm.mappings.len().to_string());
        stat_row(ui, "Nonzero PSX tiles", nonzero.to_string());
        stat_row(ui, "Maximum PSX tile", max_tile.to_string());
        stat_row(ui, "Reserved nonzero", reserved.to_string());
    } else {
        ui.small("No PSXM chunk.");
    }
}

fn render_map_info(ui: &mut egui::Ui, loaded: Option<&LoadedMap>, rendered_mesh: &Mesh3D) {
    let Some(loaded) = loaded else {
        ui.label("No map loaded.");
        ui.small("Open a PC GBMP or PlayStation CMAP GMP file.");
        ui.small("CMAP legacy maps and DMAP maps are read through GTA2-RE.");
        return;
    };

    ui.heading("Container");
    let playstation = loaded.inventory.file_type == *b"CMAP";
    stat_row(ui, "File", file_name(&loaded.path));
    stat_row(ui, "Path", loaded.path.display().to_string());
    stat_row(
        ui,
        "Format",
        if playstation {
            "PlayStation 1 GMP".to_string()
        } else {
            "PC GBMP".to_string()
        },
    );
    stat_row(
        ui,
        "Version",
        if playstation {
            "not present".to_string()
        } else {
            loaded.inventory.version_code.to_string()
        },
    );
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
        } else if loaded.inventory.has_cmap() && playstation {
            "CMAP (PlayStation layout)".to_string()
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
    render_mesh_stats(ui, rendered_mesh);

    ui.add_space(12.0);
    ui.heading("Other chunks");
    stat_row(ui, "Zones", summary.zones.to_string());
    stat_row(ui, "Map objects", summary.map_objects.to_string());
    stat_row(ui, "Lights", summary.lights.to_string());
    stat_row(ui, "Tile animations", summary.tile_animations.to_string());

    ui.add_space(12.0);
    render_extra_metadata(ui, loaded);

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

impl App {
    /// Rebuild only maps that need GTA2 `flat` culling, and only when the
    /// camera x/y inputs changed. Orbiting in place keeps the cached mesh.
    fn sync_mesh_with_camera(&mut self) {
        let flat_camera = [self.camera.target[0], self.camera.target[1]];
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        let has_flat = map_has_flat_faces(&loaded.map);
        if !has_flat {
            return;
        }
        // Only coincident `flat` faces depend on the viewing side; every other
        // face, including diagonal cuts, is camera-independent.
        if loaded.mesh_flat_camera == flat_camera {
            return;
        }
        let projection = Gta2Projection {
            cam_x: flat_camera[0],
            cam_y: flat_camera[1],
        };
        loaded.mesh = extract_mesh_with_projection(&loaded.map, projection);
        loaded.mesh_flat_camera = flat_camera;
        self.rendered_mesh_dirty = true;
    }

    fn current_mesh_projection(&self, flat_camera: [f32; 2]) -> Gta2Projection {
        Gta2Projection {
            cam_x: flat_camera[0],
            cam_y: flat_camera[1],
        }
    }

    fn rebuild_rendered_mesh(&mut self) {
        let Some(loaded) = &self.loaded else {
            self.rendered_mesh = Mesh3D::default();
            self.rendered_mesh_dirty = false;
            return;
        };
        let projection =
            self.current_mesh_projection([self.camera.target[0], self.camera.target[1]]);
        self.rendered_mesh =
            extract_mesh_with_projection_filtered(&loaded.map, projection, self.filter);
        self.rendered_mesh_dirty = false;
    }

    fn render_go_to_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.show_go_to {
            return;
        }

        let mut open = self.show_go_to;
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new("Go to")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |dialog| {
                dialog.small("Select a cell. X/Y: 0–255; Z: 0–7.");
                dialog.add_space(4.0);
                dialog.horizontal(|ui| {
                    ui.label("X pos");
                    ui.add(egui::DragValue::new(&mut self.go_to_input[0]).range(0..=255));
                });
                dialog.horizontal(|ui| {
                    ui.label("Y pos");
                    ui.add(egui::DragValue::new(&mut self.go_to_input[1]).range(0..=255));
                });
                dialog.horizontal(|ui| {
                    ui.label("Z pos");
                    ui.add(egui::DragValue::new(&mut self.go_to_input[2]).range(0..=7));
                });
                dialog.add_space(8.0);
                dialog.horizontal(|ui| {
                    if ui.button("Go to").clicked() {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if cancel {
            open = false;
        }
        if submit {
            let cell = self.go_to_input;
            self.select_cell(cell);
            open = false;
        }
        self.show_go_to = open;
    }

    fn render_map_dimensions_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.show_map_dimensions {
            return;
        }

        let mut open = self.show_map_dimensions;
        egui::Window::new("Map dimensions")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .show(ui.ctx(), |dialog| {
                dialog.small("Limit which cells are rendered. X/Y: 0–255; Z: 0–7.");
                dialog.add_space(4.0);
                self.render_map_dimensions(dialog);
            });
        self.show_map_dimensions = open;
    }

    fn render_controls_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.show_controls {
            return;
        }

        let mut open = self.show_controls;
        egui::Window::new("Controls")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(ui.ctx(), |dialog| {
                dialog.heading("Map navigation");
                dialog.add_space(4.0);
                egui::Grid::new("controls-navigation")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(dialog, |grid| {
                        for (action, input) in [
                            ("Orbit", "Left-drag"),
                            ("Pan", "Right-drag or middle-drag"),
                            ("Zoom", "Scroll or pinch"),
                            ("Zoom in / out", "+ or -"),
                            ("Move", "Arrow keys (across map)"),
                            ("Fit map", "F or double-click"),
                            ("Reset view", "R"),
                            ("Select block", "Click a rendered block"),
                            ("Go to cell", "Edit → Go to"),
                        ] {
                            grid.label(action);
                            grid.label(input);
                            grid.end_row();
                        }
                    });
                dialog.add_space(8.0);
                dialog.heading("Rendering");
                dialog.add_space(4.0);
                egui::Grid::new("controls-rendering")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(dialog, |grid| {
                        for (action, input) in [
                            ("Render mode", "View → Render"),
                            ("Load style tiles", "File → Open Style…"),
                            ("Map details", "Map → Show map info"),
                        ] {
                            grid.label(action);
                            grid.label(input);
                            grid.end_row();
                        }
                    });
                dialog.add_space(8.0);
                dialog.small("Keyboard shortcuts apply while the 3D view is hovered or focused.");
            });
        self.show_controls = open;
    }

    fn viewport_title(&self) -> String {
        if let Some(loaded) = &self.loaded {
            return file_name(&loaded.path);
        }
        if let Some(path) = &self.loaded_path {
            return file_name(path);
        }
        "No map loaded".to_string()
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(self.viewport_title());
                if self.loaded.is_some() {
                    let bounds = self.rendered_mesh.bounds;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let reset = ui
                            .button("Reset")
                            .on_hover_text("Reset view and fit (R when viewport active)");
                        reset.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                reset.enabled(),
                                "Reset view",
                            )
                        });
                        if reset.clicked() {
                            self.camera.reset();
                            self.camera.fit(bounds);
                        }
                        let fit = ui
                            .button("Fit")
                            .on_hover_text("Fit map (F when viewport active)");
                        fit.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, fit.enabled(), "Fit map")
                        });
                        if fit.clicked() {
                            self.camera.fit(bounds);
                        }
                        // Right-to-left layout: insert in reverse visual order.
                        let zoom_in = ui.button("+").on_hover_text("Zoom in (+ or =)");
                        zoom_in.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                zoom_in.enabled(),
                                "Zoom in",
                            )
                        });
                        if zoom_in.clicked() {
                            self.camera.zoom_in();
                        }
                        let zoom_out = ui.button("-").on_hover_text("Zoom out (-)");
                        zoom_out.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                zoom_out.enabled(),
                                "Zoom out",
                            )
                        });
                        if zoom_out.clicked() {
                            self.camera.zoom_out();
                        }
                    });
                }
            });
            if let Some(error) = &self.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            } else if let Some(error) = &self.style_error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            } else if let Some(status) = &self.status {
                ui.small(status);
            }
            ui.separator();

            self.sync_mesh_with_camera();
            if self.rendered_mesh_dirty {
                self.rebuild_rendered_mesh();
            }
            if self.loaded.is_some() {
                if self.style_texture.is_none() {
                    if let Some(style) = &self.style {
                        self.style_texture = Some(crate::render3d::build_style_atlas(
                            ui.ctx(),
                            &style.tiles,
                            format!("style-atlas-{}", style.name),
                        ));
                    }
                }
                let style_texture = self.style_texture.as_ref().map(|texture| texture.id());
                let (response, picked_cell) = render_mesh_with_mode_and_selection_and_style(
                    ui,
                    &self.rendered_mesh,
                    &mut self.camera,
                    self.render_mode,
                    self.selected_cell,
                    style_texture,
                );
                if response.clicked() {
                    self.selected_cell = picked_cell;
                }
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
        #[cfg(target_os = "macos")]
        self.handle_native_menu();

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
        #[cfg(not(target_os = "macos"))]
        egui::Panel::top("menu-bar").show(ui, |ui| self.menu_bar(ui));

        egui::Panel::left("map-panel")
            .resizable(true)
            .default_size(360.0)
            .min_size(280.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.map_panel(ui));
            });

        if self.show_map_info {
            let mut open = self.show_map_info;
            egui::Window::new("Map Info")
                .open(&mut open)
                .default_width(460.0)
                .default_height(650.0)
                .vscroll(true)
                .show(ui.ctx(), |ui| {
                    render_map_info(ui, self.loaded.as_ref(), &self.rendered_mesh);
                });
            self.show_map_info = open;
        }

        self.render_go_to_dialog(ui);
        self.render_map_dimensions_dialog(ui);
        self.render_controls_dialog(ui);
        self.viewport(ui);
    }
}

fn block_id_at(map: &GmpMap, cell: [i32; 3]) -> Option<u16> {
    let [x, y, z] = cell;
    if !(0..256).contains(&x) || !(0..256).contains(&y) || !(0..8).contains(&z) {
        return None;
    }
    let column = map.columns[(y as usize) * 256 + x as usize].as_ref()?;
    let slot = z - i32::from(column.offset);
    if slot < 0 {
        return None;
    }
    column.block_ids.get(slot as usize).copied()
}

pub(crate) fn recent_label(path: &Path, index: usize) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    format!("{}. {name}", index + 1)
}

fn render_cell_inspection_placeholder(ui: &mut egui::Ui) {
    stat_row(ui, "X pos", "—");
    stat_row(ui, "Y pos", "—");
    stat_row(ui, "Z pos", "—");
    stat_row(ui, "Slope type", "—");
}

fn render_cell_inspection(ui: &mut egui::Ui, map: &GmpMap, cell: [i32; 3]) {
    let [x, y, z] = cell;
    stat_row(ui, "X pos", x.to_string());
    stat_row(ui, "Y pos", y.to_string());
    stat_row(ui, "Z pos", z.to_string());
    let Some(block_id) = block_id_at(map, cell) else {
        ui.small("No block at this cell.");
        return;
    };
    if block_id == 0 {
        ui.small("Explicit air slot.");
        return;
    }
    stat_row(ui, "Block id", block_id.to_string());
    let Some(block) = map.blocks.get(usize::from(block_id)) else {
        ui.colored_label(egui::Color32::LIGHT_RED, "Unresolved block id.");
        return;
    };

    stat_row(ui, "Slope type", block.slope_type.to_string());
    stat_row(ui, "Slope index", (block.slope_type >> 2).to_string());
    stat_row(ui, "Slope kind", slope_kind_name(block.slope_type));
    stat_row(ui, "Ground type", (block.slope_type & 3).to_string());
    stat_row(ui, "Arrows", format!("0x{:02X}", block.arrows));
    stat_row(
        ui,
        "Left tile",
        gta2_rs::map::face_tile(block.left).to_string(),
    );
    stat_row(
        ui,
        "Right tile",
        gta2_rs::map::face_tile(block.right).to_string(),
    );
    stat_row(
        ui,
        "Top tile",
        gta2_rs::map::face_tile(block.top).to_string(),
    );
    stat_row(
        ui,
        "Bottom tile",
        gta2_rs::map::face_tile(block.bottom).to_string(),
    );
    stat_row(
        ui,
        "Lid tile",
        gta2_rs::map::face_tile(block.lid).to_string(),
    );
    stat_row(ui, "Left raw", format!("0x{:04X}", block.left));
    stat_row(ui, "Right raw", format!("0x{:04X}", block.right));
    stat_row(ui, "Top raw", format!("0x{:04X}", block.top));
    stat_row(ui, "Bottom raw", format!("0x{:04X}", block.bottom));
    stat_row(ui, "Lid raw", format!("0x{:04X}", block.lid));
}

pub fn slope_kind_name(slope_type: u8) -> &'static str {
    match slope_type >> 2 {
        0 => "ordinary",
        1..=8 => "half-height gradient",
        9..=40 => "eighth-height gradient",
        41..=44 => "full-height gradient",
        45..=48 => "diagonal wall",
        49..=52 => "triangular diagonal",
        53..=61 => "partial block",
        62 => "reserved",
        _ => "slope in block above",
    }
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

fn ensure_extension(path: &mut PathBuf, extension: &str) {
    let already_matching = path
        .extension()
        .is_some_and(|current| current.eq_ignore_ascii_case(extension));
    if !already_matching {
        path.set_extension(extension);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests;
