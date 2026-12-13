//! Convert a parsed GTA1 `.CMP` map into the viewer's synthetic `GmpMap`.
//!
//! GTA1 stores six block levels per column, ground first after reversing the
//! on-disk order, and packs slopes/surfaces/face bytes differently from GTA2.
//! This module keeps the geometry that `src/mesh.rs` already understands and
//! does not attempt to decode `.G24` tile graphics.

use gta2_rs::map::{BlockInfo, BlockType, Column, GmpMap, GmpZone};
use std::collections::HashMap;

use super::cmp::{CmpBlock, CmpMap, NavSector};

/// First atlas slot reserved for GTA1 lid tiles. Side face bytes map to slots
/// `1..=255`, so lids occupy `257..=511` without colliding with them.
pub const GTA1_LID_TILE_BASE: u16 = 256;

/// GTA2 zone type used for GTA1 nav_data area names.
pub use crate::zones::GTA1_NAV_ZONE_TYPE;

const MAP_CELLS: usize = 256 * 256;
const BLOCK_TYPE_MASK: u8 = 0x07;
const FLIP_TOP_BOTTOM: u8 = 0x20;
const FLIP_LEFT_RIGHT: u8 = 0x40;

/// Convert a parsed CMP map into a `GmpMap` whose columns run ground-first.
pub fn convert(cmp: &CmpMap, nav_sectors: &[NavSector]) -> Result<GmpMap, String> {
    let mut pool = BlockPool::new();
    let mut columns = Vec::with_capacity(MAP_CELLS);

    for column in &cmp.columns {
        let Some(column) = column else {
            columns.push(None);
            continue;
        };

        let mut block_ids = Vec::with_capacity(column.block_ids.len());
        for (slot, &raw_id) in column.block_ids.iter().enumerate() {
            let raw = cmp.blocks.get(usize::from(raw_id)).ok_or_else(|| {
                format!("GTA1 CMP column references missing block record {raw_id}")
            })?;
            let above = column
                .block_ids
                .get(slot + 1)
                .and_then(|&id| cmp.blocks.get(usize::from(id)))
                .map(CmpBlock::block_type);
            let surface = effective_surface(raw, above);
            block_ids.push(pool.convert(raw_id, raw, surface)?);
        }

        // GTA1 ground level is the bottom of the six-level array. GTA2's
        // viewer uses z = 0 for the ground, so the ground-first `block_ids`
        // stack starts at offset 0 and the air above it is implicit.
        columns.push(Some(Column {
            offset: 0,
            height: u8::try_from(block_ids.len())
                .map_err(|_| "GTA1 CMP column has more than 255 blocks".to_string())?,
            block_ids,
        }));
    }

    // Convert GTA1 nav_data sectors to GTA2 navigation zones so the existing
    // zone overlay and menu work unchanged.
    let zones = nav_sectors
        .iter()
        .filter(|sector| !sector.name.is_empty() && (sector.w > 0 && sector.h > 0))
        .map(|sector| GmpZone {
            zone_type: GTA1_NAV_ZONE_TYPE,
            x: sector.x,
            y: sector.y,
            w: sector.w,
            h: sector.h,
            name: sector.name.clone(),
        })
        .collect();

    Ok(GmpMap {
        // The viewer treats `columns` as authoritative; `base` is only used
        // while parsing GBMP containers.
        base: vec![[0u16; 256]; 256],
        columns,
        blocks: pool.blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones,
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    })
}

/// Whether a record actually contributes geometry. A block with no faces and
/// no slope only carries a surface type for the block below.
fn has_graphics(block: &CmpBlock) -> bool {
    block.left != 0
        || block.right != 0
        || block.top != 0
        || block.bottom != 0
        || block.lid != 0
        || block.slope() != 0
}

/// Map a GTA1 block type to a GTA2 surface, with the "type lives above the
/// graphic" rule for type-0 records that still carry faces or a slope.
fn effective_surface(block: &CmpBlock, above: Option<u8>) -> BlockType {
    if !has_graphics(block) {
        return BlockType::Air;
    }

    match above.map(|kind| kind & BLOCK_TYPE_MASK) {
        Some(2) => BlockType::Road,
        Some(3) => BlockType::Pavement,
        Some(1 | 4 | 5) => BlockType::Field,
        _ => match block.block_type() & BLOCK_TYPE_MASK {
            0 => BlockType::Field,
            2 => BlockType::Road,
            3 => BlockType::Pavement,
            _ => BlockType::Field,
        },
    }
}

fn side_face(byte: u8, flip: bool) -> u16 {
    if byte == 0 {
        0
    } else {
        u16::from(byte) | if flip { 1 << 13 } else { 0 }
    }
}

fn lid_face(byte: u8, rotation: u8) -> u16 {
    if byte == 0 {
        0
    } else {
        (GTA1_LID_TILE_BASE + u16::from(byte)) | (u16::from(rotation & 0x03) << 14)
    }
}

