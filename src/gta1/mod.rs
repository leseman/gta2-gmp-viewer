//! GTA1 `.CMP` support.
//!
//! Phase 1 parses the container, converts its block columns, faces, surfaces
//! and slopes into the viewer's synthetic `GmpMap`, and reports a synthetic
//! section inventory. `.G24` tile styles and extended metadata arrive in
//! later phases; see `PLAN-GTA1-CMP.md`.

// Some parser fields and helpers are only used by later GTA1 phases.
#![allow(dead_code)]

pub mod cmp;
mod convert;
pub mod g24;

#[cfg(test)]
mod tests;

use std::ops::Range;

use gta2_rs::map::GmpMap;

use crate::inventory::{ChunkInfo, GmpInventory};

/// Parsed GTA1 `.CMP` map plus the raw pools needed by later phases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gta1Map {
    pub cmp: cmp::CmpMap,
    /// Raw nav sectors parsed from nav_data (phase 2).
    pub nav_sectors: Vec<cmp::NavSector>,
    /// Object and parked-car positions from object_pos.
    pub objects: Vec<cmp::CmpObject>,
    /// Routes from the route section.
    pub routes: Vec<cmp::CmpRoute>,
    /// Spawn locations (police, hospital, fire) from the location section.
    pub locations: cmp::CmpLocations,
}

impl Gta1Map {
    pub fn header(&self) -> &cmp::CmpHeader {
        &self.cmp.header
    }

    /// Number of map objects (non-car entries in object_pos).
    pub fn object_count(&self) -> usize {
        self.objects.iter().filter(|o| !o.is_car()).count()
    }

    /// Number of parked cars (remap >= 128 in object_pos).
    pub fn car_count(&self) -> usize {
        self.objects.iter().filter(|o| o.is_car()).count()
    }
}

/// Whether `data` is a strictly valid GTA1 `.CMP` file.
pub fn is_cmp(data: &[u8]) -> bool {
    cmp::is_cmp(data)
}

/// Parse a GTA1 `.CMP` file.
pub fn parse(data: &[u8]) -> Result<Gta1Map, String> {
    let cmp = cmp::parse(data)?;
    let nav_sectors = cmp.nav_sectors(data)?;
    let objects = cmp.objects(data)?;
    let routes = cmp.routes(data)?;
    let locations = cmp.locations(data)?;
    Ok(Gta1Map {
        cmp,
        nav_sectors,
        objects,
        routes,
        locations,
    })
}

/// Convert a parsed map into the viewer's synthetic GTA2 map.
pub fn convert(map: &Gta1Map) -> Result<GmpMap, String> {
    convert::convert(&map.cmp, &map.nav_sectors)
}

/// Synthetic container inventory for the map-info panel.
pub fn inventory(map: &Gta1Map, file_len: usize) -> GmpInventory {
    let sections = &map.cmp.sections;
    let header = &map.cmp.header;
    let chunks = [
        (*b"BASE", &sections.base),
        (*b"COLU", &sections.column),
        (*b"BLOC", &sections.block),
        (*b"OBJP", &sections.object_pos),
        (*b"ROUT", &sections.route),
        (*b"LOCA", &sections.location),
        (*b"NAVD", &sections.nav_data),
    ]
    .into_iter()
    .map(|(chunk_type, range)| chunk(chunk_type, range))
    .collect();

    GmpInventory {
        file_type: *b"CMP1",
        version_code: header.version as u16,
        chunks,
        file_len,
    }
}

fn chunk(chunk_type: [u8; 4], range: &Range<usize>) -> ChunkInfo {
    ChunkInfo {
        chunk_type,
        size: u32::try_from(range.len()).unwrap_or(u32::MAX),
        offset: range.start,
        payload_offset: range.start,
    }
}
