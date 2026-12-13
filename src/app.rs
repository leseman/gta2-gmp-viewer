//! Application state and egui scaffold.

mod dialogs;
mod files;
mod inspect;
mod loaded;
mod map_info;
mod menu;
mod panels;

#[cfg(test)]
use inspect::render_cell_inspection;
use map_info::render_map_info;
#[cfg(test)]
use map_info::render_mesh_stats;

pub use loaded::LoadedMap;

use crate::mesh::{
    extract_mesh_with_projection, extract_mesh_with_projection_filtered, Bounds3, Gta2Projection,
    Mesh3D, MeshFilter,
};
use crate::overview::{build_map_overview, default_water_tiles, MapOverview};
use crate::render3d::{OrbitCamera, RenderMode, ZoneOverlay};
use eframe::egui;
use gta2_rs::map::{face_flat, GmpMap};
use std::path::{Path, PathBuf};

fn startup_path(initial_path: Option<PathBuf>, recent_paths: &[PathBuf]) -> Option<PathBuf> {
    if initial_path.is_some() {
        return initial_path;
    }
    recent_paths.first().cloned()
}

/// One of the six directions the selected block can be moved in, covering
/// all three map axes: X (left/right), Y (forward/backward), Z (up/down).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionDirection {
    Left,
    Right,
    Up,
    Down,
    Forward,
    Backward,
}

impl SelectionDirection {
    pub(crate) const ALL: [SelectionDirection; 6] = [
        SelectionDirection::Left,
        SelectionDirection::Right,
        SelectionDirection::Up,
        SelectionDirection::Down,
        SelectionDirection::Forward,
        SelectionDirection::Backward,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SelectionDirection::Left => "Left",
            SelectionDirection::Right => "Right",
            SelectionDirection::Up => "Up",
            SelectionDirection::Down => "Down",
            SelectionDirection::Forward => "Forward",
            SelectionDirection::Backward => "Backward",
        }
    }

    /// Cell offset in `[x, y, z]`; `select_cell` clamps it to the map bounds.
    pub(crate) fn delta(self) -> [i32; 3] {
        match self {
            SelectionDirection::Left => [-1, 0, 0],
            SelectionDirection::Right => [1, 0, 0],
            SelectionDirection::Up => [0, 0, 1],
            SelectionDirection::Down => [0, 0, -1],
            // The top-down map is north-up with Y growing downward on screen.
            SelectionDirection::Forward => [0, -1, 0],
            SelectionDirection::Backward => [0, 1, 0],
        }
    }

    /// Keyboard shortcut shown next to the menu entry.
    pub(crate) fn shortcut(self) -> &'static str {
        match self {
            SelectionDirection::Left => "Ctrl+Left",
            SelectionDirection::Right => "Ctrl+Right",
            SelectionDirection::Up => "Ctrl+Up",
            SelectionDirection::Down => "Ctrl+Down",
            SelectionDirection::Forward => "Ctrl+Shift+Up",
            SelectionDirection::Backward => "Ctrl+Shift+Down",
        }
    }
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
    /// GTA1 point-marker toggles (objects, cars, spawn points).
    markers_enabled: [bool; crate::render3d::MarkerKind::ALL.len()],
    /// GTA1 route polyline toggles (police + roadblock routes combined).
    routes_enabled: bool,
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
    /// Most-recently-used style (.sty) files.
    recent_style_paths: Vec<PathBuf>,
    selected_cell: Option<[i32; 3]>,
    /// Face whose tile was clicked in the cube net, for tile inspection.
    selected_face: Option<crate::mesh::FaceKind>,
    /// Last render mode written to the per-user settings file.
    persisted_render_mode: RenderMode,
    show_map_info: bool,
    show_map_dimensions: bool,
    show_go_to: bool,
    show_controls: bool,
    go_to_input: [i32; 3],
    /// Block ID field of the Go to dialog.
    go_to_block_id: u16,
    /// Error shown in the Go to dialog (e.g. unknown block ID).
    go_to_error: Option<String>,
    #[cfg(target_os = "macos")]
    native_menu: Option<crate::native_menu::NativeMenu>,
}

