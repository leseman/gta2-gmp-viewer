use super::*;
use gta2_rs::map::{BlockInfo, Column, GmpMap};

fn empty_block() -> BlockInfo {
    BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 0,
    }
}

fn full_block() -> BlockInfo {
    BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: 0,
        slope_type: 0,
    }
}

fn empty_map() -> GmpMap {
    GmpMap {
        base: vec![[0; 256]; 256],
        columns: vec![None; 256 * 256],
        blocks: vec![empty_block()],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    }
}

fn one_block_map(block: BlockInfo) -> GmpMap {
    let mut map = empty_map();
    map.blocks.push(block);
    let cell_x = 10usize;
    let cell_y = 20usize;
    let cell_z = 3usize;
    map.base[cell_y][cell_x] = 1;
    map.columns[cell_y * 256 + cell_x] = Some(Column {
        height: (cell_z + 1) as u8,
        offset: cell_z as u8,
        block_ids: vec![1],
    });
    map
}

fn quad_vertices(mesh: &Mesh3D, face: FaceKind) -> Vec<[Point3; 4]> {
    let mut result = Vec::new();
    for triangle_start in (0..mesh.indices.len()).step_by(3) {
        if mesh.triangle_faces[triangle_start / 3] != face {
            continue;
        }
        // `push_quad` emits two consecutive triangles per quad.
        if triangle_start % 6 != 0 {
            continue;
        }
        let base = mesh.indices[triangle_start] as usize;
        result.push([
            mesh.vertices[base].position,
            mesh.vertices[base + 1].position,
            mesh.vertices[base + 2].position,
            mesh.vertices[base + 3].position,
        ]);
    }
    result
}

#[test]
fn empty_mesh_is_safe() {
    let mesh = extract_mesh(&empty_map());

    assert!(mesh.vertices.is_empty());
    assert!(mesh.indices.is_empty());
    assert!(mesh.edges.is_empty());
    assert_eq!(mesh.triangle_count(), 0);
    assert_eq!(mesh.bounds, None);
    assert_eq!(mesh.cells, 0);
    assert_eq!(mesh.skipped_cells, 0);
}

#[test]
fn quad_triangulation_is_stable_and_shares_zero_two_diagonal() {
    assert_eq!(
        Mesh3D::quad_triangle_indices(4),
        [4, 5, 6, 4, 6, 7],
        "base + 0,1,2 then base + 0,2,3"
    );

    let mut mesh = Mesh3D::default();
    mesh.push_quad(
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        FaceKind::Lid,
    );
    assert_eq!(mesh.indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(mesh.triangle_faces, [FaceKind::Lid, FaceKind::Lid]);
    assert_eq!(mesh.edges.len(), 4);
}

#[test]
fn explicit_triangle_has_three_vertices_and_edges() {
    let mut mesh = Mesh3D::default();
    mesh.push_tri(
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        FaceKind::DiagonalLid,
    );

    assert_eq!(mesh.vertices.len(), 3);
    assert_eq!(mesh.indices, [0, 1, 2]);
    assert_eq!(mesh.edges.len(), 3);
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn one_full_block_has_ten_triangles_and_correct_face_order() {
    let mesh = extract_mesh(&one_block_map(full_block()));

    assert_eq!(mesh.cells, 1);
    assert_eq!(mesh.emitted_cells, 1);
    assert_eq!(mesh.skipped_cells, 0);
    assert_eq!(mesh.vertices.len(), 20);
    assert_eq!(mesh.triangle_count(), 10);
    assert_eq!(mesh.edges.len(), 20);
    assert_eq!(mesh.indices.len(), 30);
    assert_eq!(
        mesh.triangle_faces,
        [
            FaceKind::Left,
            FaceKind::Left,
            FaceKind::Right,
            FaceKind::Right,
            FaceKind::Top,
            FaceKind::Top,
            FaceKind::Bottom,
            FaceKind::Bottom,
            FaceKind::Lid,
            FaceKind::Lid,
        ]
    );
    assert!(mesh
        .vertices
        .iter()
        .all(|v| v.position.iter().all(|n| n.is_finite())));
    assert!(mesh
        .indices
        .iter()
        .all(|&index| (index as usize) < mesh.vertices.len()));
}

#[test]
fn full_block_positions_translate_cell_and_verify_sides() {
    let mesh = extract_mesh(&one_block_map(full_block()));
    let x = 10.0;
    let y = 20.0;
    let z = 3.0;

    let left = quad_vertices(&mesh, FaceKind::Left);
    assert_eq!(left.len(), 1);
    assert_eq!(
        left[0],
        [
            [x, y, z],
            [x, y + 1.0, z],
            [x, y + 1.0, z + 1.0],
            [x, y, z + 1.0]
        ]
    );

    let right = quad_vertices(&mesh, FaceKind::Right);
    assert_eq!(right.len(), 1);
    assert_eq!(
        right[0],
        [
            [x + 1.0, y, z],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z],
        ]
    );

    let top = quad_vertices(&mesh, FaceKind::Top);
    assert_eq!(top.len(), 1);
    assert_eq!(
        top[0],
        [
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y, z + 1.0],
            [x, y, z + 1.0],
        ]
    );
    // `Top` is the north side, not the lid. The first two points are on z0.
    assert_eq!(top[0][0][2], z);
    assert_eq!(top[0][1][2], z);

    let bottom = quad_vertices(&mesh, FaceKind::Bottom);
    assert_eq!(bottom.len(), 1);
    assert_eq!(
        bottom[0],
        [
            [x, y + 1.0, z],
            [x, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z],
        ]
    );

    let lid = quad_vertices(&mesh, FaceKind::Lid);
    assert_eq!(lid.len(), 1);
    assert_eq!(
        lid[0],
        [
            [x, y, z + 1.0],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x, y + 1.0, z + 1.0],
        ]
    );
}

