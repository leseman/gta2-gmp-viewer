//! Complete GTA2 block-shape emission, ported from GTA2-RE renderer mesh.
//!
//! Source face words control which source tile is used; output emission uses
//! GTA2-RE's `tile_id != 0 && tile_id < TILE_COUNT` check (identity animation).
//! No style texture or UV/shading output is needed for raw mesh extraction.

use super::uv::{face_uv, full_quad_ab, triangle_uv};
use super::{face_drawn, FaceKind, Mesh3D, Point3};
use gta2_rs::map::{
    face_flat, face_tile, partial_block_rect, slope_gradient, BlockInfo, SlopeDirection,
};

/// GTA2-RE projected-point inputs used only for diagonal-culling tests.
/// The raw output itself remains world-space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gta2Projection {
    pub cam_x: f32,
    pub cam_y: f32,
    pub cam_z: f32,
    pub screen_scale: f32,
    pub center_x: f32,
    pub center_y: f32,
}

impl Default for Gta2Projection {
    fn default() -> Self {
        Self {
            cam_x: 0.0,
            cam_y: 0.0,
            cam_z: 1.0,
            screen_scale: 1.0,
            center_x: 0.0,
            center_y: 0.0,
        }
    }
}

impl Gta2Projection {
    pub fn project(self, point: Point3) -> [f32; 2] {
        let depth = (self.cam_z + 8.0 - point[2]).max(0.001);
        let inv = depth.recip();
        let scale = self.screen_scale * inv;
        [
            (point[0] - self.cam_x) * scale + self.center_x,
            (point[1] - self.cam_y) * scale + self.center_y,
        ]
    }
}

/// `Fix16::atan2_fixed_405320`, matching GTA2-RE `engine_angle`.
pub fn engine_angle(dx: f32, dy: f32) -> f32 {
    let mut angle = dx.atan2(dy).to_degrees();
    if angle < 0.0 {
        angle += 360.0;
    }
    angle
}

/// Emit one GTA2 block in GTA2-RE face order.
pub fn emit_block(mesh: &mut Mesh3D, block: &BlockInfo, cell: Point3, projection: Gta2Projection) {
    let source_cell = [cell[0] as i32, cell[1] as i32, cell[2] as i32];
    mesh.current_cell = Some(source_cell);
    let slope_idx = usize::from(block.slope_type >> 2);
    match slope_idx {
        45..=48 => emit_diagonal_wall(mesh, block, cell, slope_idx, projection),
        49..=52 => emit_triangular_diagonal(mesh, block, cell, slope_idx, projection),
        _ => emit_regular_or_partial(mesh, block, cell, projection),
    }
}

