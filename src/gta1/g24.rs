//! GTA1 `.G24` style-file parser and tile/CLUT decoder (phase 3).
//!
//! G24 files store 64×64, 8-bit indexed tiles in a paged layout (4 tiles per
//! scanline row) plus 64 KiB-paged colour lookup tables (CLUTs). The decoder
//! produces `gta2_rs::sty::StyTile` values in the atlas slots the CMP
//! converter already uses: side byte `N` → slot `N`, lid byte `N` → slot
//! `256 + N`.
//!
//! Ported from the verified reference rules in
//! `VBGAMER45/gta1-mapeditor` (`G24Reader.cs`, `TileAtlas.cs`).

use gta2_rs::sty::StyTile;

/// Retail GTA1 `.G24` version code.
pub const VERSION: u32 = 336;

const HEADER_SIZE: usize = 64;
const TILE_BYTES: usize = 64 * 64; // 4096
const CLUT_PAGE_SIZE: usize = 65536;
/// Tiles per scanline row in the paged pixel layout.
const TILES_PER_ROW: usize = 4;
const ROW_STRIDE: usize = TILES_PER_ROW * 64; // 256 bytes per scanline
const BLOCK_ROW_BYTES: usize = 64 * ROW_STRIDE; // 16384

/// Parsed `.G24` header (16 little-endian u32 fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct G24Header {
    pub version: u32,
    pub side_size: u32,
    pub lid_size: u32,
    pub aux_size: u32,
    pub anim_size: u32,
    pub clut_size: u32,
    pub tile_clut_size: u32,
    pub sprite_clut_size: u32,
    pub newcar_clut_size: u32,
    pub font_clut_size: u32,
    pub palette_index_size: u32,
    pub object_info_size: u32,
    pub car_size: u32,
    pub sprite_info_size: u32,
    pub sprite_graphics_size: u32,
    pub sprite_numbers_size: u32,
}

impl G24Header {
    /// Number of side tiles.
    pub fn side_tiles(&self) -> usize {
        (self.side_size as usize) / TILE_BYTES
    }

    /// Number of lid tiles.
    pub fn lid_tiles(&self) -> usize {
        (self.lid_size as usize) / TILE_BYTES
    }

    /// Number of aux tiles.
    pub fn aux_tiles(&self) -> usize {
        (self.aux_size as usize) / TILE_BYTES
    }
}

/// Byte offsets of every section in a `.G24` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct G24Offsets {
    pub tiles: usize,
    pub anim: usize,
    pub clut: usize,
    pub palette_index: usize,
    pub object_info: usize,
    pub car_info: usize,
    pub sprite_info: usize,
    pub sprite_graphics: usize,
    pub sprite_numbers: usize,
}

/// Parsed `.G24` style: header, offsets, and the raw byte slices needed for
/// tile decoding.
#[derive(Debug, Clone)]
pub struct G24Style {
    pub header: G24Header,
    pub offsets: G24Offsets,
    /// Raw tile pixel data (side + lid + aux, padded to a 4-tile boundary).
    pub tile_data: Vec<u8>,
    /// Raw CLUT data, padded to 64 KiB pages.
    pub clut_data: Vec<u8>,
    /// Palette indices: 4 CLUT entries per file tile (one per remap).
    pub palette_indices: Vec<u16>,
}

/// Whether `data` looks like a GTA1 `.G24` style file.
pub fn is_g24(data: &[u8]) -> bool {
    parse(data).is_ok()
}