#[test]
fn full_block_top_side_points_are_correct() {
    let mesh = extract_mesh(&one_block_map(full_block()));
    let top = quad_vertices(&mesh, FaceKind::Top)[0];
    let x = 10.0;
    let y = 20.0;
    let z = 3.0;

    assert_eq!(
        top,
        [
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y, z + 1.0],
            [x, y, z + 1.0],
        ]
    );
}

#[test]
fn matching_flat_left_right_emit_mirrored_reverse_faces() {
    let mut block = empty_block();
    block.left = 1 | 0x1000;
    block.right = 2 | 0x1000;
    let map = one_block_map(block);
    // `one_block_map` places the cell at x=10; camera at its centre selects
    // which of the camera-relative normal/reverse pieces are emitted.
    let cell_x = 10.0;
    let mesh = extract_mesh_with_flat_camera(&map, cell_x + 0.5, 20.0);

    let lefts = quad_vertices(&mesh, FaceKind::Left);
    let rights = quad_vertices(&mesh, FaceKind::Right);
    assert_eq!(lefts.len(), 1);
    assert_eq!(rights.len(), 1);
    assert_eq!(lefts[0][0][0], cell_x + 1.0); // left tile mirrored to east
    assert_eq!(rights[0][0][0], cell_x); // right tile mirrored to west
}

#[test]
fn matching_flat_top_bottom_emit_mirrored_reverse_faces() {
    let mut block = empty_block();
    block.top = 1 | 0x1000;
    block.bottom = 2 | 0x1000;
    let map = one_block_map(block);
    let cell_y = 20.0;
    let mesh = extract_mesh_with_flat_camera(&map, 10.0, cell_y + 0.5);

    let tops = quad_vertices(&mesh, FaceKind::Top);
    let bottoms = quad_vertices(&mesh, FaceKind::Bottom);
    assert_eq!(tops.len(), 1);
    assert_eq!(bottoms.len(), 1);
    assert_eq!(tops[0][0][1], cell_y + 1.0); // top tile mirrored to south
    assert_eq!(bottoms[0][0][1], cell_y); // bottom tile mirrored to north
}

#[test]
fn source_face_inclusion_uses_tile_bits_not_raw_nonzero() {
    assert!(!face_drawn(0));
    assert!(!face_drawn(0xC00)); // high flag bits but tile id 0
    assert!(!face_drawn(0x0400)); // wall bit only
    assert!(!face_drawn(0x8000)); // rotation only
    assert!(face_drawn(1));
    assert!(face_drawn(1 | 0xC00));
    assert!(face_drawn(1 | 0xF000));
    assert!(face_drawn(TILE_COUNT - 1));
    assert!(!face_drawn(TILE_COUNT)); // reserved internal tile ids
    assert!(!face_drawn(0x3FF)); // no normal style tile; special handling in diagonal slopes
}

