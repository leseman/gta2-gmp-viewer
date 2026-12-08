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
fn accurate_special_blocks_are_not_approximated_or_skipped() {
    let mut block = full_block();
    block.slope_type = 1 << 2;
    let mesh = extract_mesh(&one_block_map(block));

    assert_eq!(mesh.cells, 1);
    assert_eq!(mesh.emitted_cells, 1);
    assert_eq!(mesh.skipped_cells, 0);
    assert!(mesh.triangle_count() > 0);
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

fn local_quad(mesh: &Mesh3D, face: FaceKind) -> [Point3; 4] {
    let quads = quad_vertices(mesh, face);
    assert_eq!(quads.len(), 1, "expected one {face:?} quad");
    let [x, y, z] = [10.0, 20.0, 3.0];
    quads[0].map(|point| [point[0] - x, point[1] - y, point[2] - z])
}

fn slope_block(slope_idx: u8) -> BlockInfo {
    let mut block = full_block();
    block.slope_type = slope_idx << 2;
    block
}

#[test]
fn north_half_slope_has_exact_gradient_and_lid_heights() {
    let slope = gta2_rs::map::slope_gradient(1 << 2).unwrap();
    assert_eq!(slope.direction, gta2_rs::map::SlopeDirection::North);
    assert_eq!(slope.lower, 0.0);
    assert_eq!(slope.higher, 0.5);

    let mesh = extract_mesh(&one_block_map(slope_block(1)));
    let lid = local_quad(&mesh, FaceKind::Lid);

    // Slope index 1 is the low half of a northward half-height slope.
    assert!((lid[0][2] - 0.5).abs() < 1e-5); // north-west
    assert!((lid[1][2] - 0.5).abs() < 1e-5); // north-east
    assert!((lid[2][2] - 0.0).abs() < 1e-5); // south-east
    assert!((lid[3][2] - 0.0).abs() < 1e-5); // south-west
}

#[test]
fn north_slope_flat_top_stays_on_north_edge() {
    let mut block = empty_block();
    block.top = 5 | 0x1000;
    block.bottom = 6;
    block.slope_type = 0x04;
    let map = one_block_map(block);
    let mesh = extract_mesh_with_flat_camera(&map, 10.0, 20.0);

    let tops = quad_vertices(&mesh, FaceKind::Top);
    assert_eq!(tops.len(), 1, "expected one quad");
    for point in tops[0] {
        assert!((point[1] - 20.0).abs() < 1e-5, "north edge: {point:?}");
    }
}

#[test]
fn north_slope_flat_bottom_only_draws_from_the_south() {
    let mut block = empty_block();
    block.top = 6;
    block.bottom = 5 | 0x1000;
    block.slope_type = 0x04;
    let map = one_block_map(block);

    let north = extract_mesh_with_flat_camera(&map, 10.0, 20.0);
    assert!(north.triangle_count() == 0);

    let south = extract_mesh_with_flat_camera(&map, 10.0, 23.0);
    let bottoms = quad_vertices(&south, FaceKind::Bottom);
    assert_eq!(bottoms.len(), 1);
}

#[test]
fn west_slope_flat_right_only_draws_from_the_east() {
    let mut block = empty_block();
    block.left = 5;
    block.right = 6 | 0x1000;
    block.slope_type = 5 << 2;
    let map = one_block_map(block);

    let west = extract_mesh_with_flat_camera(&map, 10.0, 20.0);
    assert!(quad_vertices(&west, FaceKind::Right).is_empty());

    let east = extract_mesh_with_flat_camera(&map, 13.0, 20.0);
    let rights = quad_vertices(&east, FaceKind::Right);
    assert_eq!(rights.len(), 1);
}

#[test]
fn partial_block_uses_exact_gta2_rectangle_and_full_height() {
    // Slope index 53: partial block left.
    let mesh = extract_mesh(&one_block_map(slope_block(53)));
    let lid = local_quad(&mesh, FaceKind::Lid);

    let rect = gta2_rs::map::partial_block_rect(53 << 2).unwrap();
    assert_eq!(rect, (0.0, 3.0 / 8.0, 0.0, 1.0));
    let (px0, px1, py0, py1) = rect;
    assert!((lid[0][0] - px0).abs() < 1e-5);
    assert!((lid[1][0] - px1).abs() < 1e-5);
    assert!((lid[0][1] - py0).abs() < 1e-5);
    assert!((lid[3][1] - py1).abs() < 1e-5);
    assert!((lid[0][2] - 1.0).abs() < 1e-5);
    assert!((lid[2][2] - 1.0).abs() < 1e-5);
}

#[test]
fn diagonal_wall_up_left_uses_cut_face_and_triangular_lid() {
    let mut block = full_block();
    block.slope_type = 45 << 2;
    let mesh = extract_mesh(&one_block_map(block));

    // Right, diagonal cut, bottom, triangular lid; diagonal output has an
    // intentional duplicated corner in GTA2's quad slots.
    assert!(mesh.triangle_count() >= 8);
    assert!(mesh.triangle_faces.contains(&FaceKind::Right));
    assert!(mesh.triangle_faces.contains(&FaceKind::Bottom));
    assert!(mesh.triangle_faces.contains(&FaceKind::DiagonalLeft));
    assert!(mesh.triangle_faces.contains(&FaceKind::DiagonalRight));
    assert!(mesh
        .vertices
        .iter()
        .all(|v| v.position.iter().all(|n| n.is_finite())));
}

#[test]
fn diagonal_cut_faces_are_emitted_regardless_of_camera_position() {
    // Regression: GTA2-RE's projected-angle cull assumed the engine's fixed
    // camera. Driving it from an orbit camera target degenerated whenever the
    // user focused on the block, so the cut wall vanished and left a
    // see-through hole beside a correctly painted lid.
    for (slope, cut_face) in [
        (45, FaceKind::DiagonalLeft),
        (46, FaceKind::DiagonalRight),
        (47, FaceKind::DiagonalLeft),
        (48, FaceKind::DiagonalRight),
    ] {
        let map = one_block_map(slope_block(slope));
        for (cam_x, cam_y) in [(0.0, 0.0), (10.5, 20.5), (10.0, 20.0), (10.0, 21.0)] {
            let mesh = extract_mesh_with_projection(&map, Gta2Projection { cam_x, cam_y });
            assert!(
                mesh.triangle_faces.contains(&cut_face),
                "slope {slope} cut face missing at camera ({cam_x}, {cam_y})"
            );
        }
    }
}

#[test]
fn bil_diagonal_wall_keeps_its_cut_face_when_camera_focuses_the_cell() {
    // Reproduces the reported case: focusing on bil.gmp (136, 103, 6) used to
    // drop the slope-47 cut wall (tile 345) while its lid (tile 54) remained.
    let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
        return;
    };
    let Ok(data) = std::fs::read(std::path::PathBuf::from(root).join("bil.gmp")) else {
        return;
    };
    let map = gta2_rs::map::parse_gmp(&data).unwrap();
    let mesh = extract_mesh_with_projection(
        &map,
        Gta2Projection {
            cam_x: 136.5,
            cam_y: 103.5,
        },
    );
    assert!(mesh.triangle_faces.iter().enumerate().any(|(index, face)| {
        *face == FaceKind::DiagonalLeft
            && mesh.triangle_tile_ids[index] == 345
            && mesh.triangle_cells[index] == [136, 103, 6]
    }));
}