fn emit_regular_or_partial(
    mesh: &mut Mesh3D,
    block: &BlockInfo,
    cell: Point3,
    projection: Gta2Projection,
) {
    let [xf, yf, z_bot] = cell;
    let slope = slope_gradient(block.slope_type);
    let top_h = |x_off: f32, y_off: f32| slope.map_or(1.0, |s| s.height(x_off, y_off));
    let top_z = |x_off: f32, y_off: f32| z_bot + top_h(x_off, y_off);

    let (px0, px1, py0, py1) = partial_block_rect(block.slope_type).unwrap_or((0.0, 1.0, 0.0, 1.0));
    let slope_idx = block.slope_type >> 2;

    let left_flat = face_flat(block.left);
    let right_flat = face_flat(block.right);
    let top_flat = face_flat(block.top);
    let bottom_flat = face_flat(block.bottom);

    let edge_west = xf + px0;
    let edge_east = xf + px1;
    let edge_north = yf + py0;
    let edge_south = yf + py1;
    let cam_x = projection.cam_x;
    let cam_y = projection.cam_y;

    let (dup_left, dup_right, dup_top, dup_bottom) = match slope {
        None => (true, true, true, true),
        Some(gradient) => match gradient.direction {
            SlopeDirection::North => (true, true, false, true),
            SlopeDirection::South => (true, true, true, false),
            SlopeDirection::West => (false, true, true, true),
            SlopeDirection::East => (true, false, true, true),
        },
    };

    // Flat matching-side reverse pieces.
    if block.left != 0 && block.right != 0 {
        if right_flat && dup_left && edge_east >= cam_x && face_drawn(block.left) {
            add_left(
                mesh,
                block.left,
                cell,
                px1,
                py0,
                py1,
                top_h(px1, py0),
                top_h(px1, py1),
            );
        }
        if left_flat && dup_right && edge_west < cam_x && face_drawn(block.right) {
            add_right(
                mesh,
                block.right,
                cell,
                px0,
                py0,
                py1,
                top_h(px0, py0),
                top_h(px0, py1),
            );
        }
    }
    if block.top != 0 && block.bottom != 0 {
        if bottom_flat && dup_top && edge_south >= cam_y && face_drawn(block.top) {
            add_top(
                mesh,
                block.top,
                cell,
                px0,
                px1,
                py1,
                top_h(px0, py1),
                top_h(px1, py1),
            );
        }
        if top_flat && dup_bottom && edge_north < cam_y && face_drawn(block.bottom) {
            add_bottom(
                mesh,
                block.bottom,
                cell,
                px0,
                px1,
                py0,
                top_h(px0, py0),
                top_h(px1, py0),
            );
        }
    }

    // Left.
    if block.left != 0
        && face_drawn(block.left)
        && (block.right == 0 || !right_flat || left_flat)
        && (!left_flat || edge_west >= cam_x)
    {
        add_left(
            mesh,
            block.left,
            cell,
            px0,
            py0,
            py1,
            top_h(px0, py0),
            top_h(px0, py1),
        );
    }
    // Right.
    if block.right != 0
        && face_drawn(block.right)
        && (block.left == 0 || !left_flat || right_flat)
        && (!right_flat || edge_east < cam_x)
    {
        add_right(
            mesh,
            block.right,
            cell,
            px1,
            py0,
            py1,
            top_h(px1, py0),
            top_h(px1, py1),
        );
    }
    // Top / north.
    if block.top != 0
        && face_drawn(block.top)
        && (block.bottom == 0 || !bottom_flat || top_flat)
        && (!top_flat || edge_north >= cam_y)
    {
        add_top(
            mesh,
            block.top,
            cell,
            px0,
            px1,
            py0,
            top_h(px0, py0),
            top_h(px1, py0),
        );
    }
    // Bottom / south.
    if block.bottom != 0
        && face_drawn(block.bottom)
        && (block.top == 0 || !top_flat || bottom_flat)
        && (!bottom_flat || edge_south < cam_y)
    {
        add_bottom(
            mesh,
            block.bottom,
            cell,
            px0,
            px1,
            py1,
            top_h(px0, py1),
            top_h(px1, py1),
        );
    }

    // Lid. `0x3FF` in a triangular diagonal means lidless, but those shapes
    // return earlier; ordinary/partial blocks retain full block height.
    if block.lid != 0 && face_drawn(block.lid) {
        let z_00 = top_z(px0, py0);
        let z_10 = top_z(px1, py0);
        let z_11 = top_z(px1, py1);
        let z_01 = top_z(px0, py1);
        add_quad(
            mesh,
            block.lid,
            [
                [xf + px0, yf + py0, z_00],
                [xf + px1, yf + py0, z_10],
                [xf + px1, yf + py1, z_11],
                [xf + px0, yf + py1, z_01],
            ],
            FaceKind::Lid,
            [(px0, py0), (px1, py0), (px1, py1), (px0, py1)],
        );
    }

    // Keep this assertion local: `slope_idx` distinguishes accurate special
    // shapes from gradient/partial shapes while sharing the emitter above.
    let _ = slope_idx;
}

