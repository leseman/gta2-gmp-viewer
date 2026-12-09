//! Application state and egui scaffold.

mod dialogs;
mod inspect;
mod map_info;
mod menu;

#[cfg(test)]
use inspect::render_cell_inspection;
use inspect::{render_cell_inspection_placeholder, render_cell_inspection_with_style};
use map_info::render_map_info;
#[cfg(test)]
use map_info::render_mesh_stats;

use crate::inventory::{inspect_container, GmpInventory, MapSummary};
use crate::mesh::{
    extract_mesh_with_projection, extract_mesh_with_projection_filtered, Bounds3, Gta2Projection,
    Mesh3D, MeshFilter,
};
use crate::overview::{build_map_overview, default_water_tiles, MapOverview};
use crate::render3d::{
    render_map_overview, render_map_overview_with_zones,
    render_mesh_with_mode_and_selection_and_style_remapped_and_zones, OrbitCamera, RenderMode,
    ZoneOverlay,
};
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
    zones_enabled: [bool; crate::zones::ZONE_TYPE_COUNT],
    rendered_mesh: Mesh3D,
    rendered_mesh_dirty: bool,
    animations_enabled: bool,
    animation_tiles: gta2_rs::tile_anim::TileAnimations,
    animation_accumulator: f32,
    last_animation_time: Option<f64>,
    overview: MapOverview,
    overview_dirty: bool,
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
            zones_enabled: [false; crate::zones::ZONE_TYPE_COUNT],
            rendered_mesh: Mesh3D::default(),
            rendered_mesh_dirty: false,
            animations_enabled: false,
            animation_tiles: gta2_rs::tile_anim::TileAnimations::default(),
            animation_accumulator: 0.0,
            last_animation_time: None,
            overview: MapOverview::default(),
            overview_dirty: false,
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
                self.overview_dirty = true;
                self.reset_animation_playback();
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
                self.overview = MapOverview::default();
                self.overview_dirty = false;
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
                self.overview_dirty = true;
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
        self.animation_tiles = gta2_rs::tile_anim::TileAnimations::default();
        self.animation_accumulator = 0.0;
        self.last_animation_time = None;
        self.overview = MapOverview::default();
        self.overview_dirty = false;
        self.error = None;
        self.status = Some("Choose a GTA2 .GMP map; no game data is bundled.".to_string());
        self.path_input.clear();
        self.selected_cell = None;
        self.camera = OrbitCamera::default();
        self.show_map_info = false;
        self.show_map_dimensions = false;
        self.show_go_to = false;
    }

    fn map_panel(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Selected block")
            .default_open(true)
            .show(ui, |ui| {
                let style_texture = if self.loaded.is_some() && self.selected_cell.is_some() {
                    self.ensure_style_texture(ui.ctx())
                } else {
                    None
                };
                if let Some(loaded) = &self.loaded {
                    if let Some(cell) = self.selected_cell {
                        render_cell_inspection_with_style(ui, &loaded.map, cell, style_texture);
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

    fn ensure_style_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        if self.style_texture.is_none() {
            if let Some(style) = &self.style {
                self.style_texture = Some(crate::render3d::build_style_atlas(
                    ctx,
                    &style.tiles,
                    format!("style-atlas-{}", style.name),
                ));
            }
        }
        self.style_texture.as_ref().map(|texture| texture.id())
    }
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

    /// Rebuild the top-down surface map for the current filter and style.
    fn rebuild_overview(&mut self) {
        self.overview_dirty = false;
        let overview = match &self.loaded {
            Some(loaded) => {
                let fallback;
                let water_tiles = match &self.style {
                    Some(style) => &style.water_tiles,
                    None => {
                        fallback = default_water_tiles();
                        &fallback
                    }
                };
                build_map_overview(&loaded.map, self.filter, water_tiles)
            }
            None => MapOverview::default(),
        };
        self.overview = overview;
    }

    fn reset_animation_playback(&mut self) {
        self.animation_tiles = match &self.loaded {
            Some(loaded) => gta2_rs::tile_anim::TileAnimations::new(&loaded.map.tile_animations),
            None => gta2_rs::tile_anim::TileAnimations::default(),
        };
        self.animation_accumulator = 0.0;
        self.last_animation_time = None;
    }

    fn animations_active(&self) -> bool {
        self.animations_enabled
            && self.render_mode == RenderMode::Tiles
            && self.style.is_some()
            && !self.animation_tiles.is_empty()
    }

    fn advance_animation(&mut self, ctx: &egui::Context) {
        const TICK_SECONDS: f32 = 1.0 / 30.0;

        if !self.animations_active() {
            self.animation_accumulator = 0.0;
            self.last_animation_time = None;
            return;
        }

        let now = ctx.input(|input| input.time);
        let elapsed = self
            .last_animation_time
            .map(|last| (now - last).max(0.0) as f32)
            .unwrap_or(0.0);
        self.last_animation_time = Some(now);
        self.animation_accumulator += elapsed.clamp(0.0, 0.25);

        while self.animation_accumulator >= TICK_SECONDS {
            self.animation_tiles.update();
            self.animation_accumulator -= TICK_SECONDS;
        }

        ctx.request_repaint_after(std::time::Duration::from_secs_f32(TICK_SECONDS));
    }

    fn viewport_title(&self) -> String {
        let map_name = if let Some(loaded) = &self.loaded {
            file_name(&loaded.path)
        } else if let Some(path) = &self.loaded_path {
            file_name(path)
        } else {
            return "No map loaded".to_string();
        };

        let mut title = format!("Map: {map_name}");
        if let Some(style) = &self.style {
            title.push_str(" | Style: ");
            title.push_str(&style.name);
        }
        title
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

            if self.loaded.is_some() {
                if self.overview_dirty {
                    self.rebuild_overview();
                }
                let zones = if self.zones_enabled.iter().any(|enabled| *enabled) {
                    self.loaded
                        .as_ref()
                        .map(|loaded| zone_overlays(&loaded.map, &self.zones_enabled))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                if self.render_mode == RenderMode::TopDown {
                    let (response, picked_cell) = if zones.is_empty() {
                        render_map_overview(ui, &self.overview, self.selected_cell)
                    } else {
                        render_map_overview_with_zones(
                            ui,
                            &self.overview,
                            self.selected_cell,
                            &zones,
                        )
                    };
                    if response.clicked() {
                        self.selected_cell = picked_cell;
                    }
                } else {
                    self.sync_mesh_with_camera();
                    if self.rendered_mesh_dirty {
                        self.rebuild_rendered_mesh();
                    }
                    let style_texture = self.ensure_style_texture(ui.ctx());
                    let animations_active = self.animations_active();
                    let animation_tiles = &self.animation_tiles;
                    let animation_remap = |tile_id: u16| animation_tiles.remap(tile_id);
                    let tile_remap: Option<&dyn Fn(u16) -> u16> = if animations_active {
                        Some(&animation_remap)
                    } else {
                        None
                    };
                    let (response, picked_cell) =
                        render_mesh_with_mode_and_selection_and_style_remapped_and_zones(
                            ui,
                            &self.rendered_mesh,
                            &mut self.camera,
                            self.render_mode,
                            self.selected_cell,
                            style_texture,
                            tile_remap,
                            &zones,
                        );
                    if response.clicked() {
                        self.selected_cell = picked_cell;
                    }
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

        self.advance_animation(ctx);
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

pub(crate) fn recent_label(path: &Path, index: usize) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    format!("{}. {name}", index + 1)
}

fn zone_overlays(
    map: &GmpMap,
    enabled_zone_types: &[bool; crate::zones::ZONE_TYPE_COUNT],
) -> Vec<ZoneOverlay> {
    map.zones
        .iter()
        .filter(|zone| {
            enabled_zone_types
                .get(usize::from(zone.zone_type))
                .copied()
                .unwrap_or(false)
        })
        .map(|zone| ZoneOverlay {
            x: i32::from(zone.x),
            y: i32::from(zone.y),
            width: i32::from(zone.w),
            height: i32::from(zone.h),
            name: zone.name.clone(),
        })
        .collect()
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