fn converted_block(block: &CmpBlock, surface: BlockType) -> BlockInfo {
    let flip_left_right = block.type_map_ext & FLIP_LEFT_RIGHT != 0;
    let flip_top_bottom = block.type_map_ext & FLIP_TOP_BOTTOM != 0;
    let slope_type = (block.slope() << 2) | surface as u8;

    BlockInfo {
        left: side_face(block.left, flip_left_right),
        right: side_face(block.right, flip_left_right),
        top: side_face(block.top, flip_top_bottom),
        bottom: side_face(block.bottom, flip_top_bottom),
        lid: lid_face(block.lid, block.lid_rotation()),
        arrows: 0,
        slope_type,
    }
}

fn air_block() -> BlockInfo {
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

/// Deduplicated converted block pool. Id 0 is reserved for air because the
/// mesh extractor skips `block_id == 0`.
struct BlockPool {
    blocks: Vec<BlockInfo>,
    ids: HashMap<(u16, u8), u16>,
}

impl BlockPool {
    fn new() -> Self {
        Self {
            blocks: vec![air_block()],
            ids: HashMap::new(),
        }
    }

    fn convert(&mut self, raw_id: u16, raw: &CmpBlock, surface: BlockType) -> Result<u16, String> {
        let key = (raw_id, surface as u8);
        if let Some(&id) = self.ids.get(&key) {
            return Ok(id);
        }
        if self.blocks.len() > usize::from(u16::MAX) {
            return Err("GTA1 CMP needs more than 65,535 converted block records".to_string());
        }

        let id = self.blocks.len() as u16;
        self.blocks.push(converted_block(raw, surface));
        self.ids.insert(key, id);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_and_lid_faces_use_disjoint_atlas_slots() {
        let block = CmpBlock {
            type_map: 0,
            type_map_ext: 0,
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid: 5,
        };
        let converted = converted_block(&block, BlockType::Field);
        assert_eq!(converted.left, 1);
        assert_eq!(converted.right, 2);
        assert_eq!(converted.top, 3);
        assert_eq!(converted.bottom, 4);
        assert_eq!(converted.lid, GTA1_LID_TILE_BASE + 5);
    }

    #[test]
    fn flip_bits_only_affect_their_face_pairs() {
        let block = CmpBlock {
            type_map: 0,
            type_map_ext: FLIP_TOP_BOTTOM | FLIP_LEFT_RIGHT,
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid: 5,
        };
        let converted = converted_block(&block, BlockType::Field);
        assert_eq!(converted.left, 1 | (1 << 13));
        assert_eq!(converted.right, 2 | (1 << 13));
        assert_eq!(converted.top, 3 | (1 << 13));
        assert_eq!(converted.bottom, 4 | (1 << 13));
        assert_eq!(converted.lid, GTA1_LID_TILE_BASE + 5);
    }

    #[test]
    fn lid_rotation_uses_the_face_rotation_bits() {
        for rotation in 0..=3u8 {
            let block = CmpBlock {
                type_map: u16::from(rotation) << 14,
                type_map_ext: 0,
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 7,
            };
            let converted = converted_block(&block, BlockType::Field);
            assert_eq!(converted.lid >> 14, u16::from(rotation));
        }
    }

    #[test]
    fn type_only_blocks_are_air_and_graphic_blocks_fall_back_to_the_block_above() {
        let empty = CmpBlock {
            type_map: 2 << 4,
            type_map_ext: 0,
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
        };
        assert_eq!(effective_surface(&empty, None), BlockType::Air);

        let graphic = CmpBlock {
            type_map: 0,
            type_map_ext: 0,
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 1,
        };
        assert_eq!(effective_surface(&graphic, Some(2)), BlockType::Road);
        assert_eq!(effective_surface(&graphic, Some(3)), BlockType::Pavement);
        assert_eq!(effective_surface(&graphic, Some(1)), BlockType::Field);
        assert_eq!(effective_surface(&graphic, Some(4)), BlockType::Field);
        assert_eq!(effective_surface(&graphic, Some(5)), BlockType::Field);
        assert_eq!(effective_surface(&graphic, Some(0)), BlockType::Field);
        assert_eq!(effective_surface(&graphic, None), BlockType::Field);
    }

    #[test]
    fn own_block_types_map_to_gta2_surfaces() {
        let surface = |kind: u8| {
            let block = CmpBlock {
                type_map: u16::from(kind) << 4,
                type_map_ext: 0,
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 1,
            };
            effective_surface(&block, None)
        };
        assert_eq!(surface(0), BlockType::Field);
        assert_eq!(surface(1), BlockType::Field);
        assert_eq!(surface(2), BlockType::Road);
        assert_eq!(surface(3), BlockType::Pavement);
        assert_eq!(surface(4), BlockType::Field);
        assert_eq!(surface(5), BlockType::Field);
        assert_eq!(surface(6), BlockType::Field);
        assert_eq!(surface(7), BlockType::Field);
    }

    #[test]
    fn slope_packs_above_the_surface_bits() {
        for slope in 0..=44u8 {
            let block = CmpBlock {
                type_map: u16::from(slope) << 8,
                type_map_ext: 0,
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 1,
            };
            let converted = converted_block(&block, BlockType::Pavement);
            assert_eq!(converted.slope_type, (slope << 2) | 2);
        }
    }
}
