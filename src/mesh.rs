//! Renderer-independent block mesh generation.
//!
//! Ordinary blocks, GTA2 gradient slopes, diagonal walls, triangular diagonal
//! slopes, partial blocks/corners, `flat` emission, and camera-dependent
//! diagonal/flat culling are emitted accurately. No style texture or UV output
//! is required; raw world-space triangles are sufficient.

use gta2_rs::map::{face_tile, GmpMap};

/// Number of renderable style tiles checked by GTA2-RE.
pub const TILE_COUNT: u16 = 992;

mod slopes;
mod uv;

pub use slopes::Gta2Projection;

pub type Point3 = [f32; 3];

/// Inclusive cell filters for accurate mesh extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshFilter {
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
    pub z_min: i32,
    pub z_max: i32,
}

impl Default for MeshFilter {
    fn default() -> Self {
        Self {
            x_min: 0,
            x_max: 255,
            y_min: 0,
            y_max: 255,
            z_min: 0,
            z_max: 7,
        }
    }
}

impl MeshFilter {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn includes_cell(self, x: i32, y: i32, z: i32) -> bool {
        (self.x_min..=self.x_max).contains(&x)
            && (self.y_min..=self.y_max).contains(&y)
            && (self.z_min..=self.z_max).contains(&z)
    }
}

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
    /// Source `(x,y,z)` cell for each output triangle.
    pub triangle_cells: Vec<[i32; 3]>,
    /// Style-tile id for each output triangle; zero means no style tile.
    pub triangle_tile_ids: Vec<u16>,
    /// Tile-local UVs for each output triangle, in renderer vertex order.
    pub triangle_uvs: Vec<[[f32; 2]; 3]>,
    /// Cell currently being emitted; used by accurate slope emitters.
    #[doc(hidden)]
    pub current_cell: Option<[i32; 3]>,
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
    #[allow(dead_code)] // Convenience API retained for renderer-independent callers and tests.
    pub fn push_quad(&mut self, world: [Point3; 4], face: FaceKind) {
        let cell = self.current_cell.unwrap_or([0; 3]);
        self.push_quad_in_cell(world, face, cell);
    }

    #[allow(dead_code)] // Source-cell API retained for renderer-independent callers and tests.
    pub fn push_quad_in_cell(&mut self, world: [Point3; 4], face: FaceKind, cell: [i32; 3]) {
        self.push_quad_rendered_in_cell(
            world,
            face,
            cell,
            0,
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
    }

    pub fn push_quad_rendered_in_cell(
        &mut self,
        world: [Point3; 4],
        face: FaceKind,
        cell: [i32; 3],
        tile_id: u16,
        uvs: [[f32; 2]; 4],
    ) {
        let base = self.vertices.len() as u32;
        for point in world {
            self.push_vertex_point(point);
        }
        let triangles = Self::quad_triangle_indices(base);
        self.indices.extend(triangles);
        self.triangle_faces.extend([face, face]);
        self.triangle_cells.extend([cell, cell]);
        self.triangle_tile_ids.extend([tile_id, tile_id]);
        self.triangle_uvs
            .extend([[uvs[0], uvs[1], uvs[2]], [uvs[0], uvs[2], uvs[3]]]);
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
        let cell = self.current_cell.unwrap_or([0; 3]);
        self.push_tri_in_cell(world, face, cell);
    }

    pub fn push_tri_in_cell(&mut self, world: [Point3; 3], face: FaceKind, cell: [i32; 3]) {
        self.push_tri_rendered_in_cell(world, face, cell, 0, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
    }

    pub fn push_tri_rendered_in_cell(
        &mut self,
        world: [Point3; 3],
        face: FaceKind,
        cell: [i32; 3],
        tile_id: u16,
        uvs: [[f32; 2]; 3],
    ) {
        let base = self.vertices.len() as u32;
        for point in world {
            self.push_vertex_point(point);
        }
        self.indices.extend([base, base + 1, base + 2]);
        self.triangle_faces.push(face);
        self.triangle_cells.push(cell);
        self.triangle_tile_ids.push(tile_id);
        self.triangle_uvs.push(uvs);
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

/// Extract accurate blocks from `map`.
///
/// Matching rules for source-face presence, `flat` emission, GTA2 slopes,
/// diagonal/triangular shapes and partial blocks are used. Camera x/y are
/// supplied for `flat` culling; `extract_mesh_with_projection` supplies full
/// GTA2-RE projection inputs for diagonal culling. Source tile ids are checked,
/// but no `.STY` tile is read.
#[cfg(test)]
pub fn extract_mesh(map: &GmpMap) -> Mesh3D {
    extract_mesh_with_flat_camera(map, 0.0, 0.0)
}

#[cfg(test)]
pub fn extract_mesh_with_flat_camera(map: &GmpMap, cam_x: f32, cam_y: f32) -> Mesh3D {
    extract_mesh_with_projection(
        map,
        Gta2Projection {
            cam_x,
            cam_y,
            ..Gta2Projection::default()
        },
    )
}

pub fn extract_mesh_with_projection(map: &GmpMap, projection: Gta2Projection) -> Mesh3D {
    extract_mesh_with_projection_filtered(map, projection, MeshFilter::default())
}

pub fn extract_mesh_with_projection_filtered(
    map: &GmpMap,
    projection: Gta2Projection,
    filter: MeshFilter,
) -> Mesh3D {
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
            let cell_z = i32::from(column.offset) + slot as i32;
            if !filter.includes_cell(cell_x, cell_y, cell_z) {
                continue;
            }
            mesh.cells += 1;
            let block_id = usize::from(block_id);
            let Some(block) = map.blocks.get(block_id) else {
                mesh.skipped_cells += 1;
                continue;
            };
            let cell = [cell_x as f32, cell_y as f32, cell_z as f32];

            slopes::emit_block(&mut mesh, block, cell, projection);
            mesh.emitted_cells += 1;
        }
    }

    mesh
}

#[cfg(test)]
mod tests;
