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

/// Details returned by [`parse_psx_gmp_with_metadata`].
#[derive(Debug, Clone)]
pub struct PsxDetails {
    pub map: GmpMap,
    pub chunks: Vec<crate::inventory::ChunkInfo>,
    pub rgen: Option<Rgen>,
    pub psxm: Option<Psxm>,
}

/// Parsed PlayStation `RGEN` routefinding data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgen {
    pub junctions: Vec<RgenJunction>,
    pub horizontal_segments: Vec<RgenSegment>,
    pub vertical_segments: Vec<RgenSegment>,
    pub junction_count: usize,
    pub horizontal_segment_count: usize,
    pub vertical_segment_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgenLink {
    pub junction_id: u8,
    pub arrows: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgenJunction {
    pub north: RgenLink,
    pub south: RgenLink,
    pub east: RgenLink,
    pub west: RgenLink,
    pub min_x: u8,
    pub min_y: u8,
    pub max_x: u8,
    pub max_y: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgenSegment {
    pub junction1: u16,
    pub junction2: u16,
    pub min_x: u8,
    pub min_y: u8,
    pub max_x: u8,
    pub max_y: u8,
}

/// `PSXM`: 1024 PC-tile to PlayStation-tile mappings, each entry four bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Psxm {
    pub mappings: Vec<PsxmMapping>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PsxmMapping {
    pub psx_tile: u16,
    pub reserved: u16,
}

pub fn parse_psx_gmp_with_metadata(data: &[u8]) -> Result<PsxDetails, String> {
    let mut map = parse_psx_gmp(data)?;
    let chunks = scan_psx_chunks(data)?;

    if let Some(payload) = chunk_payload(data, &chunks, b"ZONE") {
        let zones = parse_zones(payload)?;
        let zone_count = zones.len();
        map.zones = zones;
        map.zone_info_indices = vec![0; zone_count];
        map.zone_infos = vec![gta2_rs::map::ZoneInfo::default()];
    }
    if let Some(payload) = chunk_payload(data, &chunks, b"ANIM") {
        map.tile_animations = parse_tile_animations(payload)?;
    }
    let rgen = match chunk_payload(data, &chunks, b"RGEN") {
        Some(payload) => Some(parse_rgen(payload)?),
        None => None,
    };
    let psxm = match chunk_payload(data, &chunks, b"PSXM") {
        Some(payload) => Some(parse_psxm(payload)?),
        None => None,
    };

    Ok(PsxDetails {
        map,
        chunks,
        rgen,
        psxm,
    })
}

const CHUNK_PADDING_BYTE: u8 = 0xAA;
const RGEN_HORIZONTAL_OFFSET: usize = 0x2210;
const RGEN_VERTICAL_OFFSET: usize = 0x3310;
const RGEN_COUNTS_OFFSET: usize = 0x4420;
const RGEN_JUNCTIONS_LIMIT: usize = RGEN_HORIZONTAL_OFFSET / 12;
const RGEN_HORIZONTAL_LIMIT: usize = (RGEN_VERTICAL_OFFSET - RGEN_HORIZONTAL_OFFSET) / 8;
const RGEN_VERTICAL_LIMIT: usize = (RGEN_COUNTS_OFFSET - RGEN_VERTICAL_OFFSET) / 8;
const RGEN_CHUNK_LEN: usize = RGEN_COUNTS_OFFSET + 6;

fn chunk_payload<'a>(
    data: &'a [u8],
    chunks: &[crate::inventory::ChunkInfo],
    name: &[u8; 4],
) -> Option<&'a [u8]> {
    let chunk = chunks.iter().find(|chunk| &chunk.chunk_type == name)?;
    let end = chunk.payload_offset.checked_add(chunk.size as usize)?;
    data.get(chunk.payload_offset..end)
}

