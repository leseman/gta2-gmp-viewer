//! Read-only GMP container inventory and map statistics.
//!
//! Block decoding is deliberately delegated to `gta2_rs::map::parse_gmp`.
//! This module only reads chunk boundaries and summarizes the resulting map.

use gta2_rs::map::{face_tile, BlockInfo, GmpMap};
use std::collections::{BTreeMap, HashSet};

pub const GBMP_MAGIC: &[u8; 4] = b"GBMP";
pub const CMAP_CHUNK: &[u8; 4] = b"CMAP";
pub const DMAP_CHUNK: &[u8; 4] = b"DMAP";

/// One chunk in a GMP container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkInfo {
    /// Four-byte chunk type. Unknown types are retained.
    pub chunk_type: [u8; 4],
    /// Payload size in bytes, excluding the eight-byte chunk header.
    pub size: u32,
    /// Byte offset of the chunk header in the source file.
    pub offset: usize,
    /// Byte offset of the chunk payload in the source file.
    pub payload_offset: usize,
}

impl ChunkInfo {
    /// Displayable chunk type, without assuming valid UTF-8.
    pub fn name(&self) -> String {
        display_bytes(&self.chunk_type)
    }
}

/// Container-level information not returned by `gta2_rs::map::parse_gmp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmpInventory {
    /// Bytes 0..4, normally `GBMP`.
    pub file_type: [u8; 4],
    /// Container version from bytes 4..6. Version 500 occurs in released PC maps.
    pub version_code: u16,
    /// Complete chunks in file order.
    pub chunks: Vec<ChunkInfo>,
    /// Total source length in bytes.
    pub file_len: usize,
}

impl GmpInventory {
    pub fn has_chunk(&self, chunk_type: &[u8; 4]) -> bool {
        self.chunks
            .iter()
            .any(|chunk| &chunk.chunk_type == chunk_type)
    }

    pub fn has_dmap(&self) -> bool {
        self.has_chunk(DMAP_CHUNK)
    }

    pub fn has_cmap(&self) -> bool {
        self.has_chunk(CMAP_CHUNK)
    }

    #[cfg(test)]
    pub fn chunk_names(&self) -> Vec<String> {
        self.chunks.iter().map(ChunkInfo::name).collect()
    }
}

/// Scan a GMP container without decoding blocks.
pub fn inspect_container(data: &[u8]) -> Result<GmpInventory, String> {
    if data.len() < 6 {
        return Err(format!(
            "truncated GMP header: need 6 bytes, found {}",
            data.len()
        ));
    }
    if &data[0..4] != GBMP_MAGIC {
        return Err("not a valid GMP file (missing GBMP magic)".to_string());
    }

    let file_type = [data[0], data[1], data[2], data[3]];
    let version_code = u16::from_le_bytes([data[4], data[5]]);
    let mut chunks = Vec::new();
    let mut offset = 6usize;

    while offset < data.len() {
        if data.len() - offset < 8 {
            return Err(format!(
                "truncated chunk header at byte {offset}: {} byte(s) remaining",
                data.len() - offset
            ));
        }

        let chunk_type = [
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ];
        let size = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]);
        let payload_offset = offset + 8;
        let chunk_size = size as usize;
        let Some(chunk_end) = payload_offset.checked_add(chunk_size) else {
            return Err(format!(
                "chunk {} at byte {offset} has an impossible size",
                display_bytes(&chunk_type)
            ));
        };
        if chunk_end > data.len() {
            return Err(format!(
                "chunk {} at byte {offset} exceeds file size: needs {} byte(s), has {}",
                display_bytes(&chunk_type),
                chunk_size,
                data.len().saturating_sub(payload_offset)
            ));
        }

        chunks.push(ChunkInfo {
            chunk_type,
            size,
            offset,
            payload_offset,
        });
        offset = chunk_end;
    }

    Ok(GmpInventory {
        file_type,
        version_code,
        chunks,
        file_len: data.len(),
    })
}