impl App {
    pub fn new(initial_path: Option<PathBuf>) -> Self {
        let render_mode = if cfg!(test) {
            RenderMode::default()
        } else {
            crate::settings::load_render_mode().unwrap_or_default()
        };
        let mut app = Self {
            path_input: String::new(),
            loaded_path: None,
            loaded: None,
            error: None,
            status: Some(
                "Choose a GTA2 .GMP or GTA1 .CMP map; no game data is bundled.".to_string(),
            ),
            camera: OrbitCamera::default(),
            persisted_render_mode: render_mode,
            render_mode,
            filter: MeshFilter::default(),
            zones_enabled: [false; crate::zones::ZONE_TYPE_COUNT],
            markers_enabled: [false; crate::render3d::MarkerKind::ALL.len()],
            routes_enabled: false,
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
            recent_style_paths: if cfg!(test) {
                Vec::new()
            } else {
                crate::recent::load_recent_styles()
            },
            selected_cell: None,
            selected_face: None,
            show_map_info: false,
            show_map_dimensions: false,
            show_go_to: false,
            show_controls: false,
            go_to_input: [0, 0, 0],
            go_to_block_id: 0,
            go_to_error: None,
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

    fn select_cell(&mut self, cell: [i32; 3]) {
        let cell = clamp_cell(cell);
        self.selected_cell = Some(cell);
        self.selected_face = None;

        let [x, y, z] = cell;
        let x = x as f32;
        let y = y as f32;
        let z = z as f32;
        self.camera.fit(Some(Bounds3 {
            min: [x, y, z],
            max: [x + 1.0, y + 1.0, z + 1.0],
        }));
    }

    /// Select the first cell that uses `block_id` and fit the camera to it.
    /// Returns false (and records a `go_to_error`) when no map is loaded or
    /// no cell uses the id.
    fn go_to_block(&mut self, block_id: u16) -> bool {
        let found = self
            .loaded
            .as_ref()
            .map(|loaded| find_cell_with_block_id(&loaded.map, block_id));
        match found {
            Some(Some(cell)) => {
                self.go_to_error = None;
                self.select_cell(cell);
                true
            }
            Some(None) => {
                self.go_to_error = Some(format!("No cell uses block ID {block_id}."));
                false
            }
            None => {
                self.go_to_error = Some("Open a map first.".to_string());
                false
            }
        }
    }

    /// Move the selected block one cell in `direction`. The offset is clamped
    /// to the map bounds, but unlike [`Self::select_cell`] the camera is left
    /// untouched so the current view does not jump. Does nothing when no block
    /// is selected.
    fn move_selection(&mut self, direction: SelectionDirection) {
        let Some(cell) = self.selected_cell else {
            return;
        };
        let delta = direction.delta();
        self.selected_cell = Some(clamp_cell([
            cell[0] + delta[0],
            cell[1] + delta[1],
            cell[2] + delta[2],
        ]));
        self.selected_face = None;
    }

    /// Ctrl+arrow keys move the selection along X (left/right) and Z
    /// (up/down level); Ctrl+Shift+Up/Down move along Y (forward/backward).
    /// Plain arrow keys still pan the camera in the 3D view. Ignored while a
    /// text field wants the keyboard.
    fn handle_selection_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (ctrl, shift, left, right, up, down) = ctx.input(|input| {
            (
                input.modifiers.ctrl,
                input.modifiers.shift,
                input.key_pressed(egui::Key::ArrowLeft),
                input.key_pressed(egui::Key::ArrowRight),
                input.key_pressed(egui::Key::ArrowUp),
                input.key_pressed(egui::Key::ArrowDown),
            )
        });
        if !ctrl {
            return;
        }
        let direction = if shift {
            if up {
                Some(SelectionDirection::Forward)
            } else if down {
                Some(SelectionDirection::Backward)
            } else {
                None
            }
        } else if left {
            Some(SelectionDirection::Left)
        } else if right {
            Some(SelectionDirection::Right)
        } else if up {
            Some(SelectionDirection::Up)
        } else if down {
            Some(SelectionDirection::Down)
        } else {
            None
        };
        if let Some(direction) = direction {
            self.move_selection(direction);
        }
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

    /// Save the render mode to the per-user settings file whenever it
    /// changes, so it is restored on the next application start.
    fn persist_render_mode_if_changed(&mut self) {
        if self.render_mode == self.persisted_render_mode {
            return;
        }
        self.persisted_render_mode = self.render_mode;
        if !cfg!(test) {
            crate::settings::save_render_mode(self.render_mode);
        }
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

        self.handle_selection_shortcuts(ctx);
        self.persist_render_mode_if_changed();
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

/// Clamp a cell to the GTA2 map bounds: X/Y in 0..=255, Z (level) in 0..=7.
fn clamp_cell(cell: [i32; 3]) -> [i32; 3] {
    [
        cell[0].clamp(0, 255),
        cell[1].clamp(0, 255),
        cell[2].clamp(0, 7),
    ]
}

/// First cell (lowest y, then x, then z) whose block id equals `block_id`.
fn find_cell_with_block_id(map: &gta2_rs::map::GmpMap, block_id: u16) -> Option<[i32; 3]> {
    for y in 0..256usize {
        for x in 0..256usize {
            let Some(column) = &map.columns[y * 256 + x] else {
                continue;
            };
            for (slot, id) in column.block_ids.iter().enumerate() {
                if *id == block_id {
                    return Some([x as i32, y as i32, i32::from(column.offset) + slot as i32]);
                }
            }
        }
    }
    None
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

/// Build GTA1 point-marker overlays filtered by the enabled marker kinds.
fn marker_overlays(
    gta1: &crate::gta1::Gta1Map,
    enabled: &[bool; crate::render3d::MarkerKind::ALL.len()],
) -> Vec<crate::render3d::MarkerOverlay> {
    use crate::render3d::{MarkerKind, MarkerOverlay};

    let enabled_for = |kind: MarkerKind| {
        MarkerKind::ALL
            .iter()
            .position(|k| *k == kind)
            .and_then(|i| enabled.get(i))
            .copied()
            .unwrap_or(false)
    };

    let mut markers = Vec::new();

    if enabled_for(MarkerKind::Object) || enabled_for(MarkerKind::Car) {
        for object in &gta1.objects {
            let kind = if object.is_car() {
                MarkerKind::Car
            } else {
                MarkerKind::Object
            };
            if !enabled_for(kind) {
                continue;
            }
            markers.push(MarkerOverlay {
                x: i32::from(object.x),
                y: i32::from(object.y),
                z: i32::from(object.z),
                kind,
                label: format!("type {}", object.object_type),
            });
        }
    }

    let spawn =
        |points: &[[u8; 3]], kind: MarkerKind, label: &str, markers: &mut Vec<MarkerOverlay>| {
            if !enabled_for(kind) {
                return;
            }
            for &point in points {
                markers.push(MarkerOverlay {
                    x: i32::from(point[0]),
                    y: i32::from(point[1]),
                    z: i32::from(point[2]),
                    kind,
                    label: label.to_string(),
                });
            }
        };
    spawn(
        &gta1.locations.police,
        MarkerKind::PoliceSpawn,
        "Police",
        &mut markers,
    );
    spawn(
        &gta1.locations.hospital,
        MarkerKind::HospitalSpawn,
        "Hospital",
        &mut markers,
    );
    spawn(
        &gta1.locations.fire,
        MarkerKind::FireSpawn,
        "Fire",
        &mut markers,
    );

    markers
}

/// Build GTA1 route-polyline overlays when routes are enabled.
fn route_overlays(
    gta1: &crate::gta1::Gta1Map,
    enabled: bool,
) -> Vec<crate::render3d::RouteOverlay> {
    use crate::render3d::{RouteKind, RouteOverlay};

    if !enabled {
        return Vec::new();
    }
    gta1.routes
        .iter()
        .map(|route| RouteOverlay {
            points: route
                .vertices
                .iter()
                .map(|v| [i32::from(v[0]), i32::from(v[1]), i32::from(v[2])])
                .collect(),
            kind: if route.is_police() {
                RouteKind::Police
            } else {
                RouteKind::Roadblock(route.route_type)
            },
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
