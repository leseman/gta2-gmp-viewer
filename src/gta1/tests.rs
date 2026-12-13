use super::cmp::{is_cmp, parse};
use super::cmp::{CmpBlock, VERSION};
use super::convert::GTA1_LID_TILE_BASE;
use super::{convert, Gta1Map};
use std::path::PathBuf;

const BLOCK_RECORD_SIZE: usize = 8;
const MAP_CELLS: usize = 256 * 256;

struct Fixture {
    version: u32,
    style: u8,
    sample: u8,
    reserved: u16,
    column: Vec<u16>,
    blocks: Vec<[u8; BLOCK_RECORD_SIZE]>,
    base: Vec<u32>,
    object_pos: Vec<u8>,
    route: Vec<u8>,
    location: Vec<u8>,
    nav_data: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            version: VERSION,
            style: 1,
            sample: 0,
            reserved: 0,
            // Reserve word 0 so no base cell can point at offset 0.
            column: vec![0],
            blocks: Vec::new(),
            base: vec![0; MAP_CELLS],
            object_pos: Vec::new(),
            route: Vec::new(),
            location: vec![0; 108],
            nav_data: Vec::new(),
        }
    }

    fn add_column(&mut self, words: &[u16]) -> u32 {
        let offset = u32::try_from(self.column.len() * 2).expect("fixture column fits");
        self.column.extend_from_slice(words);
        offset
    }

    fn add_block(&mut self, left: u8, right: u8, top: u8, bottom: u8, lid: u8) -> u16 {
        self.add_record(0, 0, [left, right, top, bottom, lid])
    }

    fn add_record(&mut self, type_map: u16, type_map_ext: u8, faces: [u8; 5]) -> u16 {
        let mut record = [0; BLOCK_RECORD_SIZE];
        record[0..2].copy_from_slice(&type_map.to_le_bytes());
        record[2] = type_map_ext;
        record[3..8].copy_from_slice(&faces);
        self.blocks.push(record);
        u16::try_from(self.blocks.len() - 1).expect("fixture block id fits")
    }

    /// Add a column from a ground-to-top stack.
    fn add_stack(&mut self, ground_to_top: &[u16]) -> u32 {
        assert!(ground_to_top.len() <= 6, "fixture column is too tall");
        let air_count = 6 - ground_to_top.len() as u16;
        let mut words = Vec::with_capacity(ground_to_top.len() + 1);
        words.push(air_count);
        words.extend(ground_to_top.iter().rev().copied());
        self.add_column(&words)
    }

    fn set_cell(&mut self, x: usize, y: usize, offset: u32) {
        self.base[y * 256 + x] = offset;
    }

    fn bytes(&self) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&self.version.to_le_bytes());
        data.push(self.style);
        data.push(self.sample);
        data.extend_from_slice(&self.reserved.to_le_bytes());
        data.extend_from_slice(&(self.route.len() as u32).to_le_bytes());
        data.extend_from_slice(&(self.object_pos.len() as u32).to_le_bytes());
        data.extend_from_slice(&((self.column.len() * 2) as u32).to_le_bytes());
        data.extend_from_slice(&((self.blocks.len() * BLOCK_RECORD_SIZE) as u32).to_le_bytes());
        data.extend_from_slice(&(self.nav_data.len() as u32).to_le_bytes());
        for offset in &self.base {
            data.extend_from_slice(&offset.to_le_bytes());
        }
        for word in &self.column {
            data.extend_from_slice(&word.to_le_bytes());
        }
        for block in &self.blocks {
            data.extend_from_slice(block);
        }
        data.extend_from_slice(&self.object_pos);
        data.extend_from_slice(&self.route);
        assert_eq!(
            self.location.len(),
            108,
            "fixture location must be 108 bytes"
        );
        data.extend_from_slice(&self.location);
        data.extend_from_slice(&self.nav_data);
        data
    }
}

#[test]
fn minimal_valid_cmp_is_detected_and_parsed() {
    let fixture = Fixture::new();
    let data = fixture.bytes();

    assert!(is_cmp(&data));
    let map = parse(&data).expect("minimal fixture should parse");
    assert_eq!(map.header.version, VERSION);
    assert_eq!(map.header.style, 1);
    assert_eq!(map.header.block_count(), 0);
    assert_eq!(map.sections.nav_data.end, data.len());
    assert_eq!(map.base.len(), MAP_CELLS);
    assert_eq!(map.columns.len(), MAP_CELLS);
    assert_eq!(map.occupied_cells(), 0);
    assert!(map.column_at_cell(0, 0).is_none());
    assert!(map.column_at_cell(255, 255).is_none());
}

