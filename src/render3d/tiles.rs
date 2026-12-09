//! Style-tile atlas and textured mesh rendering.

use super::*;

#[derive(Clone, Copy)]
pub(super) struct TileViewVertex {
    pub(super) view: Point3,
    pub(super) uv: [f32; 2],
}

struct TileTriangle {
    points: [egui::Pos2; 3],
    uvs: [egui::Pos2; 3],
    depth: f32,
    color: egui::Color32,
}

#[allow(dead_code)] // Kept as the un-remapped rendering API alongside animated rendering.
pub(super) fn render_tiles_mesh(
    painter: &egui::Painter,
    rect: egui::Rect,
    mesh: &Mesh3D,
    camera: &OrbitCamera,
    texture_id: egui::TextureId,
) {
    render_tiles_mesh_with_remap(painter, rect, mesh, camera, texture_id, None);
}

pub(super) fn render_tiles_mesh_with_remap(
    painter: &egui::Painter,
    rect: egui::Rect,
    mesh: &Mesh3D,
    camera: &OrbitCamera,
    texture_id: egui::TextureId,
    tile_remap: Option<&dyn Fn(u16) -> u16>,
) {
    let mut triangles = Vec::new();
    for (triangle_index, source_indices) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let source_tile_id = mesh
            .triangle_tile_ids
            .get(triangle_index)
            .copied()
            .unwrap_or(0);
        let tile_id = match tile_remap {
            Some(remap) => remap(source_tile_id),
            None => source_tile_id,
        };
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

pub(super) fn clip_polygon_near_with_uv(input: &[TileViewVertex]) -> Vec<TileViewVertex> {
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

pub(crate) fn build_style_atlas(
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
        let source_width = usize::from(tile.width);
        let source_height = usize::from(tile.height);
        if source_width == 0 || source_height == 0 {
            continue;
        }

        if source_width == TILE_PX && source_height == TILE_PX {
            for y in 0..TILE_PX {
                let source = y * source_width * 4;
                let destination = ((destination_y + y) * ATLAS_WIDTH + destination_x) * 4;
                let copy_len = TILE_PX * 4;
                if source + copy_len <= tile.pixels.len() {
                    rgba[destination..destination + copy_len]
                        .copy_from_slice(&tile.pixels[source..source + copy_len]);
                }
            }
        } else {
            // PlayStation tiles are 32×32. Scale any other tile size to the
            // renderer's 64×64 atlas cells with nearest-neighbor filtering.
            for output_y in 0..TILE_PX {
                let source_y = output_y * source_height / TILE_PX;
                for output_x in 0..TILE_PX {
                    let source_x = output_x * source_width / TILE_PX;
                    let source = (source_y * source_width + source_x) * 4;
                    if source + 4 > tile.pixels.len() {
                        continue;
                    }
                    let destination =
                        ((destination_y + output_y) * ATLAS_WIDTH + destination_x + output_x) * 4;
                    rgba[destination..destination + 4]
                        .copy_from_slice(&tile.pixels[source..source + 4]);
                }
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