/// Basic counts and shape information about referenced blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapSummary {
    /// Number of distinct block definitions, including block 0.
    pub num_blocks: usize,
    /// Referenced distinct block ids other than id 0.
    pub referenced_blocks: usize,
    /// Cells referencing block ids outside `map.blocks`.
    pub unresolved_block_ids: usize,
    /// Non-air cells referencing block id 0 or another block.
    pub occupied_cells: usize,
    /// Number of `(x,y)` cells with a column.
    pub occupied_columns: usize,
    /// Number of `(x,y)` cells whose columns contain no non-air blocks.
    pub empty_columns: usize,
    /// Number of non-air slots inside columns.
    pub populated_slots: usize,
    /// Lowest occupied z-level.
    pub min_z: Option<i32>,
    /// Highest occupied z-level.
    pub max_z: Option<i32>,
    /// Counts by complete `slope_type`, among referenced valid blocks.
    pub slope_type_counts: BTreeMap<u8, usize>,
    /// Counts by slope index (`slope_type >> 2`), among referenced valid blocks.
    pub slope_index_counts: BTreeMap<u8, usize>,
    /// Counts by low two `slope_type` bits, among referenced valid blocks.
    pub ground_type_counts: BTreeMap<u8, usize>,
    /// Nonzero raw packed face words: left/right/top/bottom/lid.
    pub nonzero_face_words: [usize; 5],
    /// Packed face words whose 10-bit tile id is nonzero.
    pub nonzero_tile_face_words: [usize; 5],
    /// Named map-object records in `MOBJ`.
    pub map_objects: usize,
    /// Named zones in `ZONE`.
    pub zones: usize,
    /// Static lights in `LGHT`.
    pub lights: usize,
    /// Tile animation records in `ANIM`.
    pub tile_animations: usize,
}

impl MapSummary {
    pub fn from_map(map: &GmpMap) -> Self {
        let mut summary = Self {
            num_blocks: map.blocks.len(),
            map_objects: map.map_objects.len(),
            zones: map.zones.len(),
            lights: map.lights.len(),
            tile_animations: map.tile_animations.len(),
            ..Self::default()
        };
        let mut referenced = HashSet::new();
        let mut min_z: Option<i32> = None;
        let mut max_z: Option<i32> = None;

        for column in map.columns.iter().flatten() {
            summary.occupied_columns += 1;
            let mut column_has_blocks = false;

            for (slot, &block_id) in column.block_ids.iter().enumerate() {
                if block_id == 0 {
                    continue;
                }
                column_has_blocks = true;
                summary.occupied_cells += 1;
                summary.populated_slots += 1;

                let z = i32::from(column.offset) + slot as i32;
                min_z = Some(min_z.map_or(z, |old| old.min(z)));
                max_z = Some(max_z.map_or(z, |old| old.max(z)));

                let block_index = usize::from(block_id);
                if block_index >= map.blocks.len() {
                    summary.unresolved_block_ids += 1;
                } else {
                    referenced.insert(block_index);
                }
            }

            if !column_has_blocks {
                summary.empty_columns += 1;
            }
        }

        summary.referenced_blocks = referenced.iter().filter(|&&id| id != 0).count();
        summary.min_z = min_z;
        summary.max_z = max_z;

        for &block_id in &referenced {
            let Some(block) = map.blocks.get(block_id) else {
                continue;
            };
            add_block_stats(block, &mut summary);
        }

        summary
    }
}

fn add_block_stats(block: &BlockInfo, summary: &mut MapSummary) {
    let slope_type = block.slope_type;
    *summary.slope_type_counts.entry(slope_type).or_default() += 1;
    *summary
        .slope_index_counts
        .entry(slope_type >> 2)
        .or_default() += 1;
    *summary
        .ground_type_counts
        .entry(slope_type & 3)
        .or_default() += 1;

    let faces = [block.left, block.right, block.top, block.bottom, block.lid];
    for (index, face) in faces.iter().enumerate() {
        if *face != 0 {
            summary.nonzero_face_words[index] += 1;
        }
        if face_tile(*face) != 0 {
            summary.nonzero_tile_face_words[index] += 1;
        }
    }
}

fn display_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                (byte as char).to_string()
            } else {
                format!("\\x{byte:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