/// Parse a `.G24` style file, validating the header and section bounds.
pub fn parse(data: &[u8]) -> Result<G24Style, String> {
    if data.len() < HEADER_SIZE {
        return Err(format!(
            "GTA1 G24 header is truncated: needs {HEADER_SIZE} bytes, has {}",
            data.len()
        ));
    }

    let header = parse_header(data)?;
    if header.version != VERSION {
        return Err(format!(
            "unsupported GTA1 G24 version {}; expected {VERSION}",
            header.version
        ));
    }

    let offsets = compute_offsets(&header)?;
    let file_len = data.len();

    // The sprite_numbers section must end exactly at the file length.
    let sprite_numbers_end = offsets
        .sprite_numbers
        .checked_add(to_usize(header.sprite_numbers_size)?)
        .ok_or_else(|| "GTA1 G24 sprite_numbers offset overflows".to_string())?;
    if sprite_numbers_end != file_len {
        return Err(format!(
            "GTA1 G24 sections end at byte {sprite_numbers_end}, but the file is {file_len} bytes"
        ));
    }

    // Extract the tile data (padded to a 4-tile page boundary).
    let tile_data_len = offsets.anim - offsets.tiles;
    let tile_data = data
        .get(offsets.tiles..offsets.anim)
        .ok_or_else(|| "GTA1 G24 tile section is out of bounds".to_string())?
        .to_vec();
    debug_assert_eq!(tile_data_len, tile_data.len());

    // Extract the CLUT data padded to 64 KiB pages.
    let clut_padded = round_up(to_usize(header.clut_size)?, CLUT_PAGE_SIZE);
    let clut_end = offsets
        .clut
        .checked_add(clut_padded)
        .ok_or_else(|| "GTA1 G24 CLUT section overflows".to_string())?;
    let clut_data = data
        .get(offsets.clut..clut_end)
        .ok_or_else(|| "GTA1 G24 CLUT section is out of bounds".to_string())?
        .to_vec();

    // Extract the palette indices.
    let palette_index_end = offsets
        .palette_index
        .checked_add(to_usize(header.palette_index_size)?)
        .ok_or_else(|| "GTA1 G24 palette_index offset overflows".to_string())?;
    let palette_bytes = data
        .get(offsets.palette_index..palette_index_end)
        .ok_or_else(|| "GTA1 G24 palette_index section is out of bounds".to_string())?;
    let mut palette_indices = Vec::with_capacity(palette_bytes.len() / 2);
    for chunk in palette_bytes.as_chunks::<2>().0 {
        palette_indices.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }

    Ok(G24Style {
        header,
        offsets,
        tile_data,
        clut_data,
        palette_indices,
    })
}

/// Decode all side and lid tiles into `StyTile` values at the atlas slots the
/// CMP converter uses.
///
/// | Atlas slot | Face byte | File tile |
/// |---|---|---|
/// | `0..=255` (side) | `N` | `N` |
/// | `256..=256+lid_tiles` (lid) | `N` | `side_tiles + N` |
///
/// Slot 0 is left transparent (CMP face byte 0 means "no face"). File tile 0
/// of each section is reserved/blank, so face byte `N` maps to file tile `N`
/// directly (the reference editor's `tile + 1` shift is already accounted for
/// by the 1-based face bytes).
pub fn decode_tiles(style: &G24Style) -> Result<Vec<StyTile>, String> {
    let side_tiles = style.header.side_tiles();
    let lid_tiles = style.header.lid_tiles();

    // Atlas slots: 0..=255 for sides, 256+1..=256+lid_tiles for lids.
    // Slot 0 stays transparent. Total slots = 256 + lid_tiles + 1.
    let max_slot = 256 + lid_tiles; // inclusive upper bound
    if max_slot >= usize::from(crate::mesh::TILE_COUNT) {
        return Err(format!(
            "GTA1 G24 needs atlas slot {max_slot}, but the viewer supports at most {}",
            crate::mesh::TILE_COUNT - 1
        ));
    }

    let mut tiles: Vec<StyTile> = (0..=max_slot)
        .map(|slot| StyTile {
            tile_id: slot as u16,
            width: 64,
            height: 64,
            pixels: vec![0u8; 64 * 64 * 4],
        })
        .collect();

    // Decode side tiles: atlas slot N ← file tile N (N = 1..=255).
    let side_count = 255usize.min(side_tiles);
    for (n, tile) in tiles.iter_mut().enumerate().take(side_count + 1).skip(1) {
        let file_tile = n; // face byte N → file tile N
        if let Some(rgba) = decode_tile(style, file_tile)? {
            tile.pixels = rgba;
        }
    }

    // Decode lid tiles: atlas slot 256+N ← file tile side_tiles + N.
    for n in 1..=lid_tiles {
        let file_tile = side_tiles + n;
        let slot = 256 + n;
        if let Some(rgba) = decode_tile(style, file_tile)? {
            tiles[slot].pixels = rgba;
        }
    }

    Ok(tiles)
}