#[test]
fn one_block_column_keeps_ground_order_and_block_fields() {
    let mut fixture = Fixture::new();
    let block_id = fixture.add_block(11, 22, 33, 44, 55);
    let offset = fixture.add_column(&[5, block_id]);
    fixture.set_cell(10, 20, offset);

    let map = parse(&fixture.bytes()).unwrap();
    let column = map.column_at_cell(10, 20).unwrap();
    assert_eq!(column.air_count, 5);
    assert_eq!(column.solid_count(), 1);
    assert_eq!(column.block_ids, vec![block_id]);

    let block = map.blocks[usize::from(block_id)];
    assert_eq!(block.left, 11);
    assert_eq!(block.right, 22);
    assert_eq!(block.top, 33);
    assert_eq!(block.bottom, 44);
    assert_eq!(block.lid, 55);
}

#[test]
fn full_six_block_column_is_ordered_ground_to_top() {
    let mut fixture = Fixture::new();
    let ids: Vec<u16> = (0..6u8)
        .map(|index| fixture.add_block(index, 0, 0, 0, 0))
        .collect();
    // Word 1 is the top block and word 6 is the ground block.
    let offset = fixture.add_column(&[0, ids[5], ids[4], ids[3], ids[2], ids[1], ids[0]]);
    fixture.set_cell(0, 0, offset);

    let map = parse(&fixture.bytes()).unwrap();
    let column = map.column_at_cell(0, 0).unwrap();
    assert_eq!(column.air_count, 0);
    assert_eq!(column.solid_count(), 6);
    assert_eq!(column.block_ids, ids);
}

#[test]
fn shared_column_offsets_resolve_to_equal_columns() {
    let mut fixture = Fixture::new();
    let block_id = fixture.add_block(1, 0, 0, 0, 0);
    let offset = fixture.add_column(&[5, block_id]);
    fixture.set_cell(3, 3, offset);
    fixture.set_cell(200, 100, offset);

    let map = parse(&fixture.bytes()).unwrap();
    assert_eq!(map.occupied_cells(), 2);
    assert_eq!(map.columns[3 * 256 + 3], map.columns[100 * 256 + 200]);
}

#[test]
fn rejects_bad_versions_truncated_headers_and_non_cmp_data() {
    assert!(parse(&[]).is_err());
    assert!(parse(&[0; 27]).is_err());
    assert!(!is_cmp(&[]));
    assert!(!is_cmp(b"GBMP\0\0"));
    assert!(!is_cmp(b"not a map at all"));

    let mut fixture = Fixture::new();
    fixture.version = VERSION + 1;
    assert!(parse(&fixture.bytes()).is_err());
    assert!(!is_cmp(&fixture.bytes()));
}

#[test]
fn rejects_misaligned_or_mismatched_sections() {
    let data = Fixture::new().bytes();

    let with_header_u32 = |offset: usize, value: u32| {
        let mut data = data.clone();
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        data
    };

    assert!(parse(&with_header_u32(16, 1))
        .unwrap_err()
        .contains("u16-aligned"));
    assert!(parse(&with_header_u32(20, 9))
        .unwrap_err()
        .contains("multiple of 8"));
    assert!(parse(&with_header_u32(12, 13))
        .unwrap_err()
        .contains("multiple of 14"));
    assert!(parse(&with_header_u32(24, 34))
        .unwrap_err()
        .contains("multiple of 35"));

    let mut trailing = data.clone();
    trailing.push(0);
    assert!(parse(&trailing).unwrap_err().contains("file is"));

    let mut truncated = data;
    truncated.pop();
    assert!(parse(&truncated).is_err());
}

#[test]
fn rejects_bad_base_offsets() {
    let mut fixture = Fixture::new();
    fixture.set_cell(0, 0, 2);
    assert!(parse(&fixture.bytes())
        .unwrap_err()
        .contains("outside the column pool"));

    let mut fixture = Fixture::new();
    fixture.set_cell(0, 0, 1);
    assert!(parse(&fixture.bytes()).unwrap_err().contains("u16-aligned"));
}

