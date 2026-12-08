//! Selection highlighting and cell picking.

use super::*;

pub(super) fn render_selection_highlight(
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

pub(super) fn selection_edges(cell: [i32; 3]) -> [[Point3; 2]; 12] {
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
pub(crate) fn pick_cell(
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
