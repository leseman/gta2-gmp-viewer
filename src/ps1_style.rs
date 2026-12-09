//! PlayStation 1 `.STY` style-file tile decoding.
//!
//! PS1 styles have no `GBST` header or chunks. Their 384 32×32, 4-bit tiles
//! occupy six `0x8800` blocks at the end of the file; each block also contains
//! one 16-colour, 15-bit palette per tile. The `SPEC` material lists near the
//! start of the file retain the same nine groups as PC styles. Source layout
//! and conversion follow the read-only `STY viewer` decoder.

use gta2_rs::sty::StyTile;

const PS1_TILE_BLOCKS: usize = 6;
const PS1_TILES_PER_BLOCK: usize = 64;
const PS1_TILE_SIZE: usize = 32;
const PS1_TILE_BLOCK_SIZE: usize = 0x8800;
const PS1_TILE_PIXELS_PER_BLOCK: usize = 0x8000;
const PS1_TILE_COUNT: usize = PS1_TILE_BLOCKS * PS1_TILES_PER_BLOCK;
const PS1_TILE_BLOCKS_BYTES: usize = PS1_TILE_BLOCKS * PS1_TILE_BLOCK_SIZE;

const SPEC_GROUP_COUNT: usize = 9;
/// `SPEC` group 4, preceded in `material_groups` by groups 2 and 3.
const SPEC_WATER_GROUP: usize = 4;
const SPEC_FIRST_GROUP: usize = 2;

/// Font-signature records used to locate the PS1 sprite table.
const PS1_FONT1_SIGNATURE: [[u8; 4]; 3] = [[2, 16, 3, 0], [3, 16, 5, 0], [3, 16, 6, 0]];

#[derive(Debug, Clone)]
pub struct Ps1Style {
    pub tiles: Vec<StyTile>,
    pub water_tiles: Vec<u16>,
}

/// Decode all tiles and `SPEC` water entries from a PlayStation style.
pub fn decode(data: &[u8]) -> Result<Ps1Style, String> {
    let tile_base = data
        .len()
        .checked_sub(PS1_TILE_BLOCKS_BYTES)
        .ok_or_else(|| "PlayStation STY file is too small for its tile data".to_string())?;

    let mut tiles = Vec::with_capacity(PS1_TILE_COUNT);
    let tile_data = &data[tile_base..];
    for index in 0..PS1_TILE_COUNT {
        let tile = decode_tile(tile_data, index)
            .ok_or_else(|| format!("PlayStation STY tile {index} is truncated"))?;
        tiles.push(tile);
    }

    let water_tiles = extract_material_groups(data)?
        .get(SPEC_WATER_GROUP - SPEC_FIRST_GROUP)
        .cloned()
        .unwrap_or_default();

    Ok(Ps1Style { tiles, water_tiles })
}

fn decode_tile(tiles: &[u8], index: usize) -> Option<StyTile> {
    let block = index / PS1_TILES_PER_BLOCK;
    let in_block = index % PS1_TILES_PER_BLOCK;
    let tile_x = in_block % 8;
    let tile_y = in_block / 8;
    let block_base = block * PS1_TILE_BLOCK_SIZE;
    let clut_base = block_base + PS1_TILE_PIXELS_PER_BLOCK + in_block * 32;

    let mut pixels = vec![0u8; PS1_TILE_SIZE * PS1_TILE_SIZE * 4];
    for y in 0..PS1_TILE_SIZE {
        for x in 0..PS1_TILE_SIZE {
            let row = block_base + (tile_y * PS1_TILE_SIZE + y) * 128 + tile_x * 16;
            let byte = *tiles.get(row + x / 2)?;
            let colour_index = usize::from((byte >> ((x & 1) * 4)) & 0x0F);
            if colour_index == 0 {
                continue;
            }
            let colour_offset = clut_base + colour_index * 2;
            let colour_bytes = tiles.get(colour_offset..colour_offset + 2)?;
            let colour_value = u16::from_le_bytes([colour_bytes[0], colour_bytes[1]]);
            let [red, green, blue] = psx_rgb15(colour_value);
            let destination = (y * PS1_TILE_SIZE + x) * 4;
            pixels[destination] = red;
            pixels[destination + 1] = green;
            pixels[destination + 2] = blue;
            pixels[destination + 3] = 255;
        }
    }

    Some(StyTile {
        tile_id: index as u16,
        width: PS1_TILE_SIZE as u16,
        height: PS1_TILE_SIZE as u16,
        pixels,
    })
}

/// Expand a 15-bit PlayStation colour (bits 0-4 red, 5-9 green, 10-14 blue).
fn psx_rgb15(value: u16) -> [u8; 3] {
    let channel = |bits: u16| ((u32::from(bits) * 510 + 31) / 62) as u8;
    [
        channel(value & 0x1F),
        channel((value >> 5) & 0x1F),
        channel((value >> 10) & 0x1F),
    ]
}