#[test]
fn rejects_bad_columns_and_block_references() {
    let mut fixture = Fixture::new();
    let offset = fixture.add_column(&[7]);
    fixture.set_cell(0, 0, offset);
    assert!(parse(&fixture.bytes()).unwrap_err().contains("air count"));

    let mut fixture = Fixture::new();
    let offset = fixture.add_column(&[5, 0]);
    fixture.set_cell(0, 0, offset);
    assert!(parse(&fixture.bytes())
        .unwrap_err()
        .contains("references block 0"));

    let mut fixture = Fixture::new();
    let offset = fixture.add_column(&[3, 0]);
    fixture.set_cell(0, 0, offset);
    assert!(parse(&fixture.bytes()).unwrap_err().contains("block word"));
}

#[test]
fn block_type_slope_flat_and_rotation_helpers_match_type_map_bits() {
    let block = CmpBlock {
        type_map: (2 << 14) | (44 << 8) | (4 << 4) | 0x80 | 0x0F,
        type_map_ext: 0,
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
    };
    assert_eq!(block.block_type(), 4);
    assert_eq!(block.slope(), 44);
    assert!(block.is_flat());
    assert_eq!(block.lid_rotation(), 2);
}

#[test]
fn conversion_places_ground_at_z_zero_and_keeps_top_order() {
    let mut fixture = Fixture::new();
    let ground = fixture.add_block(11, 0, 0, 0, 21);
    let top = fixture.add_block(12, 0, 0, 0, 22);
    let offset = fixture.add_stack(&[ground, top]);
    fixture.set_cell(5, 6, offset);

    let parsed = super::parse(&fixture.bytes()).unwrap();
    let converted = convert(&parsed).unwrap();
    let column = converted.columns[6 * 256 + 5].as_ref().unwrap();
    assert_eq!(column.offset, 0);
    assert_eq!(column.height, 2);
    assert_eq!(column.block_ids.len(), 2);

    let ground_block = converted.blocks[usize::from(column.block_ids[0])];
    let top_block = converted.blocks[usize::from(column.block_ids[1])];
    assert_eq!(ground_block.left, 11);
    assert_eq!(ground_block.lid, GTA1_LID_TILE_BASE + 21);
    assert_eq!(top_block.left, 12);
    assert_eq!(top_block.lid, GTA1_LID_TILE_BASE + 22);
}

#[test]
fn conversion_reserves_block_zero_and_dedups_shared_records() {
    let mut fixture = Fixture::new();
    let block = fixture.add_block(1, 2, 3, 4, 5);
    let offset = fixture.add_stack(&[block]);
    fixture.set_cell(0, 0, offset);
    fixture.set_cell(1, 0, offset);

    let parsed = super::parse(&fixture.bytes()).unwrap();
    let converted = convert(&parsed).unwrap();
    let left = converted.columns[0].as_ref().unwrap();
    let right = converted.columns[1].as_ref().unwrap();
    assert_eq!(left.block_ids, right.block_ids);
    assert_eq!(left.block_ids[0], 1, "block id 0 is reserved for air");
    assert_eq!(converted.blocks.len(), 2);
}

#[test]
fn conversion_creates_separate_variants_for_different_surfaces() {
    let mut fixture = Fixture::new();
    // The same type-0 graphic block sits under a road carrier in one cell and
    // under a pavement carrier in another, so it needs two converted records.
    let graphic = fixture.add_block(1, 1, 1, 1, 1);
    let road = fixture.add_record(2 << 4, 0, [0; 5]);
    let pavement = fixture.add_record(3 << 4, 0, [0; 5]);

    let road_column = fixture.add_stack(&[graphic, road]);
    let pavement_column = fixture.add_stack(&[graphic, pavement]);
    fixture.set_cell(0, 0, road_column);
    fixture.set_cell(1, 0, pavement_column);

    let parsed = super::parse(&fixture.bytes()).unwrap();
    let converted = convert(&parsed).unwrap();
    let road_id = converted.columns[0].as_ref().unwrap().block_ids[0];
    let pavement_id = converted.columns[1].as_ref().unwrap().block_ids[0];
    assert_ne!(road_id, pavement_id);
    assert_eq!(
        converted.blocks[usize::from(road_id)].block_type(),
        gta2_rs::map::BlockType::Road
    );
    assert_eq!(
        converted.blocks[usize::from(pavement_id)].block_type(),
        gta2_rs::map::BlockType::Pavement
    );
}

