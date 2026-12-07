//! Renderer-independent block mesh generation.
//!
//! Phase 1 implements accurate ordinary full-block cells. Sloped, diagonal,
//! partial, and other special blocks are intentionally left for the next mesh
//! phase rather than being rendered incorrectly as cubes.

use gta2_rs::map::{face_flat, face_tile, BlockInfo, GmpMap};

/// Number of renderable style tiles checked by GTA2-RE.
pub const TILE_COUNT: u16 = 992;

pub type Point3 = [f32; 3];

/// Which side of a block a quad belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)] // Diagonal variants are reserved for accurate slope extraction.
pub enum FaceKind {
    /// West side.
    Left,
    /// East side.
    Right,
    /// North side.
    Top,
    /// South side.
    Bottom,
    /// Lid / top surface.
    Lid,
    /// Diagonal wall.
    DiagonalLeft,
    /// Diagonal wall.
    DiagonalRight,
    /// Diagonal lid triangle.
    DiagonalLid,
}

impl FaceKind {
    #[cfg(test)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "left / west",
            Self::Right => "right / east",
            Self::Top => "top / north",
            Self::Bottom => "bottom / south",
            Self::Lid => "lid",
            Self::DiagonalLeft => "diagonal left",
            Self::DiagonalRight => "diagonal right",
            Self::DiagonalLid => "diagonal lid",
        }
    }
}

/// A raw 3D vertex. No GPU- or egui-specific types are used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex3 {
    pub position: Point3,
}

/// An undirected wireframe edge in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshEdge {
    pub a: Point3,
    pub b: Point3,
    pub face: FaceKind,
}

/// Axis-aligned mesh bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds3 {
    pub min: Point3,
    pub max: Point3,
}

impl Bounds3 {
    pub fn new(point: Point3) -> Self {
        Self {
            min: point,
            max: point,
        }
    }

    pub fn expand(&mut self, point: Point3) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(point[axis]);
            self.max[axis] = self.max[axis].max(point[axis]);
        }
    }

    pub fn center(self) -> Point3 {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
            (self.min[2] + self.max[2]) * 0.5,
        ]
    }

    pub fn extent(self) -> Point3 {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }

    pub fn radius(self) -> f32 {
        let extent = self.extent();
        let diagonal =
            (extent[0] * extent[0] + extent[1] * extent[1] + extent[2] * extent[2]).sqrt() * 0.5;
        diagonal.max(0.001)
    }
}

/// Simple counts useful in the viewer and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MeshStats {
    pub vertices: usize,
    pub triangles: usize,
    pub quads_equivalent: usize,
    pub edges: usize,
    pub cells: usize,
    pub blocks: usize,
}

/// A triangulated, renderer-independent 3D mesh.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh3D {
    pub vertices: Vec<Vertex3>,
    pub indices: Vec<u32>,
    pub triangle_faces: Vec<FaceKind>,
    pub edges: Vec<MeshEdge>,
    pub bounds: Option<Bounds3>,
    /// Occupied cells considered by this extraction.
    pub cells: usize,
    /// Occupied cells emitted by this extraction.
    pub emitted_cells: usize,
    /// Occupied non-air cells not handled by this extraction phase.
    pub skipped_cells: usize,
}

impl Mesh3D {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn stats(&self) -> MeshStats {
        MeshStats {
            vertices: self.vertices.len(),
            triangles: self.triangle_count(),
            quads_equivalent: self.triangle_count() / 2,
            edges: self.edges.len(),
            cells: self.cells,
            blocks: self.emitted_cells,
        }
    }

    /// Triangle indices for a ring-order quad whose four vertices are at
    /// `base..base+4`. Both triangles share the `0`–`2` diagonal.
    pub fn quad_triangle_indices(base: u32) -> [u32; 6] {
        [base, base + 1, base + 2, base, base + 2, base + 3]
    }

