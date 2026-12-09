//! Grid, axes, bounding box, and line overlays.

use super::*;

pub(super) fn render_grid(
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

pub(super) fn render_axes(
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

pub(super) fn render_bounding_box(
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

pub(super) fn draw_edge(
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

/// Purple rectangular zones, painted over the map. Coordinates are world tiles;
/// `x + width` and `y + height` are exclusive bounds.
pub(super) fn render_zones(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &OrbitCamera,
    zones: &[super::ZoneOverlay],
) {
    const ZONE_PURPLE_RGB: [u8; 3] = [175, 105, 215];

    let [red, green, blue] = ZONE_PURPLE_RGB;
    let fill = egui::Color32::from_rgba_unmultiplied(red, green, blue, 45);
    let stroke_colour = egui::Color32::from_rgba_unmultiplied(red, green, blue, 235);
    let stroke = egui::Stroke::new(1.5, stroke_colour);

    for zone in zones {
        let x0 = zone.x as f32;
        let y0 = zone.y as f32;
        let x1 = x0 + zone.width.max(0) as f32;
        let y1 = y0 + zone.height.max(0) as f32;
        let corners = [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]];

        if let (Some(a), Some(b), Some(c), Some(d)) = (
            project_point(corners[0], camera, rect),
            project_point(corners[1], camera, rect),
            project_point(corners[2], camera, rect),
            project_point(corners[3], camera, rect),
        ) {
            painter.add(egui::Shape::convex_polygon(
                vec![a.screen, b.screen, c.screen, d.screen],
                fill,
                egui::Stroke::NONE,
            ));
        }

        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            draw_edge(painter, rect, camera, [corners[a], corners[b]], stroke);
        }

        if !zone.name.is_empty() {
            let center = [(x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.0];
            if let Some(projected) = project_point(center, camera, rect) {
                painter.text(
                    projected.screen,
                    egui::Align2::CENTER_CENTER,
                    &zone.name,
                    egui::FontId::proportional(11.0),
                    stroke_colour,
                );
            }
        }
    }
}
