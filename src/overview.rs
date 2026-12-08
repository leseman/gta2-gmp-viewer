//! Top-down surface overview of a GMP map.
//!
//! For every column this picks the highest non-air block within the active
//! filter and classifies its ground surface. Blocks whose lid is a water tile
//! are shown as water.

use crate::mesh::MeshFilter;
use gta2_rs::map::{face_tile, BlockType, GmpMap};

/// The four ground surfaces shown by the top-down map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapSurface {
    Water,
    Field,
    Road,
    Pavement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverviewCell {
    /// Source cell whose block supplies the surface.
    pub cell: [i32; 3],
    pub surface: MapSurface,
}

/// Renderer-independent cells for the top-down map, in column order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapOverview {
    pub cells: Vec<OverviewCell>,
}

impl MapOverview {
    /// Inclusive `[x_min, y_min, x_max, y_max]` bounds of the shown cells.
    pub fn bounds(&self) -> Option<[i32; 4]> {
        let first = self.cells.first()?;
        let mut bounds = [first.cell[0], first.cell[1], first.cell[0], first.cell[1]];
        for cell in &self.cells[1..] {
            bounds[0] = bounds[0].min(cell.cell[0]);
            bounds[1] = bounds[1].min(cell.cell[1]);
            bounds[2] = bounds[2].max(cell.cell[0]);
            bounds[3] = bounds[3].max(cell.cell[1]);
        }
        Some(bounds)
    }

    pub fn surface_at(&self, x: i32, y: i32) -> Option<&OverviewCell> {
        self.cells
            .iter()
            .find(|cell| cell.cell[0] == x && cell.cell[1] == y)
    }
}

/// Water tiles used by the stock styles when no style file is loaded.
///
/// Every style puts tiles 608–619 in the `SPEC` water group; `ste.sty` also
/// uses 670 and 671.
pub fn default_water_tiles() -> Vec<u16> {
    (608..=619).chain(670..=671).collect()
}

