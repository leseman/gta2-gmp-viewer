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

/// Compact world XYZ tripod at the selected block's centre. Nothing is drawn
/// without a selection: a tripod parked at the map centre reads as stray lines
/// running through the geometry, and the corner compass already answers which
/// way the map faces.
pub(super) fn render_axes(
    painter: &egui::Painter,
    camera: &OrbitCamera,
    rect: egui::Rect,
    selected_cell: Option<[i32; 3]>,
) {
    let Some(cell) = selected_cell else { return };
    let origin = [
        cell[0] as f32 + 0.5,
        cell[1] as f32 + 0.5,
        cell[2] as f32 + 0.5,
    ];
    let Some(origin_screen) = project_point(origin, camera, rect).map(|point| point.screen) else {
        return;
    };

    // Keep a roughly constant apparent size (about 50 px at the default FOV)
    // so the tripod marks the selection instead of spanning the whole map.
    let length = (camera.distance * 0.05).clamp(0.25, 20.0);
    let axes = [
        ([1.0, 0.0, 0.0], "X", egui::Color32::from_rgb(230, 90, 90)),
        ([0.0, 1.0, 0.0], "Y", egui::Color32::from_rgb(100, 220, 110)),
        ([0.0, 0.0, 1.0], "Z", egui::Color32::from_rgb(100, 150, 245)),
    ];

    painter.circle_filled(origin_screen, 2.5, egui::Color32::from_rgb(220, 230, 240));
    for (direction, label, color) in axes {
        let end = [
            origin[0] + direction[0] * length,
            origin[1] + direction[1] * length,
            origin[2] + direction[2] * length,
        ];
        let Some(end_screen) = project_point(end, camera, rect).map(|point| point.screen) else {
            continue;
        };
        let screen_axis = end_screen - origin_screen;
        if screen_axis.length_sq() < 4.0 {
            continue; // points at the camera; no useful direction on screen
        }
        painter.line_segment([origin_screen, end_screen], egui::Stroke::new(2.0, color));
        painter.circle_filled(end_screen, 3.0, color);
        painter.text(
            end_screen + screen_axis.normalized() * 9.0,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.0),
            color,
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

/// Compact cardinal compass in the top-right corner of the viewport. North is
/// world `-Y`; the dial follows the camera's yaw. A Blender-style XYZ gizmo is
/// not useful in a read-only viewer, but a north reference still is while
/// orbiting.
pub(super) fn render_compass(painter: &egui::Painter, rect: egui::Rect, camera: &OrbitCamera) {
    const RADIUS: f32 = 26.0;
    const MARGIN: f32 = 20.0;
    let center = rect.right_top() + egui::vec2(-(RADIUS + MARGIN), RADIUS + MARGIN);

    painter.circle_filled(
        center,
        RADIUS + 14.0,
        egui::Color32::from_rgba_unmultiplied(24, 27, 33, 200),
    );
    painter.circle_stroke(
        center,
        RADIUS + 14.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(55, 61, 72)),
    );

    let directions = [
        ([0.0, -1.0, 0.0], "N", true),
        ([1.0, 0.0, 0.0], "E", false),
        ([0.0, 1.0, 0.0], "S", false),
        ([-1.0, 0.0, 0.0], "W", false),
    ];
    let north_colour = egui::Color32::from_rgb(255, 196, 87);
    let other_colour = egui::Color32::from_rgb(140, 152, 168);
    for (direction, label, is_north) in directions {
        let screen = compass_screen_direction(direction, camera.yaw);
        let colour = if is_north { north_colour } else { other_colour };
        let end = center + screen * RADIUS;
        painter.line_segment(
            [center, end],
            egui::Stroke::new(if is_north { 2.0 } else { 1.2 }, colour),
        );
        painter.text(
            end + screen * 7.0,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(if is_north { 12.0 } else { 10.0 }),
            colour,
        );
    }
    painter.circle_filled(center, 2.0, egui::Color32::from_rgb(220, 230, 240));
}

/// Map cardinal directions in screen space for the current camera yaw.
///
/// This uses a top-down frame (`x` east, `y` south) rather than a full camera
/// projection, so the dial stays readable at low pitch instead of collapsing
/// into a flat line. At yaw 0, north points screen-right and east points
/// screen-down; both rotate as the camera orbits.
pub(super) fn compass_screen_direction(direction: Point3, yaw: f32) -> egui::Vec2 {
    let (sin, cos) = yaw.sin_cos();
    egui::vec2(
        direction[0] * sin - direction[1] * cos,
        direction[0] * cos + direction[1] * sin,
    )
    .normalized()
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

/// Point markers (GTA1 objects, cars, spawn points) projected into the 3D view.
pub(super) fn render_markers(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &OrbitCamera,
    markers: &[super::MarkerOverlay],
) {
    for marker in markers {
        let world = [
            marker.x as f32 + 0.5,
            marker.y as f32 + 0.5,
            marker.z as f32 + 0.5,
        ];
        let Some(projected) = project_point(world, camera, rect) else {
            continue;
        };
        let color = super::marker_color(marker.kind);
        // Constant screen-space radius so markers stay visible at any zoom.
        let radius = 5.0;
        painter.circle_filled(projected.screen, radius, color);
        painter.circle_stroke(
            projected.screen,
            radius,
            egui::Stroke::new(1.5, egui::Color32::BLACK),
        );
    }
}

/// Route polylines projected into the 3D view.
pub(super) fn render_routes_3d(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &OrbitCamera,
    routes: &[super::RouteOverlay],
) {
    for route in routes {
        let color = super::route_color(&route.kind);
        let stroke = egui::Stroke::new(2.0, color);
        let points: Vec<egui::Pos2> = route
            .points
            .iter()
            .filter_map(|[x, y, z]| {
                project_point(
                    [*x as f32 + 0.5, *y as f32 + 0.5, *z as f32 + 0.5],
                    camera,
                    rect,
                )
                .map(|p| p.screen)
            })
            .collect();
        if points.len() >= 2 {
            painter.add(egui::Shape::line(points, stroke));
        }
    }
}