    /// Add a ring-order quad and triangulate it. Four fresh vertices and four
    /// perimeter wireframe edges are retained; the renderer need not invent a
    /// triangulation.
    pub fn push_quad(&mut self, world: [Point3; 4], face: FaceKind) {
        let base = self.vertices.len() as u32;
        for point in world {
            self.push_vertex_point(point);
        }
        let triangles = Self::quad_triangle_indices(base);
        self.indices.extend(triangles);
        self.triangle_faces.extend([face, face]);
        self.edges.extend([
            MeshEdge {
                a: world[0],
                b: world[1],
                face,
            },
            MeshEdge {
                a: world[1],
                b: world[2],
                face,
            },
            MeshEdge {
                a: world[2],
                b: world[3],
                face,
            },
            MeshEdge {
                a: world[3],
                b: world[0],
                face,
            },
        ]);
    }

    /// Add one explicit triangle.
    #[allow(dead_code)] // Used by accurate diagonal/triangular slope extraction.
    pub fn push_tri(&mut self, world: [Point3; 3], face: FaceKind) {
        let base = self.vertices.len() as u32;
        for point in world {
            self.push_vertex_point(point);
        }
        self.indices.extend([base, base + 1, base + 2]);
        self.triangle_faces.push(face);
        self.edges.extend([
            MeshEdge {
                a: world[0],
                b: world[1],
                face,
            },
            MeshEdge {
                a: world[1],
                b: world[2],
                face,
            },
            MeshEdge {
                a: world[2],
                b: world[0],
                face,
            },
        ]);
    }

    fn push_vertex_point(&mut self, point: Point3) {
        debug_assert!(point.iter().all(|value| value.is_finite()));
        self.vertices.push(Vertex3 { position: point });
        match &mut self.bounds {
            Some(bounds) => bounds.expand(point),
            None => self.bounds = Some(Bounds3::new(point)),
        }
    }
}

/// Whether a packed source face would be emitted for a drawn tile.
///
/// This matches GTA2-RE `add_quad` / `add_tri` output checks with identity
/// tile animation. It is checked in addition to caller-specific checks.
pub fn face_drawn(value: u16) -> bool {
    value != 0 && face_tile(value) != 0 && face_tile(value) < TILE_COUNT
}

/// Extract ordinary full blocks from `map`.
///
/// Matching rules for source-face presence and GTA2-RE `flat` emission are
/// used. Camera x/y are supplied separately for `flat` fence culling. Source
/// tile ids are checked, but no `.STY` tile is read. Currently only
/// `slope_type` indices 0 (ordinary blocks) are emitted; special slope types
/// are counted in `skipped_cells`, not approximated as cubes.
#[cfg(test)]
pub fn extract_mesh(map: &GmpMap) -> Mesh3D {
    extract_mesh_with_flat_camera(map, 0.0, 0.0)
}

pub fn extract_mesh_with_flat_camera(map: &GmpMap, cam_x: f32, cam_y: f32) -> Mesh3D {
    let mut mesh = Mesh3D::default();

    for (column_index, column) in map.columns.iter().enumerate() {
        let Some(column) = column else {
            continue;
        };
        let cell_x = (column_index % 256) as i32;
        let cell_y = (column_index / 256) as i32;

        for (slot, &block_id) in column.block_ids.iter().enumerate() {
            if block_id == 0 {
                continue;
            }
            mesh.cells += 1;
            let block_id = usize::from(block_id);
            let Some(block) = map.blocks.get(block_id) else {
                mesh.skipped_cells += 1;
                continue;
            };
            let cell_z = i32::from(column.offset) + slot as i32;
            let x = cell_x as f32;
            let y = cell_y as f32;
            let z = cell_z as f32;
            let slope_index = block.slope_type >> 2;

            if slope_index != 0 {
                mesh.skipped_cells += 1;
                continue;
            }

            emit_full_block(&mut mesh, block, [x, y, z], cam_x, cam_y);
            mesh.emitted_cells += 1;
        }
    }

    mesh
}

