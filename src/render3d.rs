//! Simple software projection into egui for cached raw 3D meshes.
//!
//! This module holds the camera, projection, and render entry points; solid
//! shading, style tiles, picking, overlays, and small math helpers live in
//! submodules. No GPU pipeline or external rendering crate is used. Lines are
//! projected to screen coordinates; segments whose endpoints are behind the
//! near plane are skipped. Flat shading sorts triangles by depth instead of
//! using a GPU depth buffer.

use crate::mesh::{Bounds3, FaceKind, Mesh3D, Point3};
use eframe::egui;
use gta2_rs::map::GmpMap;

mod map_view;
mod math;
mod overlay;
mod picking;
mod solid;
mod tiles;

pub(crate) use map_view::{
    render_map_overview_full, render_map_overview_with_zones, render_minimap, MapOverlays,
};
use math::{cross, dot, normalize, sub};
use overlay::{
    draw_edge, render_axes, render_bounding_box, render_compass, render_grid, render_markers,
    render_routes_3d, render_zones,
};
use picking::render_selection_highlight;
#[cfg(test)]
use picking::selection_edges;
pub(crate) use picking::{cell_block_id, pick_cell};
use solid::render_solid_mesh;
use tiles::render_tiles_mesh_with_remap;
pub(crate) use tiles::{atlas_uv, build_style_atlas};
#[cfg(test)]
use tiles::{clip_polygon_near_with_uv, TileViewVertex};

/// Orbit camera around a world-space target. World z is up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Point3,
    pub distance: f32,
    /// Azimuth around world z, in radians.
    pub yaw: f32,
    /// Elevation above the xy plane, in radians.
    pub pitch: f32,
    /// Vertical field of view, in radians.
    pub fov_y: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: [128.0, 128.0, 3.0],
            distance: 180.0,
            // Camera at the +X/+Y corner looking at the map centre, so low
            // x/y (e.g. x:1 y:1) appears at the top of the screen: +X points
            // screen-right, +Y screen-down, like the in-game map.
            yaw: std::f32::consts::PI * 0.25,
            pitch: 0.85,
            fov_y: 45.0_f32.to_radians(),
        }
    }
}

impl OrbitCamera {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn eye(self) -> Point3 {
        let horizontal = self.distance * self.pitch.cos();
        [
            self.target[0] + horizontal * self.yaw.cos(),
            self.target[1] + horizontal * self.yaw.sin(),
            self.target[2] + self.distance * self.pitch.sin(),
        ]
    }

    /// Right / camera-up / forward basis. `forward` points from eye to target.
    pub fn basis(self) -> (Point3, Point3, Point3) {
        let eye = self.eye();
        let forward = normalize(sub(self.target, eye)).unwrap_or([0.0, 0.0, -1.0]);
        let world_up = [0.0, 0.0, 1.0];
        let right = normalize(cross(world_up, forward)).unwrap_or([1.0, 0.0, 0.0]);
        let up = normalize(cross(forward, right)).unwrap_or([0.0, 1.0, 0.0]);
        (right, up, forward)
    }

    pub fn orbit(&mut self, delta: egui::Vec2) {
        self.yaw += delta.x * 0.01;
        self.pitch = (self.pitch - delta.y * 0.01).clamp(-1.54, 1.54);
    }

    pub fn pan(&mut self, delta: egui::Vec2) {
        let (right, up, _) = self.basis();
        let scale = self.distance * 0.002;
        for axis in 0..3 {
            self.target[axis] += (-delta.x * right[axis] - delta.y * up[axis]) * scale;
        }
    }

    /// Pan the camera across the map plane in cardinal map directions,
    /// keeping the target's height unchanged. `x`/`y` are the direction the
    /// *view* travels: positive `x` moves the camera east (+X), positive `y`
    /// south (+Y), so the map content slides the opposite way on screen.
    ///
    /// [`Self::pan`] follows the camera's up vector, which has a vertical
    /// component; keyboard movement uses this instead so the arrow keys
    /// always move the view west/east/north/south — whatever the camera yaw —
    /// rather than lowering or raising it.
    pub fn pan_view(&mut self, x: f32, y: f32) {
        let scale = self.distance * 0.002;
        self.target[0] += x * scale;
        self.target[1] += y * scale;
    }

    pub fn zoom(&mut self, scroll_y: f32) {
        if scroll_y.is_finite() {
            self.distance = (self.distance * (-scroll_y * 0.001).exp()).clamp(0.05, 10_000.0);
        }
    }

