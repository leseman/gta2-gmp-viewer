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

pub fn project_point(
    point: Point3,
    camera: &OrbitCamera,
    rect: egui::Rect,
) -> Option<ProjectedVertex> {
    if !point.iter().all(|value| value.is_finite()) || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return None;
    }

    let relative = sub(point, camera.eye());
    let (right, up, forward) = camera.basis();
    let view_x = dot(relative, right);
    let view_y = dot(relative, up);
    let view_z = dot(relative, forward);
    const NEAR: f32 = 0.001;
    if !view_z.is_finite() || view_z <= NEAR {
        return None;
    }

    let focal = rect.height() * 0.5 / (camera.fov_y * 0.5).tan();
    let center = rect.center();
    let screen = egui::pos2(
        center.x + focal * view_x / view_z,
        center.y - focal * view_y / view_z,
    );
    if !screen.x.is_finite() || !screen.y.is_finite() || !view_z.is_finite() {
        return None;
    }
    Some(ProjectedVertex {
        screen,
        depth: view_z,
    })
}

/// Render a cached mesh. Returns the viewport response.
pub fn render_mesh(ui: &mut egui::Ui, mesh: &Mesh3D, camera: &mut OrbitCamera) -> egui::Response {
    let available = ui.available_size();
    let size = egui::vec2(available.x.max(320.0), available.y.max(240.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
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

        // Arrow keys move the map in screen-space directions. `OrbitCamera::pan`
        // takes drag-style deltas, so pressing an arrow moves the map that way.
        const ARROW_STEP: f32 = 32.0;
        let (left, right, up, down, zoom_in_key, zoom_out_key) = ui.input(|input| {
            (
                input.key_pressed(egui::Key::ArrowLeft),
                input.key_pressed(egui::Key::ArrowRight),
                input.key_pressed(egui::Key::ArrowUp),
                input.key_pressed(egui::Key::ArrowDown),
                input.key_pressed(egui::Key::Plus) || input.key_pressed(egui::Key::Equals),
                input.key_pressed(egui::Key::Minus),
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
            camera.pan(arrow_delta);
        }
        if zoom_in_key {
            camera.zoom_in();
        }
        if zoom_out_key {
            camera.zoom_out();
        }
    }
    if response.double_clicked() {
        camera.fit(mesh.bounds);
    }

    render_grid(&painter, mesh.bounds, camera, rect);
    render_axes(&painter, mesh.bounds, camera, rect);
    render_bounding_box(&painter, mesh.bounds, camera, rect);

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

    let stats = mesh.stats();
    let heading = format!(
        "{} triangles · {} edges · {} cells",
        stats.triangles, stats.edges, stats.cells
    );
    painter.text(
        rect.left_top() + egui::vec2(12.0, 12.0),
        egui::Align2::LEFT_TOP,
        heading,
        egui::FontId::monospace(12.0),
        egui::Color32::from_rgb(190, 200, 215),
    );
    painter.text(
        rect.left_bottom() + egui::vec2(12.0, -12.0),
        egui::Align2::LEFT_BOTTOM,
        "Left drag orbit · right/middle drag pan · scroll/pinch zoom · +/- zoom · arrows move · double-click fit",
        egui::FontId::proportional(12.0),
        egui::Color32::from_rgb(140, 150, 165),
    );

    if mesh.edges.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if mesh.cells == 0 {
                "Map has no occupied cells."
            } else if mesh.skipped_cells > 0 {
                "No supported full-block faces; special slopes arrive in the next phase."
            } else {
                "Map has no drawn faces."
            },
            egui::FontId::proportional(16.0),
            egui::Color32::from_rgb(175, 185, 200),
        );
    }

    response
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
