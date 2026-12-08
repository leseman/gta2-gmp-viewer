//! Simple software projection into egui for cached raw 3D meshes.
//!
//! No GPU pipeline or external rendering crate is used. Lines are projected to
//! screen coordinates; segments whose endpoints are behind the near plane are
//! skipped in this phase. Flat shading would require explicit painter sorting
//! or GPU depth testing and is intentionally not approximated.

use crate::mesh::{Bounds3, FaceKind, Mesh3D, Point3};
use eframe::egui;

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
            yaw: std::f32::consts::PI * 1.25,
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

    /// Pan across the map plane, keeping the target's height unchanged.
    ///
    /// [`Self::pan`] follows the camera's up vector, which has a vertical
    /// component; keyboard movement uses this instead so arrow keys travel
    /// through the map rather than lowering or raising it.
    pub fn pan_ground(&mut self, delta: egui::Vec2) {
        let (right, _, forward) = self.basis();
        let right = normalize([right[0], right[1], 0.0]).unwrap_or([1.0, 0.0, 0.0]);
        let forward = normalize([forward[0], forward[1], 0.0]).unwrap_or([0.0, 1.0, 0.0]);
        let scale = self.distance * 0.002;
        for axis in 0..2 {
            self.target[axis] += (-delta.x * right[axis] - delta.y * forward[axis]) * scale;
        }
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
}

impl RenderMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wireframe => "Wireframe",
            Self::Solid => "Solid shaded",
            Self::Tiles => "Tiles",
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

        // Arrow keys move the map across the ground plane. `pan_ground` keeps
        // the camera height, so up/down travel through the map instead of
        // lowering or raising it.
        const ARROW_STEP: f32 = 32.0;
        let (left, right, up, down, zoom_in_key, zoom_out_key, fit_key, reset_key) =
            ui.input(|input| {
                (
                    input.key_pressed(egui::Key::ArrowLeft),
                    input.key_pressed(egui::Key::ArrowRight),
                    input.key_pressed(egui::Key::ArrowUp),
                    input.key_pressed(egui::Key::ArrowDown),
                    input.key_pressed(egui::Key::Plus) || input.key_pressed(egui::Key::Equals),
                    input.key_pressed(egui::Key::Minus),
                    input.key_pressed(egui::Key::F),
                    input.key_pressed(egui::Key::R),
                )
            });
        let mut arrow_delta = egui::Vec2::ZERO;
        if left {
            arrow_delta.x -= ARROW_STEP;
        }
        if right {
            arrow_delta.x += ARROW_STEP;
        }
        if up {
            arrow_delta.y -= ARROW_STEP;
        }
        if down {
            arrow_delta.y += ARROW_STEP;
        }
        if arrow_delta != egui::Vec2::ZERO {
            camera.pan_ground(arrow_delta);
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
    render_axes(&painter, mesh.bounds, camera, rect);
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
                render_tiles_mesh(&painter, rect, mesh, camera, texture_id);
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
    }
    if let Some(cell) = selected_cell {
        render_selection_highlight(&painter, rect, camera, cell);
    }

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

struct SolidTriangle {
    points: [egui::Pos2; 3],
    depth: f32,
    color: egui::Color32,
}