    /// Scale zoom by `factor`. `factor > 1` zooms in; `0 < factor < 1`
    /// zooms out. Viewing distance is divided by `factor`.
    pub fn zoom_by_factor(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance / factor).clamp(0.05, 10_000.0);
        }
    }

    pub fn zoom_in(&mut self) {
        self.zoom_by_factor(1.2);
    }

    pub fn zoom_out(&mut self) {
        self.zoom_by_factor(1.0 / 1.2);
    }

    pub fn fit(&mut self, bounds: Option<Bounds3>) {
        let Some(bounds) = bounds else {
            self.target = [0.0; 3];
            self.distance = 1.0;
            return;
        };
        self.target = bounds.center();
        self.distance = (bounds.radius() * 2.8).clamp(1.0, 10_000.0);
    }
}

/// A projected screen point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedVertex {
    pub screen: egui::Pos2,
    /// Distance along camera forward, positive in front of camera.
    pub depth: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    Wireframe,
    Solid,
    Tiles,
    TopDown,
}

impl RenderMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wireframe => "Wireframe",
            Self::Solid => "Solid shaded",
            Self::Tiles => "Tiles",
            Self::TopDown => "Top-down map",
        }
    }

    /// Stable key used in the per-user settings file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wireframe => "wireframe",
            Self::Solid => "solid",
            Self::Tiles => "tiles",
            Self::TopDown => "topdown",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "wireframe" => Some(Self::Wireframe),
            "solid" => Some(Self::Solid),
            "tiles" => Some(Self::Tiles),
            "topdown" => Some(Self::TopDown),
            _ => None,
        }
    }
}

pub fn project_point(
    point: Point3,
    camera: &OrbitCamera,
    rect: egui::Rect,
) -> Option<ProjectedVertex> {
    if !point.iter().all(|value| value.is_finite()) || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return None;
    }

    let view = camera_space(point, *camera);
    let screen = project_view(view, rect, camera.fov_y)?;
    let view_z = view[2];
    Some(ProjectedVertex {
        screen,
        depth: view_z,
    })
}

/// A rectangular zone shown in purple on the map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneOverlay {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub name: String,
}

/// Colour for a GTA1 marker kind, shared by the overview and 3D overlay.
pub fn marker_color(kind: MarkerKind) -> egui::Color32 {
    match kind {
        MarkerKind::Object => egui::Color32::from_rgb(80, 220, 100),
        MarkerKind::Car => egui::Color32::from_rgb(255, 200, 60),
        MarkerKind::PoliceSpawn => egui::Color32::from_rgb(80, 140, 255),
        MarkerKind::HospitalSpawn => egui::Color32::from_rgb(255, 255, 255),
        MarkerKind::FireSpawn => egui::Color32::from_rgb(255, 90, 60),
    }
}

/// Colour for a GTA1 route kind, shared by the overview and 3D overlay.
pub fn route_color(kind: &RouteKind) -> egui::Color32 {
    match kind {
        RouteKind::Police => egui::Color32::from_rgb(255, 60, 60),
        RouteKind::Roadblock(_) => egui::Color32::from_rgb(200, 200, 210),
    }
}

/// Kind of point marker shown on the overview/3D map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    Object,
    Car,
    PoliceSpawn,
    HospitalSpawn,
    FireSpawn,
}

impl MarkerKind {
    pub const ALL: [MarkerKind; 5] = [
        MarkerKind::Object,
        MarkerKind::Car,
        MarkerKind::PoliceSpawn,
        MarkerKind::HospitalSpawn,
        MarkerKind::FireSpawn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MarkerKind::Object => "Objects",
            MarkerKind::Car => "Parked cars",
            MarkerKind::PoliceSpawn => "Police spawns",
            MarkerKind::HospitalSpawn => "Hospital spawns",
            MarkerKind::FireSpawn => "Fire spawns",
        }
    }
}

/// A point marker (object, car, or spawn point) shown on the map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerOverlay {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub kind: MarkerKind,
    pub label: String,
}

/// Kind of route polyline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteKind {
    Police,
    Roadblock(u8),
}

/// A route polyline shown on the map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteOverlay {
    pub points: Vec<[i32; 3]>,
    pub kind: RouteKind,
}

/// Render a cached mesh. Returns the viewport response.
#[cfg(test)]
pub fn render_mesh(ui: &mut egui::Ui, mesh: &Mesh3D, camera: &mut OrbitCamera) -> egui::Response {
    render_mesh_with_mode(ui, mesh, camera, RenderMode::Wireframe).0
}