fn emit_diagonal_wall(
    mesh: &mut Mesh3D,
    block: &BlockInfo,
    cell: Point3,
    slope_idx: usize,
    projection: Gta2Projection,
) {
    let [xf, yf, z_bot] = cell;
    let top = z_bot + 1.0;
    let nw_b = [xf, yf, z_bot];
    let nw_t = [xf, yf, top];
    let ne_b = [xf + 1.0, yf, z_bot];
    let ne_t = [xf + 1.0, yf, top];
    let se_b = [xf + 1.0, yf + 1.0, z_bot];
    let se_t = [xf + 1.0, yf + 1.0, top];
    let sw_b = [xf, yf + 1.0, z_bot];
    let sw_t = [xf, yf + 1.0, top];
    let full = full_quad_ab();

    let p = |w: Point3| projection.project(w);

    match slope_idx {
        45 => {
            // Solid to east/south; cut face north-west.
            add_right(mesh, block.right, cell, 1.0, 0.0, 1.0, 1.0, 1.0);
            if block.left != 0 {
                let pts = [p(ne_b), p(ne_t), p(sw_t), p(sw_b)];
                let angle = engine_angle(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]);
                if angle < 135.0 || angle > 315.0 {
                    add_quad(
                        mesh,
                        block.left,
                        [ne_b, ne_t, sw_t, sw_b],
                        FaceKind::DiagonalLeft,
                        full,
                    );
                }
            }
            add_bottom(mesh, block.bottom, cell, 0.0, 1.0, 1.0, 1.0, 1.0);
            let corners = [ne_t, se_t, sw_t, ne_t];
            add_quad(mesh, block.lid, corners, FaceKind::DiagonalRight, full);
        }
        46 => {
            // Solid to west/south; cut face north-east.
            add_left(mesh, block.left, cell, 0.0, 0.0, 1.0, 1.0, 1.0);
            if block.right != 0 {
                let pts = [p(nw_t), p(nw_b), p(se_b), p(se_t)];
                let angle = engine_angle(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]);
                if angle > 45.0 && angle < 225.0 {
                    add_quad(
                        mesh,
                        block.right,
                        [nw_t, nw_b, se_b, se_t],
                        FaceKind::DiagonalRight,
                        full,
                    );
                }
            }
            add_bottom(mesh, block.bottom, cell, 0.0, 1.0, 1.0, 1.0, 1.0);
            let corners = [nw_t, se_t, se_t, sw_t];
            add_quad(mesh, block.lid, corners, FaceKind::DiagonalLid, full);
        }
        47 => {
            // Solid to east/north; cut face south-west.
            if block.left != 0 {
                let pts = [p(nw_b), p(nw_t), p(se_t), p(se_b)];
                let angle = engine_angle(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]);
                if angle > 45.0 && angle < 225.0 {
                    add_quad(
                        mesh,
                        block.left,
                        [nw_b, nw_t, se_t, se_b],
                        FaceKind::DiagonalLeft,
                        full,
                    );
                }
            }
            add_right(mesh, block.right, cell, 1.0, 0.0, 1.0, 1.0, 1.0);
            add_top(mesh, block.top, cell, 0.0, 1.0, 0.0, 1.0, 1.0);
            let corners = [nw_t, ne_t, se_t, nw_t];
            add_quad(mesh, block.lid, corners, FaceKind::DiagonalLid, full);
        }
        48 => {
            // Solid to west/north; cut face south-east.
            add_left(mesh, block.left, cell, 0.0, 0.0, 1.0, 1.0, 1.0);
            if block.right != 0 {
                let pts = [p(ne_t), p(ne_b), p(sw_b), p(sw_t)];
                let angle = engine_angle(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]);
                if angle < 135.0 || angle > 315.0 {
                    add_quad(
                        mesh,
                        block.right,
                        [ne_t, ne_b, sw_b, sw_t],
                        FaceKind::DiagonalRight,
                        full,
                    );
                }
            }
            add_top(mesh, block.top, cell, 0.0, 1.0, 0.0, 1.0, 1.0);
            let corners = [sw_t, nw_t, ne_t, sw_t];
            add_quad(mesh, block.lid, corners, FaceKind::DiagonalLeft, full);
        }
        _ => unreachable!(),
    }
}

