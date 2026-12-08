use super::*;

fn psx_chunk(payload: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(b"CMAP");
    data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    data.extend_from_slice(payload);
    data
}

fn complete_block(lid: u16, slope_type: u8) -> Vec<u8> {
    let mut block = Vec::new();
    block.extend_from_slice(&1_u16.to_le_bytes());
    block.extend_from_slice(&2_u16.to_le_bytes());
    block.extend_from_slice(&3_u16.to_le_bytes());
    block.extend_from_slice(&4_u16.to_le_bytes());
    block.extend_from_slice(&lid.to_le_bytes());
    block.push(0xA5);
    block.push(slope_type);
    block
}

fn partial_block(lid: u16, slope_type: u8) -> Vec<u8> {
    let mut partial = Vec::new();
    partial.extend_from_slice(&lid.to_le_bytes());
    partial.push(0x55);
    partial.push(slope_type);
    partial
}

fn empty_complete() -> Vec<u8> {
    vec![0; BLOCK_INFO_SIZE]
}

fn minimal_psx(column_id: u16, complete: Vec<u8>, partial: Vec<u8>) -> Vec<u8> {
    let mut payload = vec![0; MAP_CELLS * 2];
    payload[2..4].copy_from_slice(&1_u16.to_le_bytes()); // base cell 1 -> column word 1
    let num_complete = complete.len() / BLOCK_INFO_SIZE;
    let num_partial = partial.len() / PARTIAL_BLOCK_INFO_SIZE;

    let mut column = vec![0; 2]; // reserve column word 0
    column.extend_from_slice(&1_u8.to_le_bytes()); // height
    column.extend_from_slice(&0_u8.to_le_bytes()); // offset
    column.extend_from_slice(&column_id.to_le_bytes());
    let column_words = u16::try_from(column.len() / 2).unwrap();
    payload.extend_from_slice(&column_words.to_le_bytes());
    payload.extend_from_slice(&column);
    payload.resize(payload.len() + FIRST_PADDING_BYTES, 0);
    payload.extend_from_slice(&(num_complete as u16).to_le_bytes());
    payload.extend_from_slice(&complete);
    payload.resize(payload.len() + SECOND_PADDING_BYTES, 0);
    payload.extend_from_slice(&(num_partial as u16).to_le_bytes());
    payload.extend_from_slice(&partial);
    psx_chunk(&payload)
}

#[test]
fn ps1_magic_is_detected_separately_from_pc_magic() {
    let data = psx_chunk(&[]);
    assert!(is_psx_gmp(&data));
    assert!(!data.starts_with(b"GBMP"));
    assert!(!is_psx_gmp(b""));
    assert!(!is_psx_gmp(b"GBMP\0\0"));
}

#[test]
fn complete_blocks_are_unchanged_and_id_zero_is_reserved() {
    let mut complete = empty_complete();
    complete.extend(complete_block(5, 0)); // output id 1
    let map = parse_psx_gmp(&minimal_psx(1, complete, Vec::new())).unwrap();

    assert_eq!(map.blocks.len(), 2);
    let block = map.blocks[1];
    assert_eq!(block.left, 1);
    assert_eq!(block.right, 2);
    assert_eq!(block.top, 3);
    assert_eq!(block.bottom, 4);
    assert_eq!(block.lid, 5);
    assert_eq!(block.arrows, 0xA5);
    let cell = map.columns[1].as_ref().unwrap();
    assert_eq!(cell.height, 1);
    assert_eq!(cell.offset, 0);
    assert_eq!(cell.block_ids, vec![1]);
    assert!(map.block_at(1, 0, 0).is_some());
}

#[test]
fn lid_only_blocks_become_blank_side_blocks() {
    let map = parse_psx_gmp(&minimal_psx(
        PARTIAL_BLOCKD_SHIFT,
        empty_complete(),
        partial_block(0x4005, 3),
    ))
    .unwrap();

    assert_eq!(map.blocks.len(), 2);
    let block = map.blocks[1];
    assert_eq!(block.left, 0);
    assert_eq!(block.right, 0);
    assert_eq!(block.top, 0);
    assert_eq!(block.bottom, 0);
    assert_eq!(block.lid, 0x4005);
    assert_eq!(block.arrows, 0x55);
    assert_eq!(block.slope_type, 3);
    assert_eq!(map.columns[1].as_ref().unwrap().block_ids, vec![1]);
}