/// Render a cached mesh, returning the viewport response and source cell under a click.
#[allow(dead_code)] // Public rendering API retained alongside selection-aware rendering.
pub fn render_mesh_with_mode(
    ui: &mut egui::Ui,
    mesh: &Mesh3D,
    camera: &mut OrbitCamera,
    render_mode: RenderMode,
) -> (egui::Response, Option<[i32; 3]>) {
    render_mesh_with_mode_and_selection(ui, mesh, camera, render_mode, None)
}

/// Render a cached mesh with an optional source-cell highlight.
pub fn render_mesh_with_mode_and_selection(
    ui: &mut egui::Ui,
    mesh: &Mesh3D,
    camera: &mut OrbitCamera,
    render_mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
) -> (egui::Response, Option<[i32; 3]>) {
    render_mesh_with_mode_and_selection_and_style(
        ui,
        mesh,
        camera,
        render_mode,
        selected_cell,
        None,
    )
}

pub fn render_mesh_with_mode_and_selection_and_style(
    ui: &mut egui::Ui,
    mesh: &Mesh3D,
    camera: &mut OrbitCamera,
    render_mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
    style_texture: Option<egui::TextureId>,
) -> (egui::Response, Option<[i32; 3]>) {
    render_mesh_with_mode_and_selection_and_style_remapped(
        ui,
        mesh,
        camera,
        render_mode,
        selected_cell,
        style_texture,
        None,
    )
}

pub fn render_mesh_with_mode_and_selection_and_style_remapped(
    ui: &mut egui::Ui,
    mesh: &Mesh3D,
    camera: &mut OrbitCamera,
    render_mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
    style_texture: Option<egui::TextureId>,
    tile_remap: Option<&dyn Fn(u16) -> u16>,
) -> (egui::Response, Option<[i32; 3]>) {
    render_mesh_with_mode_and_selection_and_style_remapped_and_zones(
        ui,
        mesh,
        camera,
        render_mode,
        selected_cell,
        style_texture,
        tile_remap,
        &[],
        None,
    )
}

/// `map` feeds the selection-highlight edge culling: in Solid/Tiles an edge
/// of the selection box is only drawn when an adjacent face faces the camera
/// and is not buried in solid material there (partial blocks only cover
/// their sub-rect of the cell). `None` falls back to camera-facing faces
/// only.
#[allow(clippy::too_many_arguments)]
pub fn render_mesh_with_mode_and_selection_and_style_remapped_and_zones(
    ui: &mut egui::Ui,
    mesh: &Mesh3D,
    camera: &mut OrbitCamera,
    render_mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
    style_texture: Option<egui::TextureId>,
    tile_remap: Option<&dyn Fn(u16) -> u16>,
    zones: &[ZoneOverlay],
    map: Option<&GmpMap>,
) -> (egui::Response, Option<[i32; 3]>) {
    render_mesh_with_overlays(
        ui,
        mesh,
        camera,
        render_mode,
        selected_cell,
        style_texture,
        tile_remap,
        zones,
        map,
        &[],
        &[],
    )
}