fn emit_triangular_diagonal(
    mesh: &mut Mesh3D,
    block: &BlockInfo,
    cell: Point3,
    slope_idx: usize,
    _projection: Gta2Projection,
) {
    let [xf, yf, z_bot] = cell;
    let full = full_quad_ab();
    let special = [0usize, 1, 3, 2][slope_idx - 49];
    let west_corner = special == 0 || special == 3;
    let lidless = face_tile(block.lid) == 0x3FF;
    let peak = (special + 2) & 3;
    let mut h = [1.0f32; 4];
    if lidless {
        h = [0.0; 4];
        h[peak] = 1.0;
    }

    let cx = [xf, xf + 1.0, xf + 1.0, xf];
    let cy = [yf, yf, yf + 1.0, yf + 1.0];
    let at = |corner: usize, height: f32| [cx[corner], cy[corner], z_bot + height];
    let cut_face = if west_corner { block.left } else { block.right };

    let (tri_world, tri_uvs): ([Point3; 3], [(f32, f32); 3]) = if lidless {
        let corners = [peak, (peak + 1) & 3, (peak + 3) & 3];
        (
            [
                at(corners[0], 1.0),
                at(corners[1], 0.0),
                at(corners[2], 0.0),
            ],
            [(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)],
        )
    } else {
        let corners = [(special + 1) & 3, special, (special + 3) & 3];
        (
            [
                at(corners[0], 1.0),
                at(corners[1], 0.0),
                at(corners[2], 1.0),
            ],
            [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)],
        )
    };
    let tri_uvs = tri_uvs.map(|(u, v)| triangle_uv(cut_face, u, v));
    let add_cut = |mesh: &mut Mesh3D| add_tri(mesh, cut_face, tri_world, tri_uvs);
    let add_away_wall = |mesh: &mut Mesh3D| {
        if west_corner {
            add_right(mesh, block.right, cell, 1.0, 0.0, 1.0, h[1], h[2]);
        } else {
            add_left(mesh, block.left, cell, 0.0, 0.0, 1.0, h[0], h[3]);
        }
    };
    let add_other_wall = |mesh: &mut Mesh3D| {
        if special == 0 || special == 1 {
            add_bottom(mesh, block.bottom, cell, 0.0, 1.0, 1.0, h[3], h[2]);
        } else {
            add_top(mesh, block.top, cell, 0.0, 1.0, 0.0, h[0], h[1]);
        }
    };

    if lidless {
        add_away_wall(mesh);
        add_other_wall(mesh);
        add_cut(mesh);
    } else if slope_idx == 51 {
        add_cut(mesh);
        add_away_wall(mesh);
        add_other_wall(mesh);
    } else {
        add_away_wall(mesh);
        add_cut(mesh);
        add_other_wall(mesh);
    }

    if !lidless {
        let slots = [[1usize, 2, 3, 1], [0, 2, 2, 3], [0, 1, 2, 0], [3, 0, 1, 3]][slope_idx - 49];
        let kind = match slope_idx {
            49 => FaceKind::DiagonalRight,
            52 => FaceKind::DiagonalLeft,
            _ => FaceKind::DiagonalLid,
        };
        let corners = [
            at(slots[0], 1.0),
            at(slots[1], 1.0),
            at(slots[2], 1.0),
            at(slots[3], 1.0),
        ];
        add_quad(mesh, block.lid, corners, kind, full);
    }
}

/// `add_left`: west-facing side.
#[allow(clippy::too_many_arguments)]
fn add_left(
    mesh: &mut Mesh3D,
    face: u16,
    cell: Point3,
    x_pos: f32,
    y0: f32,
    y1: f32,
    h0: f32,
    h1: f32,
) {
    let [xf, yf, z_bot] = cell;
    let x_edge = xf + x_pos;
    let z_n = z_bot + h0;
    let z_f = z_bot + h1;
    add_quad(
        mesh,
        face,
        [
            [x_edge, yf + y0, z_bot],
            [x_edge, yf + y1, z_bot],
            [x_edge, yf + y1, z_f],
            [x_edge, yf + y0, z_n],
        ],
        FaceKind::Left,
        [(0.0, y0), (0.0, y1), (h1, y1), (h0, y0)],
    );
}

