//! PlayStation 1 GTA2 GMP `CMAP` reader.
//!
//! PS1 maps have no `GBMP` container or version header. Their first chunk is a
//! `CMAP` chunk. Inside `CMAP`, column data uses the legacy `CMAP` layout, but
//! block storage is split into complete blocks and lid-only blocks, separated
//! and followed by PS1-specific padding. Column ids `< 0x8000` address complete
//! blocks; ids `>= 0x8000` address lid-only blocks.
//!
//! Reference: GTAMP GMP format §12; community PSX `CMAP` layout /
//! `gta2-psx-gmp-converter`; verified against retail PS1 `BIL`, `STE`, `WIL`.

use gta2_rs::map::{BlockInfo, Column, GmpMap};

const MAP_CELLS: usize = 256 * 256;
const BLOCK_INFO_SIZE: usize = 12;
const PARTIAL_BLOCK_INFO_SIZE: usize = 4;
const FIRST_PADDING_BYTES: usize = 0x400;
const SECOND_PADDING_BYTES: usize = 0x600;
const PARTIAL_BLOCKD_SHIFT: u16 = 32_768;

const EMPTY_BLOCK: BlockInfo = BlockInfo {
    left: 0,
    right: 0,
    top: 0,
    bottom: 0,
    lid: 0,
    arrows: 0,
    slope_type: 0,
};

/// Whether `data` looks like a PlayStation GMP `CMAP` chunk.
pub fn is_psx_gmp(data: &[u8]) -> bool {
    data.len() >= 8 && &data[0..4] == b"CMAP"
}

/// Parse a PlayStation 1 GMP file into the same map representation as PC GMP.
pub fn parse_psx_gmp(data: &[u8]) -> Result<GmpMap, String> {
    if !is_psx_gmp(data) {
        return Err("not a PlayStation GMP file (missing CMAP chunk)".to_string());
    }

    let chunk_size = read_u32_at(data, 4)? as usize;
    let payload_start = 8usize;
    let payload_end = payload_start
        .checked_add(chunk_size)
        .ok_or_else(|| "PS1 CMAP chunk size overflows".to_string())?;
    if payload_end > data.len() {
        return Err(format!(
            "PS1 CMAP chunk exceeds file size: needs {chunk_size} byte(s), has {}",
            data.len().saturating_sub(payload_start)
        ));
    }

    let mut reader = Reader::new(data, payload_start);
    let mut base = vec![[0u16; 256]; 256];
    for row in base.iter_mut().take(256) {
        for cell in row.iter_mut().take(256) {
            *cell = reader.u16()?;
        }
    }

    let column_words = usize::from(reader.u16()?);
    let column_byte_len = column_words
        .checked_mul(2)
        .ok_or_else(|| "PS1 column size overflows".to_string())?;
    let column = reader.bytes(column_byte_len)?.to_vec();

    reader.skip(FIRST_PADDING_BYTES)?;
    let num_complete_blocks = usize::from(reader.u16()?);
    let complete_byte_len = num_complete_blocks
        .checked_mul(BLOCK_INFO_SIZE)
        .ok_or_else(|| "PS1 complete block data size overflows".to_string())?;
    let complete_block_bytes = reader.bytes(complete_byte_len)?.to_vec();

    reader.skip(SECOND_PADDING_BYTES)?;
    let num_partial_blocks = usize::from(reader.u16()?);
    let partial_byte_len = num_partial_blocks
        .checked_mul(PARTIAL_BLOCK_INFO_SIZE)
        .ok_or_else(|| "PS1 lid-only block data size overflows".to_string())?;
    let partial_block_bytes = reader.bytes(partial_byte_len)?.to_vec();

    let mut blocks = Vec::with_capacity(num_complete_blocks + num_partial_blocks);
    for record in complete_block_bytes.as_chunks::<BLOCK_INFO_SIZE>().0.iter() {
        let mut block = read_block(record)?;
        restore_psx_slope_dummy_lid(&mut block);
        blocks.push(block);
    }
    let partial_block_offset = blocks.len(); // id num_complete_blocks in output
    for record in partial_block_bytes
        .as_chunks::<PARTIAL_BLOCK_INFO_SIZE>()
        .0
        .iter()
    {
        let lid = u16::from_le_bytes([record[0], record[1]]);
        let arrows = record[2];
        let slope_type = record[3];
        let mut block = BlockInfo {
            lid,
            arrows,
            slope_type,
            ..EMPTY_BLOCK
        };
        restore_psx_slope_dummy_lid(&mut block);
        blocks.push(block);
    }
    debug_assert_eq!(partial_block_offset, num_complete_blocks);

    let columns = read_columns(&base, &column, num_complete_blocks, num_partial_blocks)?;

    Ok(GmpMap {
        base,
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    })
}