fn emit_full_block(mesh: &mut Mesh3D, block: &BlockInfo, cell: Point3, cam_x: f32, cam_y: f32) {
    let [x, y, z] = cell;
    let x0 = x;
    let x1 = x + 1.0;
    let y0 = y;
    let y1 = y + 1.0;
    let z0 = z;
    let z1 = z + 1.0;

    let left_flat = face_flat(block.left);
    let right_flat = face_flat(block.right);
    let top_flat = face_flat(block.top);
    let bottom_flat = face_flat(block.bottom);

    let px0 = 0.0;
    let px1 = 1.0;
    let py0 = 0.0;
    let py1 = 1.0;
    let edge_west = x + px0;
    let edge_east = x + px1;
    let edge_north = y + py0;
    let edge_south = y + py1;

    // Flat matching sides: GTA2-RE first mirrors the opposite tile onto the
    // flat face's edge. The normal pass below then applies its opposite test.
    if block.left != 0
        && block.right != 0
        && right_flat
        && edge_east >= cam_x
        && face_drawn(block.left)
    {
        // `add_left` on the east edge, with `block.left` marked flat.
        mesh.push_quad(
            [
                [x1, y + py0, z0],
                [x1, y + py1, z0],
                [x1, y + py1, z1],
                [x1, y + py0, z1],
            ],
            FaceKind::Left,
        );
    }
    if block.left != 0
        && block.right != 0
        && left_flat
        && edge_west < cam_x
        && face_drawn(block.right)
    {
        // `add_right` on the west edge, with `block.right` marked flat.
        mesh.push_quad(
            [
                [x0, y + py0, z0],
                [x0, y + py0, z1],
                [x0, y + py1, z1],
                [x0, y + py1, z0],
            ],
            FaceKind::Right,
        );
    }
    if block.top != 0
        && block.bottom != 0
        && bottom_flat
        && edge_south >= cam_y
        && face_drawn(block.top)
    {
        // `add_top` on the south edge, with `block.top` marked flat.
        mesh.push_quad(
            [
                [x + px0, y1, z0],
                [x + px1, y1, z0],
                [x + px1, y1, z1],
                [x + px0, y1, z1],
            ],
            FaceKind::Top,
        );
    }
    if block.top != 0
        && block.bottom != 0
        && top_flat
        && edge_north < cam_y
        && face_drawn(block.bottom)
    {
        // `add_bottom` on the north edge, with `block.bottom` marked flat.
        mesh.push_quad(
            [
                [x + px0, y0, z0],
                [x + px0, y0, z1],
                [x + px1, y0, z1],
                [x + px1, y0, z0],
            ],
            FaceKind::Bottom,
        );
    }

    // Left / west.
    if block.left != 0
        && face_drawn(block.left)
        && (block.right == 0 || !right_flat || left_flat)
        && (!left_flat || edge_west >= cam_x)
    {
        mesh.push_quad(
            [
                [x0, y + py0, z0],
                [x0, y + py1, z0],
                [x0, y + py1, z1],
                [x0, y + py0, z1],
            ],
            FaceKind::Left,
        );
    }

    // Right / east.
    if block.right != 0
        && face_drawn(block.right)
        && (block.left == 0 || !left_flat || right_flat)
        && (!right_flat || edge_east < cam_x)
    {
        mesh.push_quad(
            [
                [x1, y + py0, z0],
                [x1, y + py0, z1],
                [x1, y + py1, z1],
                [x1, y + py1, z0],
            ],
            FaceKind::Right,
        );
    }

    // Top / north. Flat ordinary blocks have h0 == h1 == 1.
    if block.top != 0
        && face_drawn(block.top)
        && (block.bottom == 0 || !bottom_flat || top_flat)
        && (!top_flat || edge_north >= cam_y)
    {
        mesh.push_quad(
            [
                [x + px0, y0, z0],
                [x + px1, y0, z0],
                [x + px1, y0, z1],
                [x + px0, y0, z1],
            ],
            FaceKind::Top,
        );
    }

    // Bottom / south. Flat ordinary blocks have h0 == h1 == 1.
    if block.bottom != 0
        && face_drawn(block.bottom)
        && (block.top == 0 || !top_flat || bottom_flat)
        && (!bottom_flat || edge_south < cam_y)
    {
        mesh.push_quad(
            [
                [x + px0, y1, z0],
                [x + px0, y1, z1],
                [x + px1, y1, z1],
                [x + px1, y1, z0],
            ],
            FaceKind::Bottom,
        );
    }

    // Lid.
    if block.lid != 0 && face_drawn(block.lid) {
        mesh.push_quad(
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            FaceKind::Lid,
        );
    }
}

#[cfg(test)]
mod tests;