/// Decode a single file tile into 64×64 RGBA pixels.
///
/// Returns `None` if the tile's pixels fall outside the tile data section
/// (e.g. padding tiles at the end of the last page row).
fn decode_tile(style: &G24Style, file_tile: usize) -> Result<Option<Vec<u8>>, String> {
    // Paged layout: 4 tiles per row, 256 pixels per scanline.
    let block_x = file_tile % TILES_PER_ROW;
    let block_y = file_tile / TILES_PER_ROW;
    let tile_base = block_y * BLOCK_ROW_BYTES + block_x * 64;

    // Bail out if the tile would read past the tile data.
    let last_byte = tile_base + 63 * ROW_STRIDE + 63;
    if last_byte >= style.tile_data.len() {
        return Ok(None);
    }

    // CLUT index for this tile at remap 0: palette_indices[4 * file_tile].
    let palette_slot = 4 * file_tile;
    let clut_index = style
        .palette_indices
        .get(palette_slot)
        .copied()
        .unwrap_or(0);

    let mut rgba = vec![0u8; TILE_BYTES * 4];
    for py in 0..64 {
        let src_row = tile_base + py * ROW_STRIDE;
        for px in 0..64 {
            let pixel = style.tile_data[src_row + px];
            let dst = (py * 64 + px) * 4;
            if pixel == 0 {
                rgba[dst + 3] = 0; // transparent
                continue;
            }
            if let Some([r, g, b]) = clut_lookup(&style.clut_data, clut_index, pixel) {
                rgba[dst] = r;
                rgba[dst + 1] = g;
                rgba[dst + 2] = b;
                rgba[dst + 3] = 255;
            }
        }
    }
    Ok(Some(rgba))
}

/// Look up a pixel index in a CLUT.
///
/// ```text
/// page   = clut_index / 64
/// slot   = clut_index % 64
/// offset = page * 65536 + slot * 4 + pixel * 256
/// rgb    = (data[offset + 2], data[offset + 1], data[offset])  // BGR
/// ```
fn clut_lookup(clut_data: &[u8], clut_index: u16, pixel: u8) -> Option<[u8; 3]> {
    let page = usize::from(clut_index / 64);
    let slot = usize::from(clut_index % 64);
    let offset = page * CLUT_PAGE_SIZE + slot * 4 + usize::from(pixel) * 256;
    let end = offset + 3;
    let bytes = clut_data.get(offset..end)?;
    // BGR order in the file.
    Some([bytes[2], bytes[1], bytes[0]])
}