fn scan_psx_chunks(data: &[u8]) -> Result<Vec<crate::inventory::ChunkInfo>, String> {
    if !is_psx_gmp(data) {
        return Err("not a PlayStation GMP file (missing CMAP chunk)".to_string());
    }

    let payload_start = 8usize;
    let mut reader = Reader::new(data, payload_start);
    reader.bytes(MAP_CELLS * 2)?;
    let column_words = usize::from(reader.u16()?);
    let column_byte_len = column_words
        .checked_mul(2)
        .ok_or_else(|| "PS1 column size overflows".to_string())?;
    reader.skip(column_byte_len)?;
    reader.skip(FIRST_PADDING_BYTES)?;
    let num_complete_blocks = usize::from(reader.u16()?);
    let complete_byte_len = num_complete_blocks
        .checked_mul(BLOCK_INFO_SIZE)
        .ok_or_else(|| "PS1 complete block data size overflows".to_string())?;
    reader.skip(complete_byte_len)?;
    reader.skip(SECOND_PADDING_BYTES)?;
    let num_partial_blocks = usize::from(reader.u16()?);
    let partial_byte_len = num_partial_blocks
        .checked_mul(PARTIAL_BLOCK_INFO_SIZE)
        .ok_or_else(|| "PS1 lid-only block data size overflows".to_string())?;
    reader.skip(partial_byte_len)?;

    let cmap_end = reader.pos;
    let mut chunks = vec![crate::inventory::ChunkInfo {
        chunk_type: *b"CMAP",
        size: u32::try_from(cmap_end - payload_start)
            .map_err(|_| "PS1 CMAP chunk size overflows".to_string())?,
        offset: 0,
        payload_offset: payload_start,
    }];
    let mut pos = skip_chunk_padding(data, reader.pos);

    while pos + 8 <= data.len() {
        let chunk_type = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
        let size = read_u32_at(data, pos + 4)? as usize;
        let payload_offset = pos + 8;
        let chunk_end = payload_offset.checked_add(size).ok_or_else(|| {
            format!(
                "chunk {} at byte {pos} has an impossible size",
                display_chunk(chunk_type)
            )
        })?;
        if chunk_end > data.len() {
            return Err(format!(
                "chunk {} at byte {pos} exceeds file size: needs {size} byte(s), has {}",
                display_chunk(chunk_type),
                data.len().saturating_sub(payload_offset)
            ));
        }

        chunks.push(crate::inventory::ChunkInfo {
            chunk_type,
            size: u32::try_from(size)
                .map_err(|_| format!("chunk {} size overflows", display_chunk(chunk_type)))?,
            offset: pos,
            payload_offset,
        });
        pos = skip_chunk_padding(data, chunk_end);
    }

    // Some PS1 dumps contain a short trailing pad. Trailing bytes cannot hide
    // a complete chunk, so stop once fewer than a chunk header remains.
    Ok(chunks)
}

fn skip_chunk_padding(data: &[u8], mut pos: usize) -> usize {
    while pos < data.len() && data[pos] == CHUNK_PADDING_BYTE {
        pos += 1;
    }
    pos
}

fn display_chunk(name: [u8; 4]) -> String {
    name.iter()
        .map(|byte| {
            if byte.is_ascii_graphic() {
                *byte as char
            } else {
                '.'
            }
        })
        .collect()
}

fn parse_zones(payload: &[u8]) -> Result<Vec<gta2_rs::map::GmpZone>, String> {
    let mut zones = Vec::new();
    let mut pos = 0usize;
    while pos < payload.len() {
        if pos + 6 > payload.len() {
            return Err(format!("truncated PS1 ZONE record at byte {pos}"));
        }
        let zone_type = payload[pos];
        let x = payload[pos + 1];
        let y = payload[pos + 2];
        let w = payload[pos + 3];
        let h = payload[pos + 4];
        let name_length = usize::from(payload[pos + 5]);
        let name_start = pos + 6;
        let name_end = name_start
            .checked_add(name_length)
            .ok_or_else(|| "PS1 ZONE name length overflows".to_string())?;
        let name_bytes = payload
            .get(name_start..name_end)
            .ok_or_else(|| format!("truncated PS1 ZONE name at byte {name_start}"))?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        zones.push(gta2_rs::map::GmpZone {
            zone_type,
            x,
            y,
            w,
            h,
            name,
        });
        pos = name_end;
    }
    Ok(zones)
}

fn parse_tile_animations(payload: &[u8]) -> Result<Vec<gta2_rs::map::TileAnimation>, String> {
    let mut animations = Vec::new();
    let mut pos = 0usize;
    while pos < payload.len() {
        if pos + 6 > payload.len() {
            return Err(format!("truncated PS1 ANIM header at byte {pos}"));
        }
        let base = read_payload_u16(payload, pos)?;
        let frame_rate = payload[pos + 2];
        let repeat = payload[pos + 3];
        let anim_length = usize::from(payload[pos + 4]);
        // `payload[pos + 5]` is `unused`.
        let tiles_start = pos + 6;
        let tiles_end = tiles_start
            .checked_add(
                anim_length
                    .checked_mul(2)
                    .ok_or_else(|| "PS1 ANIM tile count overflows".to_string())?,
            )
            .ok_or_else(|| "PS1 ANIM tile data size overflows".to_string())?;
        let tile_bytes = payload
            .get(tiles_start..tiles_end)
            .ok_or_else(|| format!("truncated PS1 ANIM tiles at byte {tiles_start}"))?;
        let tiles = tile_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes(*chunk))
            .collect();
        animations.push(gta2_rs::map::TileAnimation {
            base,
            frame_rate,
            repeat,
            tiles,
        });
        pos = tiles_end;
    }
    Ok(animations)
}