/// Build the top-down surface overview for `map` within `filter`.
pub fn build_map_overview(map: &GmpMap, filter: MeshFilter, water_tiles: &[u16]) -> MapOverview {
    let mut cells = Vec::new();

    for (column_index, column) in map.columns.iter().enumerate() {
        let Some(column) = column else {
            continue;
        };
        let x = (column_index % 256) as i32;
        let y = (column_index / 256) as i32;

        // The highest non-air block is the surface seen from above.
        for (slot, &block_id) in column.block_ids.iter().enumerate().rev() {
            if block_id == 0 {
                continue;
            }
            let z = i32::from(column.offset) + slot as i32;
            if !filter.includes_cell(x, y, z) {
                continue;
            }
            let Some(block) = map.blocks.get(usize::from(block_id)) else {
                continue;
            };
            let block_type = BlockType::from_slope_byte(block.slope_type);
            let surface = match block_type {
                BlockType::Air => continue,
                BlockType::Road => MapSurface::Road,
                BlockType::Pavement => MapSurface::Pavement,
                BlockType::Field => {
                    if water_tiles.contains(&face_tile(block.lid)) {
                        MapSurface::Water
                    } else {
                        MapSurface::Field
                    }
                }
            };
            cells.push(OverviewCell {
                cell: [x, y, z],
                surface,
            });
            break;
        }
    }

    MapOverview { cells }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gta2_rs::map::{BlockInfo, Column, GmpMap};

    fn block(slope_type: u8, lid: u16) -> BlockInfo {
        BlockInfo {
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid,
            arrows: 0,
            slope_type,
        }
    }

    fn map_with_column(blocks: Vec<BlockInfo>, offset: u8, ids: Vec<u16>) -> GmpMap {
        let mut map = GmpMap {
            base: vec![[0; 256]; 256],
            columns: vec![None; 256 * 256],
            blocks: vec![block(0, 0)],
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        };
        map.blocks.extend(blocks);
        map.columns[5 * 256 + 7] = Some(Column {
            height: ids.len() as u8 + offset,
            offset,
            block_ids: ids,
        });
        map
    }

    fn single_block(slope_type: u8, lid: u16, water_tiles: &[u16]) -> MapOverview {
        let map = map_with_column(vec![block(slope_type, lid)], 0, vec![1]);
        build_map_overview(&map, MeshFilter::default(), water_tiles)
    }

    #[test]
    fn field_block_is_field_and_road_and_pavement_keep_their_surface() {
        let water = default_water_tiles();
        assert_eq!(
            single_block(3, 1, &water).cells[0].surface,
            MapSurface::Field
        );
        assert_eq!(
            single_block(1, 1, &water).cells[0].surface,
            MapSurface::Road
        );
        assert_eq!(
            single_block(2, 1, &water).cells[0].surface,
            MapSurface::Pavement
        );
    }

    #[test]
    fn field_block_with_water_lid_tile_is_water() {
        let water = default_water_tiles();
        assert!(water.contains(&608));
        assert_eq!(
            single_block(3, 608, &water).cells[0].surface,
            MapSurface::Water
        );
        // Block-type flag bits in slope_type don't change the surface type.
        assert_eq!(
            single_block((3) | 0x20, 608, &water).cells[0].surface,
            MapSurface::Water
        );
    }

    #[test]
    fn water_requires_field_block_with_water_lid() {
        let water = default_water_tiles();
        assert_eq!(
            single_block(1, 608, &water).cells[0].surface,
            MapSurface::Road
        );
        assert_eq!(
            single_block(2, 608, &water).cells[0].surface,
            MapSurface::Pavement
        );
        assert_eq!(
            single_block(3, 1, &water).cells[0].surface,
            MapSurface::Field
        );
    }

    #[test]
    fn water_lid_matches_masked_tile_number() {
        // `face_tile` strips flag bits in the upper six bits.
        let water = default_water_tiles();
        assert_eq!(
            single_block(3, 608 | 0xFC00, &water).cells[0].surface,
            MapSurface::Water
        );
    }

    #[test]
    fn air_is_transparent_and_topmost_non_air_block_wins() {
        let blocks = vec![
            block(1, 1), // road below
            block(3, 1), // field above
            block(0, 1), // air above, transparent
        ];
        let map = map_with_column(blocks, 0, vec![1, 2, 3]);
        let overview = build_map_overview(&map, MeshFilter::default(), &default_water_tiles());
        assert_eq!(overview.cells.len(), 1);
        assert_eq!(overview.cells[0].cell, [7, 5, 1]);
        assert_eq!(overview.cells[0].surface, MapSurface::Field);
    }

    #[test]
    fn filter_limits_overview_cells() {
        let map = map_with_column(vec![block(1, 1)], 0, vec![1]);
        let filter = MeshFilter {
            x_min: 0,
            x_max: 6,
            ..MeshFilter::default()
        };
        let overview = build_map_overview(&map, filter, &default_water_tiles());
        assert!(overview.cells.is_empty());
    }

    #[test]
    fn overview_bounds_and_surface_at() {
        let map = map_with_column(vec![block(1, 1)], 0, vec![1]);
        let overview = build_map_overview(&map, MeshFilter::default(), &default_water_tiles());
        assert_eq!(overview.bounds(), Some([7, 5, 7, 5]));
        assert_eq!(overview.surface_at(7, 5).unwrap().cell, [7, 5, 0]);
        assert!(overview.surface_at(4, 4).is_none());
        assert!(MapOverview::default().bounds().is_none());
    }

    #[test]
    fn local_real_bil_has_all_surfaces_and_water_when_test_data_is_set() {
        let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
            return;
        };
        let root = std::path::PathBuf::from(root);
        let Ok(gmp_data) = std::fs::read(root.join("bil.gmp")) else {
            return;
        };
        let map = gta2_rs::map::parse_gmp(&gmp_data).unwrap();
        let water_tiles = match std::fs::read(root.join("bil.sty")) {
            Ok(sty_data) => {
                let sty = gta2_rs::sty::StyFile::parse(&sty_data).unwrap();
                (0..gta2_rs::sty::TILE_COUNT as u16)
                    .filter(|&tile| sty.tile_groups.is_water(tile))
                    .collect::<Vec<_>>()
            }
            Err(_) => default_water_tiles(),
        };
        let overview = build_map_overview(&map, MeshFilter::default(), &water_tiles);
        for surface in [
            MapSurface::Water,
            MapSurface::Field,
            MapSurface::Road,
            MapSurface::Pavement,
        ] {
            assert!(overview.cells.iter().any(|cell| cell.surface == surface));
        }
    }
}