/// Full 3D render with zones plus GTA1 point markers and route polylines.
#[allow(clippy::too_many_arguments)]
pub fn render_mesh_with_overlays(
    ui: &mut egui::Ui,
    mesh: &Mesh3D,
    camera: &mut OrbitCamera,
    render_mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
    style_texture: Option<egui::TextureId>,
    tile_remap: Option<&dyn Fn(u16) -> u16>,
    zones: &[ZoneOverlay],
    map: Option<&GmpMap>,
    markers: &[MarkerOverlay],
    routes: &[RouteOverlay],
) -> (egui::Response, Option<[i32; 3]>) {
    let available = ui.available_size();
    let size = egui::vec2(available.x.max(320.0), available.y.max(240.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let response_enabled = response.enabled();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Image,
            response_enabled,
            "3D map; click a rendered block; keyboard movement and zoom controls",
        )
    });
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(24, 27, 33));
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(55, 61, 72)),
        egui::StrokeKind::Inside,
    );

    // Interaction.
    let drag = response.drag_delta();
    if response.dragged_by(egui::PointerButton::Primary) {
        camera.orbit(drag);
    }
    if response.dragged_by(egui::PointerButton::Secondary)
        || response.dragged_by(egui::PointerButton::Middle)
    {
        camera.pan(drag);
    }
    if response.clicked() {
        response.request_focus();
    }

    let viewport_active = response.hovered() || response.has_focus();
    if viewport_active {
        // Egui reports pinch gestures and ctrl/trackpad zoom as `zoom_delta`.
        // Use it instead of also consuming scroll for the same gesture.
        let scroll_y = ui.input(|input| input.smooth_scroll_delta().y);
        let zoom_delta = ui.input(|input| input.zoom_delta());
        if zoom_delta.is_finite() && (zoom_delta - 1.0).abs() > f32::EPSILON {
            camera.zoom_by_factor(zoom_delta);
        } else {
            camera.zoom(scroll_y);
        }

        // Arrow keys move the view across the ground plane in cardinal map
        // directions: left = west (-X), right = east (+X), up = north (-Y),
        // down = south (+Y), so the map slides the opposite way on screen.
        // `pan_view` keeps the camera height, so the movement travels
        // through the map instead of lowering or raising it. Ctrl+arrows are
        // excluded here: they move the block selection instead (handled at
        // app level).
        const ARROW_STEP: f32 = 32.0;
        let (left, right, up, down, zoom_in_key, zoom_out_key, fit_key, reset_key) =
            ui.input(|input| {
                let plain_arrows = !input.modifiers.ctrl;
                (
                    plain_arrows && input.key_pressed(egui::Key::ArrowLeft),
                    plain_arrows && input.key_pressed(egui::Key::ArrowRight),
                    plain_arrows && input.key_pressed(egui::Key::ArrowUp),
                    plain_arrows && input.key_pressed(egui::Key::ArrowDown),
                    input.key_pressed(egui::Key::Plus) || input.key_pressed(egui::Key::Equals),
                    input.key_pressed(egui::Key::Minus),
                    input.key_pressed(egui::Key::F),
                    input.key_pressed(egui::Key::R),
                )
            });
        if left {
            camera.pan_view(-ARROW_STEP, 0.0);
        }
        if right {
            camera.pan_view(ARROW_STEP, 0.0);
        }
        if up {
            camera.pan_view(0.0, -ARROW_STEP);
        }
        if down {
            camera.pan_view(0.0, ARROW_STEP);
        }
        if zoom_in_key {
            camera.zoom_in();
        }
        if zoom_out_key {
            camera.zoom_out();
        }
        if fit_key {
            camera.fit(mesh.bounds);
        }
        if reset_key {
            camera.reset();
            camera.fit(mesh.bounds);
        }
    }
    if response.double_clicked() {
        camera.fit(mesh.bounds);
    }

    let picked_cell = if response.clicked() {
        response
            .interact_pointer_pos()
            .and_then(|screen| pick_cell(mesh, camera, rect, screen))
    } else {
        None
    };

    render_grid(&painter, mesh.bounds, camera, rect);
    render_bounding_box(&painter, mesh.bounds, camera, rect);

    match render_mode {
        RenderMode::Wireframe => {
            let mesh_color = egui::Color32::from_rgb(220, 230, 240);
            for edge in &mesh.edges {
                draw_edge(
                    &painter,
                    rect,
                    camera,
                    [edge.a, edge.b],
                    stroke_for_face(edge.face, mesh_color),
                );
            }
        }
        RenderMode::Solid => render_solid_mesh(&painter, rect, mesh, camera),
        RenderMode::Tiles => {
            if let Some(texture_id) = style_texture {
                render_tiles_mesh_with_remap(&painter, rect, mesh, camera, texture_id, tile_remap);
            } else {
                render_solid_mesh(&painter, rect, mesh, camera);
                painter.text(
                    rect.center_top() + egui::vec2(0.0, 32.0),
                    egui::Align2::CENTER_TOP,
                    "Open Style… to render correct tiles",
                    egui::FontId::proportional(16.0),
                    egui::Color32::from_rgb(255, 225, 85),
                );
            }
        }
        // Top-down maps are rendered by `render_map_overview`, not the 3D pipeline.
        RenderMode::TopDown => {}
    }
    render_zones(&painter, rect, camera, zones);
    render_routes_3d(&painter, rect, camera, routes);
    render_markers(&painter, rect, camera, markers);
    render_axes(&painter, camera, rect, selected_cell);
    if let Some(cell) = selected_cell {
        render_selection_highlight(&painter, rect, camera, cell, render_mode, map);
    }
    render_compass(&painter, rect, camera);

    if mesh.edges.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if mesh.cells == 0 {
                "Map has no occupied cells."
            } else if mesh.skipped_cells > 0 {
                "No drawn faces; some referenced cells could not be read."
            } else {
                "Map has no drawn faces."
            },
            egui::FontId::proportional(16.0),
            egui::Color32::from_rgb(175, 185, 200),
        );
    }

    (response, picked_cell)
}