#[test]
fn triangular_diagonal_peak_has_two_walls_and_no_lid() {
    let mut block = full_block();
    block.slope_type = 49 << 2;
    block.lid = 0x3FF;
    let mesh = extract_mesh(&one_block_map(block));

    assert!(!mesh.triangle_faces.contains(&FaceKind::Lid));
    assert!(mesh
        .vertices
        .iter()
        .all(|v| v.position.iter().all(|n| n.is_finite())));
    // Peak at south-east; diagonal feet at south-west and north-east.
    let max_z = mesh
        .vertices
        .iter()
        .map(|v| v.position[2])
        .fold(0.0, f32::max);
    assert!((max_z - 4.0).abs() < 1e-5); // cell z=3 + full height
}

#[test]
fn triangular_diagonal_chamfer_has_lid_triangle() {
    let mut block = full_block();
    block.slope_type = 51 << 2;
    let mesh = extract_mesh(&one_block_map(block));

    assert!(mesh.triangle_faces.contains(&FaceKind::DiagonalLid));
    assert!(mesh
        .vertices
        .iter()
        .all(|v| v.position.iter().all(|n| n.is_finite())));
}

#[test]
fn triangular_diagonal_applies_flip_to_cut_face_uvs_once() {
    // bil.gmp cell (236,190,3): a lidless triangular slope whose cut face is
    // the left wall, tile 769 with the flip bit and a 180 degree rotation.
    // Applying the flip/rotation transform twice (once when building the
    // triangle, once when adding it) cancels the flip and shows the tile
    // mirrored, so the final UVs must match a single application.
    let mut block = full_block();
    block.slope_type = 51 << 2;
    block.lid = 0x3FF;
    block.left = 0xA301;
    let mesh = extract_mesh(&one_block_map(block));

    let index = mesh
        .triangle_tile_ids
        .iter()
        .position(|&tile| tile == 769)
        .expect("cut face tile 769 was not emitted");
    // Canonical triangle (0.5,0), (1,1), (0,1) flipped in u and rotated 180°.
    assert_eq!(
        mesh.triangle_uvs[index],
        [[0.5, 1.0], [1.0, 0.0], [0.0, 0.0]]
    );
}