#[test]
fn conversion_keeps_tile_ids_below_the_viewer_limit() {
    let mut fixture = Fixture::new();
    let block = fixture.add_block(255, 255, 255, 255, 255);
    let offset = fixture.add_stack(&[block]);
    fixture.set_cell(0, 0, offset);

    let parsed = super::parse(&fixture.bytes()).unwrap();
    let converted = convert(&parsed).unwrap();
    let id = converted.columns[0].as_ref().unwrap().block_ids[0];
    let block = converted.blocks[usize::from(id)];
    for face in [block.left, block.right, block.top, block.bottom, block.lid] {
        assert!(gta2_rs::map::face_tile(face) < crate::mesh::TILE_COUNT);
    }
}

#[test]
fn objects_routes_and_locations_parse_from_sections() {
    let mut fixture = Fixture::new();

    // One object record: x=10, y=20, z=3, type=5, remap=0 (map object)
    let mut obj = Vec::new();
    obj.extend_from_slice(&10_u16.to_le_bytes());
    obj.extend_from_slice(&20_u16.to_le_bytes());
    obj.extend_from_slice(&3_u16.to_le_bytes());
    obj.push(5); // type
    obj.push(0); // remap (< 128 = map object)
    obj.extend_from_slice(&0_u16.to_le_bytes()); // rotation
    obj.extend_from_slice(&0_u16.to_le_bytes()); // pitch
    obj.extend_from_slice(&0_u16.to_le_bytes()); // roll
                                                 // One car record: x=30, y=40, z=1, type=2, remap=130 (>= 128 = car)
    obj.extend_from_slice(&30_u16.to_le_bytes());
    obj.extend_from_slice(&40_u16.to_le_bytes());
    obj.extend_from_slice(&1_u16.to_le_bytes());
    obj.push(2);
    obj.push(130);
    obj.extend_from_slice(&0_u16.to_le_bytes());
    obj.extend_from_slice(&0_u16.to_le_bytes());
    obj.extend_from_slice(&0_u16.to_le_bytes());
    fixture.object_pos = obj;

    // One route: 3 vertices, type 255 (police)
    let mut route = vec![3, 255, 10, 20, 0, 11, 20, 0, 12, 21, 0];
    // One roadblock route: 2 vertices, type 7
    route.extend_from_slice(&[2, 7, 50, 60, 1, 51, 61, 1]);
    fixture.route = route;

    // Location: 108 bytes. Police at (1,2,3), hospital at (4,5,6), fire at (7,8,9)
    let mut location = vec![0u8; 108];
    // Group 0 (police), record 0: bytes 0..3
    location[0] = 1;
    location[1] = 2;
    location[2] = 3;
    // Group 1 (hospital), record 0: bytes 18..21
    location[18] = 4;
    location[19] = 5;
    location[20] = 6;
    // Group 4 (fire), record 0: bytes 72..75
    location[72] = 7;
    location[73] = 8;
    location[74] = 9;

    fixture.location = location;
    let data = fixture.bytes();
    let parsed = super::parse(&data).unwrap();

    assert_eq!(parsed.objects.len(), 2);
    assert!(!parsed.objects[0].is_car());
    assert!(parsed.objects[1].is_car());
    assert_eq!(parsed.objects[0].x, 10);
    assert_eq!(parsed.objects[1].remap, 130);
    assert_eq!(parsed.object_count(), 1);
    assert_eq!(parsed.car_count(), 1);

    assert_eq!(parsed.routes.len(), 2);
    assert!(parsed.routes[0].is_police());
    assert_eq!(parsed.routes[0].vertices.len(), 3);
    assert_eq!(parsed.routes[0].vertices[0], [10, 20, 0]);
    assert!(!parsed.routes[1].is_police());
    assert_eq!(parsed.routes[1].route_type, 7);
    assert_eq!(parsed.routes[1].vertices.len(), 2);

    assert_eq!(parsed.locations.police, vec![[1, 2, 3]]);
    assert_eq!(parsed.locations.hospital, vec![[4, 5, 6]]);
    assert_eq!(parsed.locations.fire, vec![[7, 8, 9]]);
}

#[test]
fn route_with_zero_vertices_is_rejected() {
    let mut fixture = Fixture::new();
    fixture.route = vec![0, 1, 10, 20, 0]; // num_vertices = 0
    let data = fixture.bytes();
    let result = super::parse(&data);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("zero vertices"));
}

#[test]
fn routes_with_more_than_50_vertices_are_accepted() {
    // Retail maps (sanb.cmp) contain routes with up to 69 vertices; the CDS
    // spec's 1..=50 limit is not enforced by the game data.
    let mut fixture = Fixture::new();
    let mut route = vec![69, 255]; // 69 vertices, police route
    for i in 0..69 {
        route.extend_from_slice(&[i as u8, (i + 1) as u8, 0]);
    }
    fixture.route = route;
    let data = fixture.bytes();
    let parsed = super::parse(&data).unwrap();
    assert_eq!(parsed.routes.len(), 1);
    assert_eq!(parsed.routes[0].vertices.len(), 69);
}

