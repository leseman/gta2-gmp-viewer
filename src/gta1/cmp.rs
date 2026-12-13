//! Strict GTA1 `.CMP` header, section, base, column, and block parser.
//!
//! This is the phase 0 parser spike from `PLAN-GTA1-CMP.md`. It validates the
//! container and decodes the three pools that later phases convert into the
//! viewer's synthetic `GmpMap`. It deliberately does not touch any UI code.

use std::ops::Range;

/// Retail GTA1 `.CMP` version code.
pub const VERSION: u32 = 331;

const HEADER_SIZE: usize = 28;
const MAP_WIDTH: usize = 256;
const MAP_HEIGHT: usize = 256;
const MAP_CELLS: usize = MAP_WIDTH * MAP_HEIGHT;
const BASE_CELL_SIZE: usize = 4;
const BLOCK_RECORD_SIZE: usize = 8;
const OBJECT_RECORD_SIZE: usize = 14;
const NAV_RECORD_SIZE: usize = 35;
const LOCATION_SIZE: usize = 108;
const MAX_COLUMN_SLOTS: u16 = 6;

/// Parsed `.CMP` header. All integers are little-endian in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CmpHeader {
    pub version: u32,
    /// Style number, i.e. `styleNNN.g24`.
    pub style: u8,
    /// Sample number, i.e. `samNNN.sam`; informational only.
    pub sample: u8,
    pub reserved: u16,
    pub route_size: u32,
    pub object_pos_size: u32,
    pub column_size: u32,
    pub block_size: u32,
    pub nav_data_size: u32,
}

impl CmpHeader {
    pub fn block_count(&self) -> usize {
        (self.block_size / BLOCK_RECORD_SIZE as u32) as usize
    }

    pub fn object_count(&self) -> usize {
        (self.object_pos_size / OBJECT_RECORD_SIZE as u32) as usize
    }

    pub fn nav_sector_count(&self) -> usize {
        (self.nav_data_size / NAV_RECORD_SIZE as u32) as usize
    }
}

/// Byte ranges of every section in a `.CMP` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmpSections {
    pub base: Range<usize>,
    pub column: Range<usize>,
    pub block: Range<usize>,
    pub object_pos: Range<usize>,
    pub route: Range<usize>,
    pub location: Range<usize>,
    pub nav_data: Range<usize>,
}

impl CmpSections {
    fn from_header(header: &CmpHeader, file_len: usize) -> Result<Self, String> {
        let base_start = HEADER_SIZE;
        let base_end = checked_end(base_start, MAP_CELLS * BASE_CELL_SIZE)?;
        let column_end = checked_end(base_end, to_usize(header.column_size)?)?;
        let block_end = checked_end(column_end, to_usize(header.block_size)?)?;
        let object_end = checked_end(block_end, to_usize(header.object_pos_size)?)?;
        let route_end = checked_end(object_end, to_usize(header.route_size)?)?;
        let location_end = checked_end(route_end, LOCATION_SIZE)?;
        let nav_end = checked_end(location_end, to_usize(header.nav_data_size)?)?;

        if nav_end != file_len {
            return Err(format!(
                "GTA1 CMP sections end at byte {nav_end}, but the file is {file_len} bytes"
            ));
        }

        Ok(Self {
            base: base_start..base_end,
            column: base_end..column_end,
            block: column_end..block_end,
            object_pos: block_end..object_end,
            route: object_end..route_end,
            location: route_end..location_end,
            nav_data: location_end..nav_end,
        })
    }
}

/// One 8-byte GTA1 block record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CmpBlock {
    pub type_map: u16,
    pub type_map_ext: u8,
    /// West wall face byte, 0 means no face.
    pub left: u8,
    /// East wall face byte, 0 means no face.
    pub right: u8,
    /// North wall face byte, 0 means no face.
    pub top: u8,
    /// South wall face byte, 0 means no face.
    pub bottom: u8,
    /// Roof face byte, 0 means no face.
    pub lid: u8,
}