#[test]
fn bil_flipped_triangular_cut_face_uses_flipped_uvs() {
    let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
        return;
    };
    let Ok(data) = std::fs::read(std::path::PathBuf::from(root).join("bil.gmp")) else {
        return;
    };
    let map = gta2_rs::map::parse_gmp(&data).unwrap();
    let mesh = extract_mesh(&map);
    let index = mesh
        .triangle_tile_ids
        .iter()
        .enumerate()
        .find(|(index, &tile)| tile == 769 && mesh.triangle_cells[*index] == [236, 190, 3])
        .map(|(index, _)| index)
        .expect("flipped left cut face at (236,190,3) was not emitted");
    assert_eq!(
        mesh.triangle_uvs[index],
        [[0.5, 1.0], [1.0, 0.0], [0.0, 0.0]]
    );
}

#[test]
fn every_gta2_slope_type_emits_finite_deterministic_geometry() {
    for slope_idx in 0_u8..=61 {
        let map = one_block_map(slope_block(slope_idx));
        let first = extract_mesh(&map);
        let second = extract_mesh(&map);
        assert_eq!(first, second, "slope index {slope_idx}");
        assert!(
            first
                .vertices
                .iter()
                .all(|v| v.position.iter().all(|n| n.is_finite())),
            "non-finite output for slope index {slope_idx}"
        );
        assert!(
            first
                .indices
                .iter()
                .all(|&index| (index as usize) < first.vertices.len()),
            "bad index for slope index {slope_idx}"
        );
    }
}

#[test]
fn lidless_and_chamfer_triangular_diagonals_differ() {
    let mut peak = slope_block(49);
    peak.lid = 0x3FF;
    let peak_mesh = extract_mesh(&one_block_map(peak));
    let chamfer_mesh = extract_mesh(&one_block_map(slope_block(49)));

    assert_ne!(peak_mesh, chamfer_mesh);
}

#[test]
fn mesh_filters_apply_inclusive_region_z_and_reset() {
    let mut map = empty_map();
    map.blocks.push(full_block());
    map.columns[0] = Some(Column {
        height: 3,
        offset: 0,
        block_ids: vec![1, 1, 1],
    });
    map.columns[1] = Some(Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });

    let projection = Gta2Projection::default();
    let region = MeshFilter {
        x_min: 0,
        x_max: 0,
        y_min: 0,
        y_max: 0,
        z_min: 1,
        z_max: 2,
    };
    let mesh = extract_mesh_with_projection_filtered(&map, projection, region);
    assert_eq!(mesh.cells, 2); // id-0/air and out-of-range cells omitted
    assert_eq!(mesh.emitted_cells, 2);

    let mut reset = region;
    reset.reset();
    assert_eq!(reset, MeshFilter::default());
    let mesh = extract_mesh_with_projection_filtered(&map, projection, reset);
    assert_eq!(mesh.cells, 4); // three cells in column x=0 + one in column x=1
}

#[test]
fn output_is_deterministic() {
    let map = one_block_map(full_block());
    assert_eq!(extract_mesh(&map), extract_mesh(&map));
}

#[test]
fn local_released_city_and_multiplayer_maps_extract_accurately() {
    let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
        return;
    };
    let root = std::path::PathBuf::from(root);

    for name in [
        "wil.gmp",
        "ste.gmp",
        "bil.gmp",
        "wil-multi.gmp",
        "ste.gmp",
        "bil-multi.gmp",
        "mp1-comp.gmp",
        "mp2-comp.gmp",
        "mp5-comp.gmp",
        "lorne2e.gmp",
        "mike1e.gmp",
    ] {
        let Ok(data) = std::fs::read(root.join(name)) else {
            continue;
        };
        let map = gta2_rs::map::parse_gmp(&data).unwrap();
        let mesh = extract_mesh(&map);
        assert!(mesh.triangle_count() > 0, "{name}");
        assert_eq!(mesh.skipped_cells, 0, "{name}");
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.position.iter().all(|n| n.is_finite())),
            "{name}"
        );
        assert!(
            mesh.indices
                .iter()
                .all(|&index| (index as usize) < mesh.vertices.len()),
            "{name}"
        );
    }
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
    assert_eq!(first.skipped_cells, 0);
    assert_eq!(first, second);
}