/// `add_right`: east-facing side.
#[allow(clippy::too_many_arguments)]
fn add_right(
    mesh: &mut Mesh3D,
    face: u16,
    cell: Point3,
    x_pos: f32,
    y0: f32,
    y1: f32,
    h0: f32,
    h1: f32,
) {
    let [xf, yf, z_bot] = cell;
    let x_edge = xf + x_pos;
    let z_n = z_bot + h0;
    let z_f = z_bot + h1;
    add_quad(
        mesh,
        face,
        [
            [x_edge, yf + y0, z_bot],
            [x_edge, yf + y0, z_n],
            [x_edge, yf + y1, z_f],
            [x_edge, yf + y1, z_bot],
        ],
        FaceKind::Right,
        [(1.0, y0), (1.0 - h0, y0), (1.0 - h1, y1), (1.0, y1)],
    );
}

/// `add_top`: north-facing side.
#[allow(clippy::too_many_arguments)]
fn add_top(
    mesh: &mut Mesh3D,
    face: u16,
    cell: Point3,
    x0: f32,
    x1: f32,
    y_pos: f32,
    h0: f32,
    h1: f32,
) {
    let [xf, yf, z_bot] = cell;
    let y_edge = yf + y_pos;
    let z_w = z_bot + h0;
    let z_e = z_bot + h1;
    add_quad(
        mesh,
        face,
        [
            [xf + x0, y_edge, z_bot],
            [xf + x1, y_edge, z_bot],
            [xf + x1, y_edge, z_e],
            [xf + x0, y_edge, z_w],
        ],
        FaceKind::Top,
        [(x0, 0.0), (x1, 0.0), (x1, h1), (x0, h0)],
    );
}

/// `add_bottom`: south-facing side.
#[allow(clippy::too_many_arguments)]
fn add_bottom(
    mesh: &mut Mesh3D,
    face: u16,
    cell: Point3,
    x0: f32,
    x1: f32,
    y_pos: f32,
    h0: f32,
    h1: f32,
) {
    let [xf, yf, z_bot] = cell;
    let y_edge = yf + y_pos;
    let z_w = z_bot + h0;
    let z_e = z_bot + h1;
    add_quad(
        mesh,
        face,
        [
            [xf + x0, y_edge, z_bot],
            [xf + x0, y_edge, z_w],
            [xf + x1, y_edge, z_e],
            [xf + x1, y_edge, z_bot],
        ],
        FaceKind::Bottom,
        [(x0, 1.0), (x0, 1.0 - h0), (x1, 1.0 - h1), (x1, 1.0)],
    );
}

fn add_quad(mesh: &mut Mesh3D, face: u16, world: [Point3; 4], kind: FaceKind, ab: [(f32, f32); 4]) {
    if face == 0 || !face_drawn(face) {
        return;
    }
    let tile_id = face_tile(face);
    let uvs = ab.map(|(a, b)| {
        let (u, v) = face_uv(face, kind, a, b);
        [u, v]
    });
    let cell = mesh.current_cell.unwrap_or([0; 3]);
    mesh.push_quad_rendered_in_cell(world, kind, cell, tile_id, uvs);
}

fn add_tri(mesh: &mut Mesh3D, face: u16, world: [Point3; 3], uvs: [(f32, f32); 3]) {
    if face == 0 || !face_drawn(face) {
        return;
    }
    let tile_id = face_tile(face);
    let uvs = uvs.map(|(u, v)| {
        let (u, v) = triangle_uv(face, u, v);
        [u, v]
    });
    let cell = mesh.current_cell.unwrap_or([0; 3]);
    mesh.push_tri_rendered_in_cell(world, FaceKind::DiagonalLid, cell, tile_id, uvs);
}