fn parse_header(data: &[u8]) -> Result<G24Header, String> {
    let read = |offset: usize| -> Result<u32, String> {
        let end = offset + 4;
        let bytes = data
            .get(offset..end)
            .ok_or_else(|| format!("G24 header read at byte {offset} is out of bounds"))?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    Ok(G24Header {
        version: read(0)?,
        side_size: read(4)?,
        lid_size: read(8)?,
        aux_size: read(12)?,
        anim_size: read(16)?,
        clut_size: read(20)?,
        tile_clut_size: read(24)?,
        sprite_clut_size: read(28)?,
        newcar_clut_size: read(32)?,
        font_clut_size: read(36)?,
        palette_index_size: read(40)?,
        object_info_size: read(44)?,
        car_size: read(48)?,
        sprite_info_size: read(52)?,
        sprite_graphics_size: read(56)?,
        sprite_numbers_size: read(60)?,
    })
}

fn compute_offsets(header: &G24Header) -> Result<G24Offsets, String> {
    // Tile data is padded to a multiple of 4 tiles (one page row).
    let side = to_usize(header.side_size)?;
    let lid = to_usize(header.lid_size)?;
    let aux = to_usize(header.aux_size)?;
    let total_tile_bytes = side
        .checked_add(lid)
        .and_then(|v| v.checked_add(aux))
        .ok_or_else(|| "GTA1 G24 tile sizes overflow".to_string())?;
    let total_blocks = total_tile_bytes / TILE_BYTES;
    let extra = (TILES_PER_ROW - (total_blocks % TILES_PER_ROW)) % TILES_PER_ROW;
    let tile_data_size = (total_blocks + extra) * TILE_BYTES;

    let tiles = HEADER_SIZE;
    let anim = tiles
        .checked_add(tile_data_size)
        .ok_or_else(|| "GTA1 G24 anim offset overflows".to_string())?;
    let clut = anim
        .checked_add(to_usize(header.anim_size)?)
        .ok_or_else(|| "GTA1 G24 clut offset overflows".to_string())?;
    let clut_padded = round_up(to_usize(header.clut_size)?, CLUT_PAGE_SIZE);
    let palette_index = clut
        .checked_add(clut_padded)
        .ok_or_else(|| "GTA1 G24 palette_index offset overflows".to_string())?;
    let object_info = palette_index
        .checked_add(to_usize(header.palette_index_size)?)
        .ok_or_else(|| "GTA1 G24 object_info offset overflows".to_string())?;
    let car_info = object_info
        .checked_add(to_usize(header.object_info_size)?)
        .ok_or_else(|| "GTA1 G24 car_info offset overflows".to_string())?;
    let sprite_info = car_info
        .checked_add(to_usize(header.car_size)?)
        .ok_or_else(|| "GTA1 G24 sprite_info offset overflows".to_string())?;
    let sprite_graphics = sprite_info
        .checked_add(to_usize(header.sprite_info_size)?)
        .ok_or_else(|| "GTA1 G24 sprite_graphics offset overflows".to_string())?;
    let sprite_numbers = sprite_graphics
        .checked_add(to_usize(header.sprite_graphics_size)?)
        .ok_or_else(|| "GTA1 G24 sprite_numbers offset overflows".to_string())?;

    Ok(G24Offsets {
        tiles,
        anim,
        clut,
        palette_index,
        object_info,
        car_info,
        sprite_info,
        sprite_graphics,
        sprite_numbers,
    })
}

fn round_up(value: usize, multiple: usize) -> usize {
    value.div_ceil(multiple) * multiple
}

fn to_usize(value: u32) -> Result<usize, String> {
    usize::try_from(value)
        .map_err(|_| format!("GTA1 G24 section size {value} does not fit in memory"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal synthetic G24 with 4 side tiles + 2 lid tiles.
    fn synthetic_g24() -> Vec<u8> {
        let side_tiles = 4usize;
        let lid_tiles = 2usize;
        let aux_tiles = 0usize;
        let side_size = (side_tiles * TILE_BYTES) as u32;
        let lid_size = (lid_tiles * TILE_BYTES) as u32;

        // Total tile blocks: 4 + 2 = 6, padded to 8 (next multiple of 4).
        let total_blocks = side_tiles + lid_tiles + aux_tiles;
        let extra = (4 - (total_blocks % 4)) % 4;
        let tile_data_size = (total_blocks + extra) * TILE_BYTES;

        // CLUT: one page (65536 bytes) is enough for the test.
        let clut_size = CLUT_PAGE_SIZE as u32;
        // Palette indices: 4 per file tile, enough for 8 tiles = 32 u16s.
        let total_tiles = total_blocks + extra;
        let palette_index_size = (total_tiles * 4 * 2) as u32;

        let anim_size = 0u32;
        let object_info_size = 0u32;
        let car_size = 0u32;
        let sprite_info_size = 0u32;
        let sprite_graphics_size = 0u32;
        let sprite_numbers_size = 0u32;

        let mut data = Vec::new();
        // Header
        let header_fields = [
            VERSION,
            side_size,
            lid_size,
            0, // aux
            anim_size,
            clut_size,
            0,
            0,
            0,
            0,
            palette_index_size,
            object_info_size,
            car_size,
            sprite_info_size,
            sprite_graphics_size,
            sprite_numbers_size,
        ];
        for field in header_fields {
            data.extend_from_slice(&field.to_le_bytes());
        }

        // Tile data: fill with pixel value 1 for tile 1, 2 for tile 2, etc.
        // Paged layout: 4 tiles per row.
        let mut tile_data = vec![0u8; tile_data_size];
        for tile in 0..total_blocks + extra {
            let block_x = tile % 4;
            let block_y = tile / 4;
            let base = block_y * BLOCK_ROW_BYTES + block_x * 64;
            let value = (tile % 255 + 1) as u8;
            for py in 0..64 {
                for px in 0..64 {
                    tile_data[base + py * ROW_STRIDE + px] = value;
                }
            }
        }
        data.extend_from_slice(&tile_data);

        // CLUT: one 64 KiB page. CLUT index 0 → slot 0, pixel 1 → offset 256.
        // Put a recognizable BGR color there: B=10, G=20, R=30.
        let mut clut = vec![0u8; CLUT_PAGE_SIZE];
        // pixel 1, clut slot 0: offset = 0*65536 + 0*4 + 1*256 = 256
        clut[256] = 10; // B
        clut[257] = 20; // G
        clut[258] = 30; // R
                        // pixel 2, clut slot 0: offset = 512
        clut[512] = 40;
        clut[513] = 50;
        clut[514] = 60;
        data.extend_from_slice(&clut);

        // Palette indices: all point to CLUT index 0.
        for _ in 0..total_tiles * 4 {
            data.extend_from_slice(&0u16.to_le_bytes());
        }

        // Remaining sections are empty.
        data
    }

    #[test]
    fn synthetic_g24_parses_and_decodes() {
        let data = synthetic_g24();
        assert!(is_g24(&data));
        let style = parse(&data).unwrap();
        assert_eq!(style.header.version, VERSION);
        assert_eq!(style.header.side_tiles(), 4);
        assert_eq!(style.header.lid_tiles(), 2);

        let tiles = decode_tiles(&style).unwrap();
        // Slots 0..=258 (256 side slots + 2 lid slots + slot 0).
        assert_eq!(tiles.len(), 259);
        assert_eq!(tiles[0].tile_id, 0);
        assert_eq!(tiles[1].tile_id, 1);
        assert_eq!(tiles[256].tile_id, 256);
        assert_eq!(tiles[257].tile_id, 257);
        assert_eq!(tiles[258].tile_id, 258);

        // Tile 1 (file tile 1) is filled with pixel value 2 (tile index 1 % 255 + 1 = 2).
        // CLUT lookup for pixel 2 → (R=60, G=50, B=40).
        let px = &tiles[1].pixels;
        assert_eq!(&px[0..4], &[60, 50, 40, 255]);

        // Lid tile at slot 256+1=257 uses file tile side_tiles+1 = 5.
        // Tile 5 is filled with pixel value 6; CLUT entry is zero → opaque black.
        let lid_px = &tiles[257].pixels;
        assert_eq!(&lid_px[0..4], &[0, 0, 0, 255]);
        // Lid tile at slot 258 uses file tile 6, pixel value 7 → also opaque black.
        let lid_px2 = &tiles[258].pixels;
        assert_eq!(&lid_px2[0..4], &[0, 0, 0, 255]);
        // Slot 0 stays fully transparent (pixel 0 → alpha 0).
        assert_eq!(&tiles[0].pixels[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn clut_lookup_reads_bgr_and_pages() {
        let mut clut = vec![0u8; CLUT_PAGE_SIZE * 2];
        // CLUT index 65 → page 1, slot 1. pixel 10 → offset = 65536 + 4 + 2560 = 68100
        let offset = CLUT_PAGE_SIZE + 4 + 10 * 256;
        clut[offset] = 100; // B
        clut[offset + 1] = 150; // G
        clut[offset + 2] = 200; // R
        let result = clut_lookup(&clut, 65, 10).unwrap();
        assert_eq!(result, [200, 150, 100]); // RGB
    }

    #[test]
    fn rejects_bad_version() {
        let mut data = synthetic_g24();
        data[0..4].copy_from_slice(&999_u32.to_le_bytes());
        assert!(!is_g24(&data));
        let err = parse(&data).unwrap_err();
        assert!(err.contains("version"));
    }

    #[test]
    fn rejects_truncated_header() {
        let data = vec![0u8; 10];
        assert!(parse(&data).is_err());
    }

    #[test]
    fn local_g24_styles_parse_when_test_data_is_set() {
        let Some(root) = std::env::var_os("GMP_VIEWER_GTA1_DATA") else {
            return;
        };
        let root = std::path::PathBuf::from(root);
        for name in ["style001.g24", "style002.g24", "style003.g24"] {
            let path = root.join(name);
            if !path.exists() {
                continue;
            }
            let data = std::fs::read(&path).unwrap();
            assert!(is_g24(&data), "{name} was not detected as G24");
            let style = parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(style.header.version, VERSION);
            let side = style.header.side_tiles();
            let lid = style.header.lid_tiles();
            assert!(side > 0 && side <= 256, "{name}: side tiles {side}");
            assert!(lid > 0 && lid <= 256, "{name}: lid tiles {lid}");

            let tiles = decode_tiles(&style).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(tiles.len() <= usize::from(crate::mesh::TILE_COUNT));
            // At least some tiles should have non-transparent pixels.
            let non_empty = tiles
                .iter()
                .filter(|t| t.pixels.iter().any(|&p| p != 0))
                .count();
            assert!(non_empty > 0, "{name}: no decoded tiles have pixels");
        }
    }
}