impl CmpBlock {
    /// GTA1 block type in `type_map` bits 4–6.
    pub fn block_type(&self) -> u8 {
        ((self.type_map >> 4) & 0x07) as u8
    }

    /// Slope index in `type_map` bits 8–13 (0…44).
    pub fn slope(&self) -> u8 {
        ((self.type_map >> 8) & 0x3F) as u8
    }

    /// Whether the record is a transparent, walk/drive-through block.
    pub fn is_flat(&self) -> bool {
        self.type_map & 0x0080 != 0
    }

    /// Lid rotation in `type_map` bits 14–15 (0…3).
    pub fn lid_rotation(&self) -> u8 {
        ((self.type_map >> 14) & 0x03) as u8
    }
}

/// One resolved column stack, ordered from the ground block to the top block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmpColumn {
    /// Number of empty slots above the solid stack (6 - solid count).
    pub air_count: u16,
    /// Block-record ids, ground first and top last.
    pub block_ids: Vec<u16>,
}

impl CmpColumn {
    pub fn solid_count(&self) -> u16 {
        self.block_ids.len() as u16
    }
}

/// Fully validated GTA1 `.CMP` pools and per-cell column stacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmpMap {
    pub header: CmpHeader,
    pub sections: CmpSections,
    /// Raw 256 × 256 base array; each entry is a byte offset into `column`.
    pub base: Vec<u32>,
    /// Raw shared column pool.
    pub column: Vec<u8>,
    /// Raw shared block-record pool.
    pub blocks: Vec<CmpBlock>,
    /// Resolved column stack for every cell, indexed as `y * 256 + x`.
    pub columns: Vec<Option<CmpColumn>>,
}

/// One navigated area sector from the nav_data section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavSector {
    /// Top-left corner in tile coordinates.
    pub x: u8,
    pub y: u8,
    /// Width and height in tiles.
    pub w: u8,
    pub h: u8,
    /// Sample file number to use for speaking this area's name.
    pub sam: u8,
    /// Null-terminated name string (29 bytes max).
    pub name: String,
}

/// One 14-byte record from the object_pos section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CmpObject {
    pub x: u16,
    pub y: u16,
    pub z: u16,
    /// Object type index; for parked cars this indexes `car_info`.
    pub object_type: u8,
    /// Remap/palette index; `>= 128` marks a parked car.
    pub remap: u8,
    pub rotation: u16,
    pub pitch: u16,
    pub roll: u16,
}

impl CmpObject {
    /// Whether this record is a parked car rather than a map object.
    pub fn is_car(&self) -> bool {
        self.remap >= 128
    }
}

/// One route from the route section: a polyline of tile coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmpRoute {
    /// `255` for a police route, otherwise a roadblock route number.
    pub route_type: u8,
    /// Vertex positions in tile coordinates `(x, y, z)`.
    pub vertices: Vec<[u8; 3]>,
}

impl CmpRoute {
    pub fn is_police(&self) -> bool {
        self.route_type == 255
    }
}

/// Spawn locations from the 108-byte location section.
///
/// The section holds 6 groups of 6 records each `(x, y, z)`. Only groups
/// 0 (police), 1 (hospital), and 4 (fire) are used; `(0, 0, 0)` means unused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CmpLocations {
    pub police: Vec<[u8; 3]>,
    pub hospital: Vec<[u8; 3]>,
    pub fire: Vec<[u8; 3]>,
}

const LOCATION_GROUPS: usize = 6;
const LOCATION_GROUP_SIZE: usize = 6;
const LOCATION_RECORD_SIZE: usize = 3;

impl CmpMap {
    /// Number of cells that point at a column.
    pub fn occupied_cells(&self) -> usize {
        self.columns
            .iter()
            .filter(|column| column.is_some())
            .count()
    }

    /// Resolved column at `(x, y)`, if the cell is not air.
    pub fn column_at_cell(&self, x: usize, y: usize) -> Option<&CmpColumn> {
        self.columns.get(y * MAP_WIDTH + x).and_then(Option::as_ref)
    }