pub fn parse_rgen(payload: &[u8]) -> Result<Rgen, String> {
    if payload.len() < RGEN_CHUNK_LEN {
        return Err(format!(
            "truncated PS1 RGEN chunk: needs {RGEN_CHUNK_LEN} byte(s), has {}",
            payload.len()
        ));
    }

    let junction_count = usize::from(read_payload_u16(payload, RGEN_COUNTS_OFFSET)?);
    let horizontal_count = usize::from(read_payload_u16(payload, RGEN_COUNTS_OFFSET + 2)?);
    let vertical_count = usize::from(read_payload_u16(payload, RGEN_COUNTS_OFFSET + 4)?);
    if junction_count > RGEN_JUNCTIONS_LIMIT {
        return Err(format!(
            "PS1 RGEN junction count {junction_count} exceeds {RGEN_JUNCTIONS_LIMIT}"
        ));
    }
    if horizontal_count > RGEN_HORIZONTAL_LIMIT {
        return Err(format!(
            "PS1 RGEN horizontal segment count {horizontal_count} exceeds {RGEN_HORIZONTAL_LIMIT}"
        ));
    }
    if vertical_count > RGEN_VERTICAL_LIMIT {
        return Err(format!(
            "PS1 RGEN vertical segment count {vertical_count} exceeds {RGEN_VERTICAL_LIMIT}"
        ));
    }

    let mut junctions = Vec::with_capacity(junction_count);
    for index in 0..junction_count {
        let at = index * 12;
        junctions.push(RgenJunction {
            north: RgenLink {
                junction_id: payload[at],
                arrows: payload[at + 1],
            },
            south: RgenLink {
                junction_id: payload[at + 2],
                arrows: payload[at + 3],
            },
            east: RgenLink {
                junction_id: payload[at + 4],
                arrows: payload[at + 5],
            },
            west: RgenLink {
                junction_id: payload[at + 6],
                arrows: payload[at + 7],
            },
            min_x: payload[at + 8],
            min_y: payload[at + 9],
            max_x: payload[at + 10],
            max_y: payload[at + 11],
        });
    }

    let horizontal_segments =
        parse_rgen_segments(payload, RGEN_HORIZONTAL_OFFSET, horizontal_count)?;
    let vertical_segments = parse_rgen_segments(payload, RGEN_VERTICAL_OFFSET, vertical_count)?;
    Ok(Rgen {
        junctions,
        horizontal_segments,
        vertical_segments,
        junction_count,
        horizontal_segment_count: horizontal_count,
        vertical_segment_count: vertical_count,
    })
}

fn parse_rgen_segments(
    payload: &[u8],
    offset: usize,
    count: usize,
) -> Result<Vec<RgenSegment>, String> {
    let mut segments = Vec::with_capacity(count);
    for index in 0..count {
        let at = offset + index * 8;
        segments.push(RgenSegment {
            junction1: read_payload_u16(payload, at)?,
            junction2: read_payload_u16(payload, at + 2)?,
            min_x: payload[at + 4],
            min_y: payload[at + 5],
            max_x: payload[at + 6],
            max_y: payload[at + 7],
        });
    }
    Ok(segments)
}

pub fn parse_psxm(payload: &[u8]) -> Result<Psxm, String> {
    if payload.len() < 1024 * 4 {
        return Err(format!(
            "truncated PS1 PSXM chunk: needs {} byte(s), has {}",
            1024 * 4,
            payload.len()
        ));
    }
    let mut mappings = Vec::with_capacity(1024);
    for at in (0..1024 * 4).step_by(4) {
        mappings.push(PsxmMapping {
            psx_tile: read_payload_u16(payload, at)?,
            reserved: read_payload_u16(payload, at + 2)?,
        });
    }
    Ok(Psxm { mappings })
}

fn read_payload_u16(payload: &[u8], at: usize) -> Result<u16, String> {
    let bytes = payload
        .get(at..at + 2)
        .ok_or_else(|| format!("truncated u16 at byte {at}"))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}
