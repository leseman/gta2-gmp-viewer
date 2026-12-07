use super::*;
use gta2_rs::map::{BlockInfo, Column, GmpMap};

fn chunk(chunk_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(chunk_type);
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

fn minimal_container(version: u16, chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(GBMP_MAGIC);
    bytes.extend_from_slice(&version.to_le_bytes());
    for chunk in chunks {
        bytes.extend_from_slice(chunk);
    }
    bytes
}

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

#[test]
fn empty_map_has_zero_mesh_input() {
    let map = empty_map();
    let summary = MapSummary::from_map(&map);

    assert_eq!(summary.num_blocks, 1);
    assert_eq!(summary.referenced_blocks, 0);
    assert_eq!(summary.occupied_cells, 0);
    assert_eq!(summary.occupied_columns, 0);
    assert_eq!(summary.min_z, None);
    assert_eq!(summary.max_z, None);
    assert_eq!(summary.nonzero_face_words, [0; 5]);
    assert!(summary.slope_type_counts.is_empty());
}

#[test]
fn one_referenced_block_is_summarized() {
    let mut map = empty_map();
    let block = BlockInfo {
        left: 1,
        right: 0xC00,
        top: 2,
        bottom: 3,
        lid: 4,
        arrows: 0xA5,
        slope_type: (49 << 2) | 3,
    };
    map.blocks.push(block);
    map.columns[2 * 256 + 1] = Some(Column {
        height: 4,
        offset: 3,
        block_ids: vec![1],
    });

    let summary = MapSummary::from_map(&map);

    assert_eq!(summary.referenced_blocks, 1);
    assert_eq!(summary.occupied_cells, 1);
    assert_eq!(summary.occupied_columns, 1);
    assert_eq!(summary.min_z, Some(3));
    assert_eq!(summary.max_z, Some(3));
    assert_eq!(summary.slope_type_counts.get(&((49 << 2) | 3)), Some(&1));
    assert_eq!(summary.slope_index_counts.get(&49), Some(&1));
    assert_eq!(summary.ground_type_counts.get(&3), Some(&1));
    assert_eq!(summary.nonzero_face_words, [1, 1, 1, 1, 1]);
    assert_eq!(summary.nonzero_tile_face_words, [1, 0, 1, 1, 1]);
}

#[test]
fn explicit_air_slots_and_holes_do_not_count_as_occupied() {
    let mut map = empty_map();
    map.columns[0] = Some(Column {
        height: 5,
        offset: 0,
        block_ids: vec![0, 1, 0],
    });
    map.blocks.push(empty_block());

    let summary = MapSummary::from_map(&map);

    assert_eq!(summary.occupied_columns, 1);
    assert_eq!(summary.occupied_cells, 1);
    assert_eq!(summary.populated_slots, 1);
    assert_eq!(summary.empty_columns, 0);
    assert_eq!(summary.min_z, Some(1));
    assert_eq!(summary.max_z, Some(1));
}

#[test]
fn inventory_lists_known_and_unknown_chunks_in_order() {
    let data = minimal_container(
        500,
        &[
            chunk(b"EDIT", &[1, 2, 3]),
            chunk(b"DMAP", &[]),
            chunk(b"XXXX", &[4, 5]),
            chunk(b"CMAP", &[]),
        ],
    );

    let inventory = inspect_container(&data).unwrap();

    assert_eq!(inventory.version_code, 500);
    assert_eq!(inventory.file_len, data.len());
    assert_eq!(inventory.chunk_names(), ["EDIT", "DMAP", "XXXX", "CMAP"]);
    assert!(inventory.has_dmap());
    assert!(inventory.has_cmap());
    assert!(inventory.has_chunk(b"XXXX"));
    assert_eq!(inventory.chunks[0].offset, 6);
    assert_eq!(inventory.chunks[0].payload_offset, 14);
    assert_eq!(inventory.chunks[0].size, 3);
}

#[test]
fn inventory_accepts_empty_containers_and_other_versions() {
    let data = minimal_container(499, &[]);
    let inventory = inspect_container(&data).unwrap();

    assert_eq!(inventory.version_code, 499);
    assert!(inventory.chunks.is_empty());
    assert!(!inventory.has_dmap());
}

#[test]
fn inventory_rejects_invalid_magic_and_short_headers() {
    assert!(inspect_container(&[]).unwrap_err().contains("truncated"));
    assert!(inspect_container(b"GBMP\0")
        .unwrap_err()
        .contains("truncated"));
    assert!(inspect_container(b"NOPE\0\0").unwrap_err().contains("GBMP"));
}

#[test]
fn inventory_rejects_truncated_chunks() {
    let mut short_header = minimal_container(500, &[]);
    short_header.extend_from_slice(b"DM");
    let error = inspect_container(&short_header).unwrap_err();
    assert!(error.contains("truncated chunk header"), "{error}");

    let mut short_payload = minimal_container(500, &[]);
    short_payload.extend_from_slice(b"DMAP");
    short_payload.extend_from_slice(&10_u32.to_le_bytes());
    short_payload.extend_from_slice(&[0, 1]);
    let error = inspect_container(&short_payload).unwrap_err();
    assert!(error.contains("exceeds file size"), "{error}");
}

#[test]
fn inventory_rejects_impossible_chunk_sizes() {
    let mut data = minimal_container(500, &[]);
    data.extend_from_slice(b"XXXX");
    data.extend_from_slice(&u32::MAX.to_le_bytes());

    let error = inspect_container(&data).unwrap_err();
    // On 64-bit hosts checked_add succeeds, but the bounds check rejects it.
    assert!(
        error.contains("exceeds file size") || error.contains("impossible size"),
        "{error}"
    );
}