    /// Parse nav_data sectors from the file.
    pub fn nav_sectors(&self, data: &[u8]) -> Result<Vec<NavSector>, String> {
        let nav_bytes = &data[self.sections.nav_data.clone()];
        parse_nav_sectors(nav_bytes)
    }

    /// Parse object_pos records from the file.
    pub fn objects(&self, data: &[u8]) -> Result<Vec<CmpObject>, String> {
        let bytes = &data[self.sections.object_pos.clone()];
        parse_objects(bytes)
    }

    /// Parse route records from the file.
    pub fn routes(&self, data: &[u8]) -> Result<Vec<CmpRoute>, String> {
        let bytes = &data[self.sections.route.clone()];
        parse_routes(bytes)
    }

    /// Parse the fixed-size location (spawn point) section.
    pub fn locations(&self, data: &[u8]) -> Result<CmpLocations, String> {
        let bytes = &data[self.sections.location.clone()];
        parse_locations(bytes)
    }
}

/// Whether `data` is a strictly valid GTA1 `.CMP` file.
pub fn is_cmp(data: &[u8]) -> bool {
    parse(data).is_ok()
}

/// Parse a GTA1 `.CMP` file, validating the header, section bounds, base
/// offsets, every referenced column, and every referenced block id.
pub fn parse(data: &[u8]) -> Result<CmpMap, String> {
    let header = parse_header(data)?;
    validate_header(&header)?;
    let sections = CmpSections::from_header(&header, data.len())?;

    let base = parse_base(&data[sections.base.clone()]);
    let column = data[sections.column.clone()].to_vec();
    let blocks = parse_blocks(&data[sections.block.clone()]);

    let mut columns = Vec::with_capacity(MAP_CELLS);
    for &offset in &base {
        if offset == 0 {
            columns.push(None);
            continue;
        }
        let offset = usize::try_from(offset)
            .map_err(|_| format!("CMP base offset {offset} does not fit in memory"))?;
        columns.push(Some(parse_column(&column, offset, blocks.len())?));
    }

    Ok(CmpMap {
        header,
        sections,
        base,
        column,
        blocks,
        columns,
    })
}

fn parse_header(data: &[u8]) -> Result<CmpHeader, String> {
    if data.len() < HEADER_SIZE {
        return Err(format!(
            "GTA1 CMP header is truncated: needs {HEADER_SIZE} bytes, has {}",
            data.len()
        ));
    }
    Ok(CmpHeader {
        version: read_u32(data, 0)?,
        style: data[4],
        sample: data[5],
        reserved: read_u16(data, 6)?,
        route_size: read_u32(data, 8)?,
        object_pos_size: read_u32(data, 12)?,
        column_size: read_u32(data, 16)?,
        block_size: read_u32(data, 20)?,
        nav_data_size: read_u32(data, 24)?,
    })
}

fn validate_header(header: &CmpHeader) -> Result<(), String> {
    if header.version != VERSION {
        return Err(format!(
            "unsupported GTA1 CMP version {}; expected {VERSION}",
            header.version
        ));
    }
    if !header.column_size.is_multiple_of(2) {
        return Err(format!(
            "GTA1 CMP column section is not u16-aligned: {} bytes",
            header.column_size
        ));
    }
    if !header.block_size.is_multiple_of(BLOCK_RECORD_SIZE as u32) {
        return Err(format!(
            "GTA1 CMP block section is not a multiple of {BLOCK_RECORD_SIZE} bytes: {} bytes",
            header.block_size
        ));
    }
    if !header
        .object_pos_size
        .is_multiple_of(OBJECT_RECORD_SIZE as u32)
    {
        return Err(format!(
            "GTA1 CMP object section is not a multiple of {OBJECT_RECORD_SIZE} bytes: {} bytes",
            header.object_pos_size
        ));
    }
    if !header.nav_data_size.is_multiple_of(NAV_RECORD_SIZE as u32) {
        return Err(format!(
            "GTA1 CMP nav section is not a multiple of {NAV_RECORD_SIZE} bytes: {} bytes",
            header.nav_data_size
        ));
    }
    Ok(())
}

