//! Selection highlighting and cell picking.

use super::*;

/// Outward normals of the two cube faces adjacent to each edge, in the same
/// order as [`selection_edges`]. Translation-invariant, so a constant.
pub(super) const EDGE_FACE_NORMALS: [[Point3; 2]; 12] = [
    [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0]], // (0,1): -Y, -Z
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],  // (1,2): +X, -Z
    [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],  // (2,3): +Y, -Z
    [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]], // (3,0): -X, -Z
    [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],  // (4,5): -Y, +Z
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],   // (5,6): +X, +Z
    [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],   // (6,7): +Y, +Z
    [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],  // (7,4): -X, +Z
    [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], // (0,4): -X, -Y
    [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],  // (1,5): +X, -Y
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],   // (2,6): +X, +Y
    [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],  // (3,7): -X, +Y
];

/// Block id at a map cell, or `None` when the cell lies outside the map or
/// in an empty part of its column.
pub(crate) fn cell_block_id(map: &GmpMap, cell: [i32; 3]) -> Option<u16> {
    let [x, y, z] = cell;
    if !(0..256).contains(&x) || !(0..256).contains(&y) || !(0..8).contains(&z) {
        return None;
    }
    let column = map.columns[(y as usize) * 256 + x as usize].as_ref()?;
    let slot = z - i32::from(column.offset);
    if slot < 0 {
        return None;
    }
    column.block_ids.get(slot as usize).copied()
}

/// The resolved, non-air block at `cell`, if any.
fn solid_block_at(map: &GmpMap, cell: [i32; 3]) -> Option<gta2_rs::map::BlockInfo> {
    let block_id = cell_block_id(map, cell)?;
    if block_id == 0 {
        return None; // explicit air block
    }
    let block = *map.blocks.get(usize::from(block_id))?;
    (block.block_type() != gta2_rs::map::BlockType::Air).then_some(block)
}

/// Footprint of a block within its cell as `[x0, x1, y0, y1]`. Partial
/// blocks (slope bits 0xD4..=0xF4) cover only a sub-rect of the cell;
/// everything else fills the whole cell.
fn block_footprint(block: &gta2_rs::map::BlockInfo) -> [f32; 4] {
    let (x0, x1, y0, y1) =
        gta2_rs::map::partial_block_rect(block.slope_type).unwrap_or((0.0, 1.0, 0.0, 1.0));
    [x0, x1, y0, y1]
}

/// Footprint interval of a block on a cell axis: x or y from the partial
/// rect, z always full height.
fn footprint_interval(footprint: &[f32; 4], axis: usize) -> (f32, f32) {
    match axis {
        0 => (footprint[0], footprint[1]),
        1 => (footprint[2], footprint[3]),
        _ => (0.0, 1.0),
    }
}

/// The buried interval of one selection-box edge, as `t` in `0..=1` along
/// `a -> b` (cell-local corners). A point of the edge is buried only where
/// *every* camera-facing adjacent face is covered by solid material of the
/// neighbouring block across that face; the hidden interval is the
/// intersection of those faces' covered intervals. Partial blocks cover
/// only a sub-rect of their cell, so e.g. a corner block on top hides only
/// part of a top edge. Returns `None` when nothing along the edge is
/// buried, and the full `0..=1` when no adjacent face faces the camera.
pub(super) fn edge_hidden_interval(
    a: Point3,
    b: Point3,
    normals: [Point3; 2],
    view: Point3,
    map: Option<&GmpMap>,
    cell: [i32; 3],
) -> Option<(f32, f32)> {
    let axis = (0..3).find(|&i| a[i] != b[i])?;
    let mut any_facing = false;
    let mut hidden: Option<(f32, f32)> = None;
    for normal in normals {
        if dot(normal, view) >= 0.0 {
            continue; // face points away from the camera
        }
        any_facing = true;
        let Some(map) = map else {
            continue; // no map: camera-facing alone decides
        };
        let neighbor_cell = [
            cell[0] + normal[0] as i32,
            cell[1] + normal[1] as i32,
            cell[2] + normal[2] as i32,
        ];
        let Some(footprint) =
            solid_block_at(map, neighbor_cell).map(|block| block_footprint(&block))
        else {
            hidden = None; // air/empty/out-of-bounds on a facing face: exposed
            break;
        };
        let mut lo = 0.0f32;
        let mut hi = 1.0f32;
        let mut covered = true;
        for i in 0..3 {
            let (i0, i1) = footprint_interval(&footprint, i);
            if i == axis {
                // Varying axis: solve the footprint bounds for t, clipped.
                let d = b[i] - a[i];
                let ta = (i0 - a[i]) / d;
                let tb = (i1 - a[i]) / d;
                lo = lo.max(ta.min(tb).clamp(0.0, 1.0));
                hi = hi.min(ta.max(tb).clamp(0.0, 1.0));
            } else if !(i0..=i1).contains(&(a[i] - normal[i])) {
                covered = false; // face not covered anywhere along this edge
                break;
            }
        }
        if !covered {
            hidden = None;
            break;
        }
        if lo < hi {
            hidden = Some(match hidden {
                None => (lo, hi),
                Some((hlo, hhi)) => (hlo.max(lo), hhi.min(hi)),
            });
        }
    }
    if !any_facing {
        return Some((0.0, 1.0)); // far side of the box
    }
    hidden.and_then(|(lo, hi)| (lo < hi).then_some((lo, hi)))
}

pub(super) fn render_selection_highlight(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &OrbitCamera,
    cell: [i32; 3],
    render_mode: RenderMode,
    map: Option<&GmpMap>,
) {
    let stroke = egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 225, 85));
    let edges = selection_edges(cell);
    // Wireframe is transparent, so all 12 edges are shown there. In
    // solid/tiles modes each edge is clipped to the parts on the outside of
    // the selected block: buried where the neighbouring blocks across all
    // camera-facing adjacent faces are solid there (partial blocks only
    // fill part of their cell), and hidden entirely on faces pointing away
    // from the camera. Without a map, camera-facing alone decides.
    let view = if render_mode == RenderMode::Wireframe {
        None
    } else {
        let [x, y, z] = cell;
        let center = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
        Some(normalize(sub(center, camera.eye())).unwrap_or([0.0, 0.0, -1.0]))
    };
    let [x, y, z] = cell;
    for (index, [a, b]) in edges.iter().enumerate() {
        let Some(view) = view else {
            draw_edge(painter, rect, camera, [*a, *b], stroke);
            continue;
        };
        let la = [a[0] - x as f32, a[1] - y as f32, a[2] - z as f32];
        let lb = [b[0] - x as f32, b[1] - y as f32, b[2] - z as f32];
        let point_at = |t: f32| {
            [
                a[0] + t * (b[0] - a[0]),
                a[1] + t * (b[1] - a[1]),
                a[2] + t * (b[2] - a[2]),
            ]
        };
        match edge_hidden_interval(la, lb, EDGE_FACE_NORMALS[index], view, map, cell) {
            None => draw_edge(painter, rect, camera, [*a, *b], stroke),
            Some((lo, hi)) => {
                if lo > 1e-6 {
                    draw_edge(painter, rect, camera, [point_at(0.0), point_at(lo)], stroke);
                }
                if hi < 1.0 - 1e-6 {
                    draw_edge(painter, rect, camera, [point_at(hi), point_at(1.0)], stroke);
                }
            }
        }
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