pub fn face_color(face: FaceKind) -> egui::Color32 {
    match face {
        FaceKind::Left => egui::Color32::from_rgb(105, 170, 235),
        FaceKind::Right => egui::Color32::from_rgb(70, 145, 220),
        FaceKind::Top => egui::Color32::from_rgb(120, 210, 150),
        FaceKind::Bottom => egui::Color32::from_rgb(70, 150, 110),
        FaceKind::Lid => egui::Color32::from_rgb(235, 215, 120),
        FaceKind::DiagonalLeft => egui::Color32::from_rgb(200, 130, 230),
        FaceKind::DiagonalRight => egui::Color32::from_rgb(175, 105, 215),
        FaceKind::DiagonalLid => egui::Color32::from_rgb(235, 170, 110),
    }
}

fn stroke_for_face(face: FaceKind, base: egui::Color32) -> egui::Stroke {
    let colour = face_color(face).lerp_to_gamma(base, 0.45);
    egui::Stroke::new(0.65, colour)
}

const NEAR: f32 = 0.001;

fn camera_space(point: Point3, camera: OrbitCamera) -> Point3 {
    let relative = sub(point, camera.eye());
    let (right, up, forward) = camera.basis();
    [
        dot(relative, right),
        dot(relative, up),
        dot(relative, forward),
    ]
}

fn project_view(view: Point3, rect: egui::Rect, fov_y: f32) -> Option<egui::Pos2> {
    if !view.iter().all(|value| value.is_finite()) || view[2] <= NEAR {
        return None;
    }
    let focal = rect.height() * 0.5 / (fov_y * 0.5).tan();
    let center = rect.center();
    let screen = egui::pos2(
        center.x + focal * view[0] / view[2],
        center.y - focal * view[1] / view[2],
    );
    if screen.x.is_finite() && screen.y.is_finite() {
        Some(screen)
    } else {
        None
    }
}

/// Clip a polygon in camera space against `view_z >= NEAR`.
fn clip_polygon_near(input: &[Point3]) -> Vec<Point3> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut previous = *input.last().unwrap();
    let mut previous_inside = previous[2] >= NEAR;
    for &current in input {
        let current_inside = current[2] >= NEAR;
        if current_inside != previous_inside {
            let denominator = current[2] - previous[2];
            if denominator.abs() > f32::EPSILON {
                let t = ((NEAR - previous[2]) / denominator).clamp(0.0, 1.0);
                let intersection = [
                    previous[0] + (current[0] - previous[0]) * t,
                    previous[1] + (current[1] - previous[1]) * t,
                    previous[2] + (current[2] - previous[2]) * t,
                ];
                output.push(intersection);
            }
        }
        if current_inside {
            output.push(current);
        }
        previous = current;
        previous_inside = current_inside;
    }
    output
}

fn face_intensity(world: [Point3; 3]) -> f32 {
    let normal = normalize(cross(sub(world[1], world[0]), sub(world[2], world[0])))
        .unwrap_or([0.0, 0.0, 1.0]);
    let light = normalize([-0.4, -0.5, 1.0]).unwrap_or([0.0, 0.0, 1.0]);
    (0.42 + 0.58 * dot(normal, light).max(0.0)).clamp(0.0, 1.0)
}

fn shaded_face_color(face: FaceKind, world: [Point3; 3]) -> egui::Color32 {
    scale_color(face_color(face), face_intensity(world))
}

/// Tiles keep the colours from the style file; only brightness is shaded so
/// the face palette does not tint the texture (for example, purple diagonals).
fn shaded_tile_color(world: [Point3; 3]) -> egui::Color32 {
    scale_color(egui::Color32::WHITE, face_intensity(world))
}

fn scale_color(color: egui::Color32, factor: f32) -> egui::Color32 {
    let rgba = color.to_srgba_unmultiplied();
    let channel = |value: u8| ((f32::from(value) * factor).round() as u8).clamp(0, 255);
    egui::Color32::from_rgba_unmultiplied(
        channel(rgba[0]),
        channel(rgba[1]),
        channel(rgba[2]),
        rgba[3],
    )
}

#[cfg(test)]
mod tests;