fn parse_base(bytes: &[u8]) -> Vec<u32> {
    let mut base = Vec::with_capacity(MAP_CELLS);
    for chunk in bytes.as_chunks::<BASE_CELL_SIZE>().0 {
        base.push(u32::from_le_bytes(*chunk));
    }
    debug_assert_eq!(base.len(), MAP_CELLS);
    base
}

fn parse_blocks(bytes: &[u8]) -> Vec<CmpBlock> {
    let mut blocks = Vec::with_capacity(bytes.len() / BLOCK_RECORD_SIZE);
    for chunk in bytes.as_chunks::<BLOCK_RECORD_SIZE>().0 {
        blocks.push(CmpBlock {
            type_map: u16::from_le_bytes([chunk[0], chunk[1]]),
            type_map_ext: chunk[2],
            left: chunk[3],
            right: chunk[4],
            top: chunk[5],
            bottom: chunk[6],
            lid: chunk[7],
        });
    }
    blocks
}

fn parse_column(column: &[u8], offset: usize, block_count: usize) -> Result<CmpColumn, String> {
    if !offset.is_multiple_of(2) {
        return Err(format!("GTA1 CMP base offset {offset} is not u16-aligned"));
    }
    let air_count = read_u16(column, offset)
        .map_err(|_| format!("GTA1 CMP column at byte {offset} starts outside the column pool"))?;
    if air_count > MAX_COLUMN_SLOTS {
        return Err(format!(
            "GTA1 CMP column at byte {offset} has air count {air_count}; expected at most {MAX_COLUMN_SLOTS}"
        ));
    }

    let solid = MAX_COLUMN_SLOTS - air_count;
    let solid_bytes = usize::from(solid) * 2;
    let column_end = offset
        .checked_add(2)
        .and_then(|start| start.checked_add(solid_bytes))
        .ok_or_else(|| format!("GTA1 CMP column at byte {offset} overflows"))?;
    if column_end > column.len() {
        return Err(format!(
            "GTA1 CMP column at byte {offset} needs {solid} block word(s), but the column pool ends at byte {}",
            column.len()
        ));
    }

    let mut block_ids = Vec::with_capacity(usize::from(solid));
    for slot in 0..solid {
        // Word 0 is the air count; word 1 is the top block and word `solid`
        // is the ground block. Resolve ground first.
        let word = solid - 1 - slot;
        let block_offset = offset + 2 + 2 * usize::from(word);
        let block_id = read_u16(column, block_offset)?;
        if usize::from(block_id) >= block_count {
            return Err(format!(
                "GTA1 CMP column at byte {offset} references block {block_id}, but only {block_count} block record(s) exist"
            ));
        }
        block_ids.push(block_id);
    }

    Ok(CmpColumn {
        air_count,
        block_ids,
    })
}

fn checked_end(start: usize, len: usize) -> Result<usize, String> {
    start
        .checked_add(len)
        .ok_or_else(|| "GTA1 CMP section offset overflows".to_string())
}