#[test]
fn truncated_route_is_rejected() {
    let mut fixture = Fixture::new();
    fixture.route = vec![5, 1, 10, 20]; // claims 5 vertices but only 2 bytes of data
    let data = fixture.bytes();
    let result = super::parse(&data);
    assert!(result.is_err());
}

#[test]
fn nav_sectors_convert_to_navigation_zones() {
    let mut fixture = Fixture::new();
    // One nav record: x=10, y=20, w=30, h=40, sam=5, name="Downtown"
    let mut nav = vec![10, 20, 30, 40, 5];
    nav.extend_from_slice(b"Downtown\0");
    nav.resize(35, 0);
    fixture.nav_data = nav;
    // An empty nav record (all zeros) should be skipped.
    fixture.nav_data.extend_from_slice(&[0; 35]);

    let parsed = super::parse(&fixture.bytes()).unwrap();
    assert_eq!(parsed.nav_sectors.len(), 2);

    let converted = convert(&parsed).unwrap();
    assert_eq!(converted.zones.len(), 1, "empty nav sectors are skipped");
    let zone = &converted.zones[0];
    assert_eq!(zone.zone_type, crate::zones::GTA1_NAV_ZONE_TYPE);
    assert_eq!(zone.x, 10);
    assert_eq!(zone.y, 20);
    assert_eq!(zone.w, 30);
    assert_eq!(zone.h, 40);
    assert_eq!(zone.name, "Downtown");
}

#[test]
fn local_gta1_maps_parse_when_test_data_is_set() {
    let Some(root) = std::env::var_os("GMP_VIEWER_GTA1_DATA") else {
        return;
    };
    let root = PathBuf::from(root);
    let cases = [
        ("miami.cmp", 3, 3_595),
        ("nyc.cmp", 1, 5_318),
        ("sanb.cmp", 2, 4_022),
    ];

    let mut checked = 0usize;
    for (name, style, block_count) in cases {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        assert!(is_cmp(&data), "{} was not detected as CMP", path.display());
        let map = parse(&data).unwrap_or_else(|error| panic!("{}: {error}", path.display()));

        assert_eq!(map.header.version, VERSION, "{}", path.display());
        assert_eq!(map.header.style, style, "{}", path.display());
        assert_eq!(map.header.block_count(), block_count, "{}", path.display());
        assert_eq!(map.blocks.len(), block_count, "{}", path.display());
        assert_eq!(map.sections.nav_data.end, data.len(), "{}", path.display());
        assert_eq!(map.base.len(), MAP_CELLS);
        assert!(map.occupied_cells() > 0, "{}", path.display());
        assert!(
            map.columns
                .iter()
                .flatten()
                .all(|column| { column.block_ids.len() <= 6 && column.air_count <= 6 }),
            "{}",
            path.display()
        );

        let converted = convert(&Gta1Map {
            cmp: map,
            nav_sectors: Vec::new(),
            objects: Vec::new(),
            routes: Vec::new(),
            locations: Default::default(),
        })
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(
            converted
                .columns
                .iter()
                .flatten()
                .all(|column| column.offset == 0
                    && usize::from(column.height) == column.block_ids.len()
                    && column.block_ids.iter().all(|&id| id != 0)),
            "{}",
            path.display()
        );
        assert!(
            converted.blocks.len() < usize::from(u16::MAX),
            "{}",
            path.display()
        );

        let mesh = crate::mesh::extract_mesh(&converted);
        assert!(mesh.triangle_count() > 0, "{} has no mesh", path.display());
        assert!(mesh.bounds.is_some(), "{}", path.display());
        assert!(
            mesh.triangle_tile_ids
                .iter()
                .all(|&tile| tile < crate::mesh::TILE_COUNT),
            "{}",
            path.display()
        );

        let overview = crate::overview::build_map_overview(
            &converted,
            crate::mesh::MeshFilter::default(),
            &[],
        );
        assert!(
            !overview.cells.is_empty(),
            "{} has no overview cells",
            path.display()
        );

        checked += 1;
    }

    assert!(
        checked > 0,
        "no GTA1 CMP files found under {}",
        root.display()
    );
}