#[test]
fn partial_id_offset_follows_complete_block_count() {
    let mut complete = empty_complete();
    complete.extend(complete_block(5, 0)); // num_complete=2
    let map = parse_psx_gmp(&minimal_psx(
        PARTIAL_BLOCKD_SHIFT,
        complete,
        partial_block(5, 0),
    ))
    .unwrap();

    assert_eq!(map.blocks.len(), 3);
    assert_eq!(map.columns[1].as_ref().unwrap().block_ids, vec![2]);
}

#[test]
fn dummy_lid_restoration_only_applies_to_triangular_diagonal_slopes() {
    let mut complete = empty_complete();
    complete.extend(complete_block(384, 49 << 2));
    let map = parse_psx_gmp(&minimal_psx(1, complete, Vec::new())).unwrap();
    assert_eq!(map.blocks[1].lid & 0x03FF, 0x03FF);

    let mut complete = empty_complete();
    complete.extend(complete_block(384, 45 << 2));
    let map = parse_psx_gmp(&minimal_psx(1, complete, Vec::new())).unwrap();
    assert_eq!(map.blocks[1].lid & 0x03FF, 384);
}

#[test]
fn lid_only_dummy_lid_restoration_is_applied() {
    let map = parse_psx_gmp(&minimal_psx(
        PARTIAL_BLOCKD_SHIFT,
        empty_complete(),
        partial_block(384, 49 << 2),
    ))
    .unwrap();
    assert_eq!(map.blocks[1].lid & 0x03FF, 0x03FF);
}

#[test]
fn explicit_air_slots_and_column_offsets_are_preserved() {
    let mut base = vec![[0u16; 256]; 256];
    base[0][1] = 1;
    // reserve word 0; column at word 1: h=3,o=1, ids=[air,complete]
    let column_data = [
        0, 0, // reserved column word 0
        3, 1, // height, offset
        0, 0, // air id at z=1
        1, 0, // complete id at z=2
    ];
    let columns = read_columns(&base, &column_data, 2, 0).unwrap(); // id0 + id1
    let cell = columns[1].as_ref().unwrap();
    assert_eq!(cell.height, 3);
    assert_eq!(cell.offset, 1);
    assert_eq!(cell.block_ids, vec![0, 1]);
}

#[test]
fn local_ps1_maps_when_test_data_is_set() {
    let Some(root) = std::env::var_os("GMP_VIEWER_PS1_DATA") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let mut paths = vec![
        root.join("BIL.GMP"),
        root.join("STE.GMP"),
        root.join("WIL.GMP"),
    ];
    if let Ok(entries) = std::fs::read_dir(root.join("BONUS")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("gmp"))
            {
                paths.push(path);
            }
        }
    }

    let mut checked = 0usize;
    for path in paths {
        if !path.exists() {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let map = parse_psx_gmp(&data).unwrap();
        let mesh =
            crate::mesh::extract_mesh_with_projection(&map, crate::mesh::Gta2Projection::default());
        assert!(mesh.triangle_count() > 0, "{}", path.display());
        assert_eq!(mesh.skipped_cells, 0, "{}", path.display());
        checked += 1;
    }
    assert!(
        checked > 0,
        "no PS1 GMP files found under {}",
        root.display()
    );
}

#[test]
fn invalid_chunk_and_column_data_are_errors_not_panics() {
    assert!(parse_psx_gmp(b"").is_err());
    assert!(parse_psx_gmp(b"CMAP").is_err());
    assert!(parse_psx_gmp(b"CMAP\xff\xff\xff\xff").is_err());

    let mut truncated = minimal_psx(0, empty_complete(), Vec::new());
    truncated.truncate(100);
    let payload_len = truncated.len().saturating_sub(8);
    truncated[4..8].copy_from_slice(&(payload_len as u32).to_le_bytes());
    assert!(parse_psx_gmp(&truncated).is_err());
}

fn append_named_chunk(mut data: Vec<u8>, name: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    data.extend_from_slice(name);
    data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    data.extend_from_slice(payload);
    data
}