fn render_solid_mesh(
    painter: &egui::Painter,
    rect: egui::Rect,
    mesh: &Mesh3D,
    camera: &OrbitCamera,
) {
    let mut triangles = Vec::new();
    for (triangle_index, source_indices) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let mut world = [[0.0; 3]; 3];
        let mut view = [[0.0; 3]; 3];
        let mut valid = true;
        for corner in 0..3 {
            let Some(vertex) = mesh.vertices.get(source_indices[corner] as usize) else {
                valid = false;
                break;
            };
            world[corner] = vertex.position;
            view[corner] = camera_space(vertex.position, *camera);
        }
        if !valid {
            continue;
        }

        let clipped = clip_polygon_near(&view);
        if clipped.len() < 3 {
            continue;
        }
        let mut screen_polygon = Vec::with_capacity(clipped.len());
        let mut depths = Vec::with_capacity(clipped.len());
        let mut projected_ok = true;
        for point in &clipped {
            if let Some(screen) = project_view(*point, rect, camera.fov_y) {
                screen_polygon.push(screen);
                depths.push(point[2]);
            } else {
                projected_ok = false;
                break;
            }
        }
        if !projected_ok || screen_polygon.len() < 3 {
            continue;
        }

        let face = mesh
            .triangle_faces
            .get(triangle_index)
            .copied()
            .unwrap_or(FaceKind::Lid);
        let color = shaded_face_color(face, world);
        let average_depth = depths.iter().sum::<f32>() / depths.len() as f32;
        for corner in 1..screen_polygon.len() - 1 {
            triangles.push(SolidTriangle {
                points: [
                    screen_polygon[0],
                    screen_polygon[corner],
                    screen_polygon[corner + 1],
                ],
                depth: average_depth,
                color,
            });
        }
    }

    // No GPU depth buffer: paint far triangles first. Correctly rendering
    // intersecting surfaces would require GPU depth testing.
    triangles.sort_by(|a, b| {
        b.depth
            .partial_cmp(&a.depth)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for triangle in triangles {
        painter.add(egui::Shape::convex_polygon(
            triangle.points.to_vec(),
            triangle.color,
            egui::Stroke::NONE,
        ));
    }
}

#[derive(Clone, Copy)]
struct TileViewVertex {
    view: Point3,
    uv: [f32; 2],
}

struct TileTriangle {
    points: [egui::Pos2; 3],
    uvs: [egui::Pos2; 3],
    depth: f32,
    color: egui::Color32,
}

fn render_tiles_mesh(
    painter: &egui::Painter,
    rect: egui::Rect,
    mesh: &Mesh3D,
    camera: &OrbitCamera,
    texture_id: egui::TextureId,
) {
    let mut triangles = Vec::new();
    for (triangle_index, source_indices) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let tile_id = mesh
            .triangle_tile_ids
            .get(triangle_index)
            .copied()
            .unwrap_or(0);
        if tile_id == 0 || usize::from(tile_id) >= usize::from(crate::mesh::TILE_COUNT) {
            continue;
        }

        let mut world = [[0.0; 3]; 3];
        let mut view = [[0.0; 3]; 3];
        let mut valid = true;
        for corner in 0..3 {
            let Some(vertex) = mesh.vertices.get(source_indices[corner] as usize) else {
                valid = false;
                break;
            };
            world[corner] = vertex.position;
            view[corner] = camera_space(vertex.position, *camera);
        }
        if !valid {
            continue;
        }

        let source_uvs = mesh.triangle_uvs.get(triangle_index).copied().unwrap_or([
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
        ]);
        let input = [
            TileViewVertex {
                view: view[0],
                uv: source_uvs[0],
            },
            TileViewVertex {
                view: view[1],
                uv: source_uvs[1],
            },
            TileViewVertex {
                view: view[2],
                uv: source_uvs[2],
            },
        ];
        let clipped = clip_polygon_near_with_uv(&input);
        if clipped.len() < 3 {
            continue;
        }

        let mut screen_polygon = Vec::with_capacity(clipped.len());
        let mut projected_ok = true;
        for point in &clipped {
            if let Some(screen) = project_view(point.view, rect, camera.fov_y) {
                screen_polygon.push((screen, point.uv));
            } else {
                projected_ok = false;
                break;
            }
        }
        if !projected_ok || screen_polygon.len() < 3 {
            continue;
        }

        let color = shaded_tile_color(world);
        for corner in 1..screen_polygon.len() - 1 {
            let output_view = [
                clipped[0].view,
                clipped[corner].view,
                clipped[corner + 1].view,
            ];
            let average_depth = output_view.iter().map(|point| point[2]).sum::<f32>() / 3.0;
            let output_uvs = [
                screen_polygon[0].1,
                screen_polygon[corner].1,
                screen_polygon[corner + 1].1,
            ];
            triangles.push(TileTriangle {
                points: [
                    screen_polygon[0].0,
                    screen_polygon[corner].0,
                    screen_polygon[corner + 1].0,
                ],
                uvs: output_uvs.map(|uv| atlas_uv(tile_id, uv[0], uv[1])),
                depth: average_depth,
                color,
            });
        }
    }

    // No GPU depth buffer: paint far triangles first. Source order within
    // equal depths remains stable, matching the solid renderer's contract.
    triangles.sort_by(|a, b| {
        b.depth
            .partial_cmp(&a.depth)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut emesh = egui::Mesh::with_texture(texture_id);
    for triangle in triangles {
        let base = emesh.vertices.len() as u32;
        for corner in 0..3 {
            emesh.vertices.push(egui::epaint::Vertex {
                pos: triangle.points[corner],
                uv: triangle.uvs[corner],
                color: triangle.color,
            });
        }
        emesh.add_triangle(base, base + 1, base + 2);
    }
    painter.add(egui::Shape::mesh(emesh));
}

fn clip_polygon_near_with_uv(input: &[TileViewVertex]) -> Vec<TileViewVertex> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut previous = *input.last().unwrap();
    let mut previous_inside = previous.view[2] >= NEAR;
    for &current in input {
        let current_inside = current.view[2] >= NEAR;
        if current_inside != previous_inside {
            let denominator = current.view[2] - previous.view[2];
            if denominator.abs() > f32::EPSILON {
                let t = ((NEAR - previous.view[2]) / denominator).clamp(0.0, 1.0);
                let mut intersection = previous;
                for axis in 0..3 {
                    intersection.view[axis] =
                        previous.view[axis] + (current.view[axis] - previous.view[axis]) * t;
                }
                intersection.uv[0] = previous.uv[0] + (current.uv[0] - previous.uv[0]) * t;
                intersection.uv[1] = previous.uv[1] + (current.uv[1] - previous.uv[1]) * t;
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

pub(crate) const TILE_PX: usize = 64;
pub(crate) const ATLAS_COLS: usize = 32;
pub(crate) const ATLAS_ROWS: usize = 32;
pub(crate) const ATLAS_WIDTH: usize = TILE_PX * ATLAS_COLS;
pub(crate) const ATLAS_HEIGHT: usize = TILE_PX * ATLAS_ROWS;
pub(crate) const TILE_UV_LO: f32 = 0.5;
pub(crate) const TILE_UV_HI: f32 = 63.4999;

pub fn build_style_atlas(
    ctx: &egui::Context,
    tiles: &[gta2_rs::sty::StyTile],
    name: impl Into<String>,
) -> egui::TextureHandle {
    let mut rgba = vec![0u8; ATLAS_WIDTH * ATLAS_HEIGHT * 4];
    for (tile_id, tile) in tiles
        .iter()
        .enumerate()
        .take(usize::from(crate::mesh::TILE_COUNT))
    {
        let destination_x = (tile_id % ATLAS_COLS) * TILE_PX;
        let destination_y = (tile_id / ATLAS_COLS) * TILE_PX;
        let width = usize::from(tile.width).min(TILE_PX);
        let height = usize::from(tile.height).min(TILE_PX);
        let source_width = usize::from(tile.width);
        for y in 0..height {
            let source = y * source_width * 4;
            let destination = ((destination_y + y) * ATLAS_WIDTH + destination_x) * 4;
            let copy_len = width * 4;
            if source + copy_len <= tile.pixels.len() {
                rgba[destination..destination + copy_len]
                    .copy_from_slice(&tile.pixels[source..source + copy_len]);
            }
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([ATLAS_WIDTH, ATLAS_HEIGHT], &rgba);
    ctx.load_texture(name.into(), image, egui::TextureOptions::NEAREST)
}

pub(crate) fn atlas_uv(tile_id: u16, u: f32, v: f32) -> egui::Pos2 {
    let tile_index = usize::from(tile_id);
    let col = (tile_index % ATLAS_COLS) as f32;
    let row = (tile_index / ATLAS_COLS) as f32;
    let span = TILE_UV_HI - TILE_UV_LO;
    egui::pos2(
        (col * TILE_PX as f32 + TILE_UV_LO + u * span) / ATLAS_WIDTH as f32,
        (row * TILE_PX as f32 + TILE_UV_LO + v * span) / ATLAS_HEIGHT as f32,
    )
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

fn render_selection_highlight(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &OrbitCamera,
    cell: [i32; 3],
) {
    let stroke = egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 225, 85));
    for [a, b] in selection_edges(cell) {
        draw_edge(painter, rect, camera, [a, b], stroke);
    }
}

fn selection_edges(cell: [i32; 3]) -> [[Point3; 2]; 12] {
    let [x, y, z] = cell;
    let x = x as f32;
    let y = y as f32;
    let z = z as f32;
    let corners = [
        [x, y, z],
        [x + 1.0, y, z],
        [x + 1.0, y + 1.0, z],
        [x, y + 1.0, z],
        [x, y, z + 1.0],
        [x + 1.0, y, z + 1.0],
        [x + 1.0, y + 1.0, z + 1.0],
        [x, y + 1.0, z + 1.0],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    edges.map(|(a, b)| [corners[a], corners[b]])
}

/// Pick the nearest rendered source cell under `screen`.
pub fn pick_cell(
    mesh: &Mesh3D,
    camera: &OrbitCamera,
    rect: egui::Rect,
    screen: egui::Pos2,
) -> Option<[i32; 3]> {
    let mut best: Option<(f32, [i32; 3])> = None;

    for (triangle_index, source_indices) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let mut view = [[0.0; 3]; 3];
        let mut complete = true;
        for corner in 0..3 {
            let Some(vertex) = mesh.vertices.get(source_indices[corner] as usize) else {
                complete = false;
                break;
            };
            view[corner] = camera_space(vertex.position, *camera);
        }
        if !complete {
            continue;
        }
        let clipped = clip_polygon_near(&view);
        if clipped.len() < 3 {
            continue;
        }
        let mut polygon = Vec::with_capacity(clipped.len());
        let mut projection_ok = true;
        for point in &clipped {
            if let Some(projected) = project_view(*point, rect, camera.fov_y) {
                polygon.push(projected);
            } else {
                projection_ok = false;
                break;
            }
        }
        if !projection_ok || polygon.len() < 3 {
            continue;
        }

        let mut contained = false;
        let mut triangle_depth = f32::INFINITY;
        for output in 1..polygon.len() - 1 {
            let triangle = [polygon[0], polygon[output], polygon[output + 1]];
            if point_in_triangle_2d(screen, triangle) {
                contained = true;
                let output_view = [clipped[0], clipped[output], clipped[output + 1]];
                triangle_depth = output_view.iter().map(|point| point[2]).sum::<f32>()
                    / output_view.len() as f32;
                break;
            }
        }
        if !contained {
            continue;
        }
        let cell = mesh
            .triangle_cells
            .get(triangle_index)
            .copied()
            .unwrap_or([0; 3]);
        match best {
            Some((old_depth, _)) if old_depth <= triangle_depth => {}
            _ => best = Some((triangle_depth, cell)),
        }
    }

    best.map(|(_, cell)| cell)
}

fn point_in_triangle_2d(point: egui::Pos2, triangle: [egui::Pos2; 3]) -> bool {
    let sign = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| {
        (a.x - c.x) * (b.y - c.y) - (b.x - c.x) * (a.y - c.y)
    };
    let d1 = sign(point, triangle[0], triangle[1]);
    let d2 = sign(point, triangle[1], triangle[2]);
    let d3 = sign(point, triangle[2], triangle[0]);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

fn render_grid(
    painter: &egui::Painter,
    bounds: Option<Bounds3>,
    camera: &OrbitCamera,
    rect: egui::Rect,
) {
    let center = bounds.map(Bounds3::center).unwrap_or([0.0; 3]);
    let extent = bounds.map(Bounds3::extent).unwrap_or([32.0; 3]);
    let span = extent[0].max(extent[1]).clamp(8.0, 256.0);
    let half = (span * 0.5).ceil() as i32;
    let origin_x = center[0].floor() as i32;
    let origin_y = center[1].floor() as i32;
    let z = bounds.map(|b| b.min[2]).unwrap_or(0.0);
    let grid_colour = egui::Stroke::new(0.5, egui::Color32::from_rgb(48, 54, 64));

    for step in -half..=half {
        if step % 8 != 0 {
            continue;
        }
        let x = (origin_x + step) as f32;
        let y = (origin_y + step) as f32;
        let x_limit = origin_x as f32 + half as f32;
        let y_limit = origin_y as f32 + half as f32;
        let x_min = origin_x as f32 - half as f32;
        let y_min = origin_y as f32 - half as f32;
        draw_edge(
            painter,
            rect,
            camera,
            [[x, y_min, z], [x, y_limit, z]],
            grid_colour,
        );
        draw_edge(
            painter,
            rect,
            camera,
            [[x_min, y, z], [x_limit, y, z]],
            grid_colour,
        );
    }
}

fn render_axes(
    painter: &egui::Painter,
    bounds: Option<Bounds3>,
    camera: &OrbitCamera,
    rect: egui::Rect,
) {
    let origin = bounds.map(Bounds3::center).unwrap_or([0.0; 3]);
    let length = bounds.map(|b| b.radius() * 0.35).unwrap_or(8.0).max(4.0);
    let axes = [
        (
            [origin[0] + length, origin[1], origin[2]],
            egui::Color32::from_rgb(230, 90, 90),
        ),
        (
            [origin[0], origin[1] + length, origin[2]],
            egui::Color32::from_rgb(100, 220, 110),
        ),
        (
            [origin[0], origin[1], origin[2] + length],
            egui::Color32::from_rgb(100, 150, 245),
        ),
    ];
    for (end, color) in axes {
        draw_edge(
            painter,
            rect,
            camera,
            [origin, end],
            egui::Stroke::new(1.2, color),
        );
    }
}

fn render_bounding_box(
    painter: &egui::Painter,
    bounds: Option<Bounds3>,
    camera: &OrbitCamera,
    rect: egui::Rect,
) {
    let Some(bounds) = bounds else { return };
    let min = bounds.min;
    let max = bounds.max;
    let corners = [
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let stroke = egui::Stroke::new(0.6, egui::Color32::from_rgb(90, 100, 115));
    for (a, b) in edges {
        draw_edge(painter, rect, camera, [corners[a], corners[b]], stroke);
    }
}

fn draw_edge(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &OrbitCamera,
    points: [Point3; 2],
    stroke: egui::Stroke,
) {
    let a = project_point(points[0], camera, rect);
    let b = project_point(points[1], camera, rect);
    if let (Some(a), Some(b)) = (a, b) {
        painter.line_segment([a.screen, b.screen], stroke);
    }
}

fn sub(a: Point3, b: Point3) -> Point3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point3, b: Point3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point3, b: Point3) -> Point3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(value: Point3) -> Option<Point3> {
    let length = dot(value, value).sqrt();
    if length.is_finite() && length > 0.0001 {
        Some([value[0] / length, value[1] / length, value[2] / length])
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