fn to_usize(value: u32) -> Result<usize, String> {
    usize::try_from(value)
        .map_err(|_| format!("GTA1 CMP section size {value} does not fit in memory"))
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, String> {
    let end = offset
        .checked_add(2)
        .ok_or_else(|| format!("CMP read at byte {offset} overflows"))?;
    let bytes = data
        .get(offset..end)
        .ok_or_else(|| format!("CMP read at byte {offset} is out of bounds"))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| format!("CMP read at byte {offset} overflows"))?;
    let bytes = data
        .get(offset..end)
        .ok_or_else(|| format!("CMP read at byte {offset} is out of bounds"))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn parse_nav_sectors(bytes: &[u8]) -> Result<Vec<NavSector>, String> {
    let mut sectors = Vec::new();
    for chunk in bytes.as_chunks::<NAV_RECORD_SIZE>().0 {
        let x = chunk[0];
        let y = chunk[1];
        let w = chunk[2];
        let h = chunk[3];
        let sam = chunk[4];
        // Find null terminator for name (30 bytes, null-terminated)
        let name_bytes: [u8; 30] = chunk[5..35].try_into().ok().unwrap_or([0; 30]);
        let name_end = name_bytes.iter().position(|&b| b == 0).unwrap_or(30);
        let name = String::from_utf8_lossy(&name_bytes[..name_end]).to_string();

        sectors.push(NavSector {
            x,
            y,
            w,
            h,
            sam,
            name,
        });
    }
    Ok(sectors)
}

fn parse_objects(bytes: &[u8]) -> Result<Vec<CmpObject>, String> {
    let mut objects = Vec::with_capacity(bytes.len() / OBJECT_RECORD_SIZE);
    for chunk in bytes.as_chunks::<OBJECT_RECORD_SIZE>().0 {
        objects.push(CmpObject {
            x: u16::from_le_bytes([chunk[0], chunk[1]]),
            y: u16::from_le_bytes([chunk[2], chunk[3]]),
            z: u16::from_le_bytes([chunk[4], chunk[5]]),
            object_type: chunk[6],
            remap: chunk[7],
            rotation: u16::from_le_bytes([chunk[8], chunk[9]]),
            pitch: u16::from_le_bytes([chunk[10], chunk[11]]),
            roll: u16::from_le_bytes([chunk[12], chunk[13]]),
        });
    }
    Ok(objects)
}

fn parse_routes(bytes: &[u8]) -> Result<Vec<CmpRoute>, String> {
    let mut routes = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let num_vertices = usize::from(bytes[pos]);
        // The CDS spec says 1..=50, but retail maps contain routes with up to
        // 69 vertices (sanb.cmp). Accept any positive count whose vertices
        // fit within the section; only reject zero or overrun as corrupt.
        if num_vertices == 0 {
            return Err(format!("GTA1 CMP route at byte {pos} has zero vertices"));
        }
        let header_end = pos + 2;
        if header_end > bytes.len() {
            return Err(format!(
                "GTA1 CMP route at byte {pos} is truncated before its type byte"
            ));
        }
        let route_type = bytes[pos + 1];
        let vertices_end = header_end + num_vertices * 3;
        if vertices_end > bytes.len() {
            return Err(format!(
                "GTA1 CMP route at byte {pos} needs {num_vertices} vertices but the route section ends at byte {}",
                bytes.len()
            ));
        }
        let mut vertices = Vec::with_capacity(num_vertices);
        for i in 0..num_vertices {
            let base = header_end + i * 3;
            vertices.push([bytes[base], bytes[base + 1], bytes[base + 2]]);
        }
        routes.push(CmpRoute {
            route_type,
            vertices,
        });
        pos = vertices_end;
    }
    Ok(routes)
}

fn parse_locations(bytes: &[u8]) -> Result<CmpLocations, String> {
    if bytes.len() != LOCATION_SIZE {
        return Err(format!(
            "GTA1 CMP location section is {} bytes; expected {LOCATION_SIZE}",
            bytes.len()
        ));
    }
    let mut locations = CmpLocations::default();
    for group in 0..LOCATION_GROUPS {
        for record in 0..LOCATION_GROUP_SIZE {
            let base = (group * LOCATION_GROUP_SIZE + record) * LOCATION_RECORD_SIZE;
            let point = [bytes[base], bytes[base + 1], bytes[base + 2]];
            if point == [0, 0, 0] {
                continue;
            }
            match group {
                0 => locations.police.push(point),
                1 => locations.hospital.push(point),
                4 => locations.fire.push(point),
                _ => {}
            }
        }
    }
    Ok(locations)
}