#[test]
fn ps1_zone_anim_rgen_and_psxm_metadata_are_parsed() {
    let mut data = minimal_psx(0, empty_complete(), Vec::new());

    let zone_name = b"test";
    let mut zone = vec![1, 2, 3, 4, 5, zone_name.len() as u8];
    zone.extend_from_slice(zone_name);
    data = append_named_chunk(data, b"ZONE", &zone);

    let anim = [
        1, 0, // base
        4, // frame rate
        0, // repeat
        1, // animation length
        0, // unused
        1, 0, // first frame
    ];
    data = append_named_chunk(data, b"ANIM", &anim);

    let mut rgen = vec![0; RGEN_CHUNK_LEN];
    rgen[0] = 1;
    rgen[1] = 0x55;
    rgen[2] = 2;
    rgen[3] = 0xAA;
    rgen[4] = 3;
    rgen[8] = 10;
    rgen[9] = 11;
    rgen[10] = 12;
    rgen[11] = 13;
    let horizontal = RGEN_HORIZONTAL_OFFSET;
    rgen[horizontal..horizontal + 2].copy_from_slice(&4_u16.to_le_bytes());
    rgen[horizontal + 2..horizontal + 4].copy_from_slice(&5_u16.to_le_bytes());
    rgen[horizontal + 4..horizontal + 8].copy_from_slice(&[20, 21, 22, 23]);
    let vertical = RGEN_VERTICAL_OFFSET;
    rgen[vertical..vertical + 2].copy_from_slice(&6_u16.to_le_bytes());
    rgen[vertical + 2..vertical + 4].copy_from_slice(&7_u16.to_le_bytes());
    rgen[vertical + 4..vertical + 8].copy_from_slice(&[30, 31, 32, 33]);
    let counts = RGEN_COUNTS_OFFSET;
    rgen[counts..counts + 2].copy_from_slice(&1_u16.to_le_bytes());
    rgen[counts + 2..counts + 4].copy_from_slice(&1_u16.to_le_bytes());
    rgen[counts + 4..counts + 6].copy_from_slice(&1_u16.to_le_bytes());
    data = append_named_chunk(data, b"RGEN", &rgen);

    let mut psxm = vec![0; 1024 * 4];
    psxm[0..2].copy_from_slice(&17_u16.to_le_bytes());
    psxm[2..4].copy_from_slice(&0xAA55_u16.to_le_bytes());
    psxm[4..6].copy_from_slice(&9_u16.to_le_bytes());
    data = append_named_chunk(data, b"PSXM", &psxm);

    let details = parse_psx_gmp_with_metadata(&data).unwrap();
    assert!(details
        .chunks
        .iter()
        .any(|chunk| &chunk.chunk_type == b"ZONE"));
    assert!(details
        .chunks
        .iter()
        .any(|chunk| &chunk.chunk_type == b"ANIM"));
    assert!(details
        .chunks
        .iter()
        .any(|chunk| &chunk.chunk_type == b"RGEN"));
    assert!(details
        .chunks
        .iter()
        .any(|chunk| &chunk.chunk_type == b"PSXM"));

    let zone = &details.map.zones[0];
    assert_eq!(zone.zone_type, 1);
    assert_eq!((zone.x, zone.y, zone.w, zone.h), (2, 3, 4, 5));
    assert_eq!(zone.name, "test");

    let animation = &details.map.tile_animations[0];
    assert_eq!(animation.base, 1);
    assert_eq!(animation.frame_rate, 4);
    assert_eq!(animation.repeat, 0);
    assert_eq!(animation.tiles, vec![1]);
    assert_eq!(details.map.zone_info_indices, vec![0]);
    assert_eq!(details.map.zone_infos.len(), 1);

    let rgen = details.rgen.unwrap();
    assert_eq!(rgen.junction_count, 1);
    assert_eq!(rgen.horizontal_segment_count, 1);
    assert_eq!(rgen.vertical_segment_count, 1);
    let junction = rgen.junctions[0];
    assert_eq!(junction.north.junction_id, 1);
    assert_eq!(junction.north.arrows, 0x55);
    assert_eq!(junction.south.junction_id, 2);
    assert_eq!(junction.south.arrows, 0xAA);
    assert_eq!(junction.east.junction_id, 3);
    assert_eq!(
        (
            junction.min_x,
            junction.min_y,
            junction.max_x,
            junction.max_y
        ),
        (10, 11, 12, 13)
    );
    assert_eq!(
        rgen.horizontal_segments[0],
        RgenSegment {
            junction1: 4,
            junction2: 5,
            min_x: 20,
            min_y: 21,
            max_x: 22,
            max_y: 23
        }
    );
    assert_eq!(
        rgen.vertical_segments[0],
        RgenSegment {
            junction1: 6,
            junction2: 7,
            min_x: 30,
            min_y: 31,
            max_x: 32,
            max_y: 33
        }
    );

    let psxm = details.psxm.unwrap();
    assert_eq!(psxm.mappings.len(), 1024);
    assert_eq!(psxm.mappings[0].psx_tile, 17);
    assert_eq!(psxm.mappings[0].reserved, 0xAA55);
    assert_eq!(psxm.mappings[1].psx_tile, 9);
}
