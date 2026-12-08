//! Solid-shaded mesh rendering.

use super::*;

struct SolidTriangle {
    points: [egui::Pos2; 3],
    depth: f32,
    color: egui::Color32,
}

pub(super) fn render_solid_mesh(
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