fn read_columns(
    base: &[[u16; 256]],
    column_data: &[u8],
    num_complete_blocks: usize,
    num_partial_blocks: usize,
) -> Result<Vec<Option<Column>>, String> {
    let mut columns = vec![None; MAP_CELLS];
    let partial_block_base = num_complete_blocks;

    for (cell_index, column) in columns.iter_mut().enumerate() {
        let y = cell_index / 256;
        let x = cell_index % 256;
        let source_offset = usize::from(base[y][x]);
        if source_offset == 0 {
            continue;
        }
        let byte_offset = source_offset
            .checked_mul(2)
            .ok_or_else(|| "PS1 column offset overflows".to_string())?;
        if byte_offset + 2 > column_data.len() {
            return Err(format!(
                "PS1 column offset {source_offset} at cell ({x},{y}) exceeds column data"
            ));
        }
        let height = column_data[byte_offset];
        let offset = column_data[byte_offset + 1];
        let count = usize::from(height.saturating_sub(offset));
        let ids_byte_offset = byte_offset + 2;
        let ids_byte_len = count
            .checked_mul(2)
            .ok_or_else(|| "PS1 column id data size overflows".to_string())?;
        if ids_byte_offset + ids_byte_len > column_data.len() {
            return Err(format!(
                "PS1 column ids at cell ({x},{y}) exceed column data"
            ));
        }

        let mut block_ids = Vec::with_capacity(count);
        for slot in 0..count {
            let at = ids_byte_offset + slot * 2;
            let source_id = u16::from_le_bytes([column_data[at], column_data[at + 1]]);
            let output_id = if source_id == 0 {
                0
            } else if source_id < PARTIAL_BLOCKD_SHIFT {
                let id = usize::from(source_id);
                if id >= num_complete_blocks {
                    return Err(format!(
                        "PS1 complete block id {id} at cell ({x},{y}) exceeds {num_complete_blocks}"
                    ));
                }
                source_id
            } else {
                let partial_id = usize::from(source_id - PARTIAL_BLOCKD_SHIFT);
                if partial_id >= num_partial_blocks {
                    return Err(format!(
                        "PS1 lid-only block id {partial_id} at cell ({x},{y}) exceeds {num_partial_blocks}"
                    ));
                }
                // `partial_block_base` is one past complete output blocks.
                let output = partial_block_base + partial_id;
                u16::try_from(output)
                    .map_err(|_| "PS1 remapped block id exceeds u16".to_string())?
            };
            block_ids.push(output_id);
        }

        *column = Some(Column {
            height,
            offset,
            block_ids,
        });
    }

    Ok(columns)
}

/// PS1 uses tile 384 as a dummy; GTA2 PC uses `0x3FF` for lidless triangular
/// diagonal slopes. This mirrors community PS1 conversion `fix_psx_slope`.
fn restore_psx_slope_dummy_lid(block: &mut BlockInfo) {
    let slope_index = block.slope_type >> 2;
    if (49..=52).contains(&slope_index) && block.lid & 0x03FF == 384 {
        block.lid |= 0x03FF;
    }
}

fn read_block(record: &[u8]) -> Result<BlockInfo, String> {
    if record.len() != BLOCK_INFO_SIZE {
        return Err("short PS1 block record".to_string());
    }
    Ok(BlockInfo {
        left: u16::from_le_bytes([record[0], record[1]]),
        right: u16::from_le_bytes([record[2], record[3]]),
        top: u16::from_le_bytes([record[4], record[5]]),
        bottom: u16::from_le_bytes([record[6], record[7]]),
        lid: u16::from_le_bytes([record[8], record[9]]),
        arrows: record[10],
        slope_type: record[11],
    })
}

fn read_u32_at(data: &[u8], offset: usize) -> Result<u32, String> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| format!("truncated u32 at byte {offset}"))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    fn bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "PS1 read offset overflows".to_string())?;
        let bytes = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| format!("truncated PS1 data at byte {}", self.pos))?;
        self.pos = end;
        Ok(bytes)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn skip(&mut self, len: usize) -> Result<(), String> {
        self.bytes(len).map(|_| ())
    }
}

#[cfg(test)]
mod tests;