fn extract_material_groups(data: &[u8]) -> Result<Vec<Vec<u16>>, String> {
    let pixel_base = psx_find_pixel_base(data)
        .ok_or("PlayStation STY end-of-tables marker not found".to_string())?;

    let mut sprite_counts = [0usize; 6];
    for (index, count) in sprite_counts.iter_mut().enumerate() {
        *count = usize::from(
            le_u16(data, index * 2)
                .ok_or_else(|| "PlayStation STY file is too small".to_string())?,
        );
    }
    let sprite_count: usize = sprite_counts.iter().sum();
    let first_font: usize = sprite_counts[..5].iter().sum();
    let font_count = usize::from(
        le_u16(data, 0x10).ok_or_else(|| "PlayStation STY file is too small".to_string())?,
    );
    if font_count == 0 || font_count > 64 {
        return Err("PlayStation STY file has an invalid font count".to_string());
    }
    let mission_font_glyphs =
        le_u16(data, 0x12).ok_or_else(|| "PlayStation STY file is too small".to_string())?;

    let sprite_table = psx_find_sprite_table(
        data,
        pixel_base,
        first_font,
        mission_font_glyphs,
        sprite_count,
    )?;

    let palette_list_start = find_palette_list_start(data, sprite_table)?;
    let font_table_end = 0x10 + 2 + font_count * 2;
    let list_start = (font_table_end + sprite_counts[0] + 3) & !3;

    let mut groups = Vec::with_capacity(SPEC_GROUP_COUNT);
    let mut position = list_start;
    for _ in 0..SPEC_GROUP_COUNT {
        let mut tiles = Vec::new();
        loop {
            if position + 2 > palette_list_start {
                return Err("PlayStation STY material lists are malformed".to_string());
            }
            let value = le_u16(data, position)
                .ok_or("PlayStation STY material lists are truncated".to_string())?;
            position += 2;
            if value == 0 {
                break;
            }
            tiles.push(value);
        }
        groups.push(tiles);
    }
    Ok(groups)
}

fn find_palette_list_start(data: &[u8], sprite_table: usize) -> Result<usize, String> {
    let mut scan = sprite_table;
    while scan > 0x20 && le_u16(data, scan - 2) != Some(0xFFFF) {
        scan -= 2;
    }
    if scan <= 0x20 {
        return Err("PlayStation STY palette number table not found".to_string());
    }
    Ok(scan)
}

/// Locate the start of the PlayStation sprite pixel data.
fn psx_find_pixel_base(data: &[u8]) -> Option<usize> {
    for k in 0..256u32 {
        let offset = data.len().checked_sub(0xD0000 + 32 * k as usize)?;
        if offset > 4
            && data
                .get(offset - 4..offset)
                .is_some_and(|marker| marker == [0xFF, 0xFF, 0x00, 0x00])
        {
            return Some(offset);
        }
    }
    None
}

fn psx_find_sprite_table(
    data: &[u8],
    pixel_base: usize,
    first_font: usize,
    mission_font_glyphs: u16,
    sprite_count: usize,
) -> Result<usize, String> {
    let signature_offset = (first_font + usize::from(mission_font_glyphs)) * 8;
    let mut offset = 0usize;
    while offset + 32 <= pixel_base {
        let matches = PS1_FONT1_SIGNATURE.iter().enumerate().all(|(index, sig)| {
            let record = match index {
                0 => offset + 4,
                1 => offset + 12,
                _ => offset + 28,
            };
            data.get(record..record + 4) == Some(sig.as_slice())
        });
        if matches {
            if let Some(table) = offset
                .checked_sub(signature_offset)
                .filter(|table| *table >= 0x20)
            {
                if psx_sprite_table_is_plausible(data, table, sprite_count, pixel_base) {
                    return Ok(table);
                }
            }
        }
        offset += 4;
    }
    Err("PlayStation STY sprite index table not found".to_string())
}

fn psx_sprite_table_is_plausible(
    data: &[u8],
    sprite_table: usize,
    sprite_count: usize,
    pixel_base: usize,
) -> bool {
    let Some(end) = sprite_table.checked_add(sprite_count * 8) else {
        return false;
    };
    if end >= pixel_base {
        return false;
    }
    for index in 0..sprite_count {
        let record = sprite_table + index * 8;
        let Some(address) = le_u32(data, record) else {
            return false;
        };
        let Some(row_bytes) = data.get(record + 4).copied() else {
            return false;
        };
        let Some(height) = data.get(record + 5).copied() else {
            return false;
        };
        let Some(flags) = data.get(record + 7).copied() else {
            return false;
        };
        if address >> 16 > 16 || row_bytes > 128 || height > 250 || flags > 1 {
            return false;
        }
    }
    true
}

fn le_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn le_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_15_bit_colours_and_transparent_pixels() {
        assert_eq!(psx_rgb15(0x001F), [255, 0, 0]);
        assert_eq!(psx_rgb15(0x03E0), [0, 255, 0]);
        assert_eq!(psx_rgb15(0x7C00), [0, 0, 255]);
        assert_eq!(psx_rgb15(0), [0, 0, 0]);

        let mut tiles = vec![0u8; PS1_TILE_BLOCK_SIZE];
        // First pixel uses CLUT entry 1; CLUT entry 1 is pure red.
        tiles[0] = 0x01;
        let clut = PS1_TILE_PIXELS_PER_BLOCK;
        tiles[clut + 2..clut + 4].copy_from_slice(&0x001Fu16.to_le_bytes());
        let tile = decode_tile(&tiles, 0).unwrap();
        assert_eq!(tile.width, 32);
        assert_eq!(tile.height, 32);
        assert_eq!(&tile.pixels[0..4], &[255, 0, 0, 255]);
        assert_eq!(&tile.pixels[4..8], &[0, 0, 0, 0]);
    }
}