#[test]
fn blank_faces_are_omitted_and_real_maps_have_drawn_faces() {
    let mut block = full_block();
    block.left = 0xC00; // raw nonzero, tile id zero
    block.right = 0x0400;
    block.top = 0x8000;
    block.bottom = 0;
    block.lid = 0x4000; // raw nonzero, tile id zero
    let mesh = extract_mesh(&one_block_map(block));

    assert_eq!(mesh.triangle_count(), 0);
    assert_eq!(mesh.emitted_cells, 1);
}

#[test]
fn explicit_air_slots_holes_and_column_offsets_are_preserved() {
    let mut map = empty_map();
    map.blocks.push(full_block());
    map.columns[0] = Some(Column {
        height: 5,
        offset: 1,
        block_ids: vec![0, 1, 0, 1],
    });

    let mesh = extract_mesh(&map);

    assert_eq!(mesh.cells, 2); // two referenced blocks; id-0 air slots skipped
    let mut z_values: Vec<f32> = mesh
        .edges
        .iter()
        .filter(|edge| edge.face == FaceKind::Lid)
        .map(|edge| edge.a[2])
        .collect();
    z_values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    // Lid heights are z+1; original cells were at z=2 and z=4.
    assert!(z_values.contains(&3.0));
    assert!(z_values.contains(&5.0));
    assert!(!z_values.contains(&1.0));
    assert!(!z_values.contains(&2.0));
}

#[test]
fn shared_block_ids_and_all_z_layers_are_emitted_per_cell() {
    let mut map = empty_map();
    map.blocks.push(full_block());
    map.columns[4 * 256 + 3] = Some(Column {
        height: 4,
        offset: 0,
        block_ids: vec![1, 1, 1, 1],
    });

    let mesh = extract_mesh(&map);
    assert_eq!(mesh.cells, 4);
    assert_eq!(mesh.emitted_cells, 4);
    assert_eq!(mesh.triangle_count(), 40);
    let bounds = mesh.bounds.unwrap();
    assert_eq!(bounds.min, [3.0, 4.0, 0.0]);
    assert_eq!(bounds.max, [4.0, 5.0, 4.0]);
}

#[test]
fn non_flat_special_blocks_are_skipped_not_approximated_as_cubes() {
    let mut block = full_block();
    block.slope_type = 1 << 2;
    let mesh = extract_mesh(&one_block_map(block));

    assert_eq!(mesh.cells, 1);
    assert_eq!(mesh.emitted_cells, 0);
    assert_eq!(mesh.skipped_cells, 1);
    assert_eq!(mesh.triangle_count(), 0);
}

#[test]
fn malformed_block_references_do_not_panic() {
    let mut map = empty_map();
    map.columns[0] = Some(Column {
        height: 1,
        offset: 0,
        block_ids: vec![99, 0, 1],
    });
    map.blocks.push(full_block());

    let mesh = extract_mesh(&map);
    assert_eq!(mesh.cells, 2); // unresolved id + valid id; id 0 is air
    assert_eq!(mesh.skipped_cells, 1);
    assert_eq!(mesh.emitted_cells, 1);
}

#[test]
fn output_is_deterministic() {
    let map = one_block_map(full_block());
    assert_eq!(extract_mesh(&map), extract_mesh(&map));
}

#[test]
fn local_released_wil_mesh_is_nonempty_and_reload_stable() {
    let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
        return;
    };
    let path = std::path::PathBuf::from(root).join("wil.gmp");
    let Ok(data) = std::fs::read(path) else {
        return;
    };
    let map = gta2_rs::map::parse_gmp(&data).unwrap();

    let first = extract_mesh(&map);
    let second = extract_mesh(&map);
    assert!(first.triangle_count() > 0);
    assert!(first.skipped_cells > 0); // real maps contain accurate-slope phase work
    assert_eq!(first, second);
}
