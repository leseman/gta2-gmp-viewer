//! Reading a map file into the viewer's cached [`LoadedMap`].

use super::*;
use crate::inventory::{inspect_container, GmpInventory, MapSummary};

/// A successfully read and parsed GMP file.
pub struct LoadedMap {
    pub path: PathBuf,
    pub inventory: GmpInventory,
    pub summary: MapSummary,
    /// Original map retained for later accurate slope extraction.
    #[allow(dead_code)]
    pub map: GmpMap,
    /// Cached renderer-independent mesh; not rebuilt every egui frame.
    pub mesh: Mesh3D,
    /// `RGEN` routefinding metadata from PC GTA2 or PlayStation maps.
    pub rgen: Option<crate::ps1::Rgen>,
    /// `PSXM` PC-to-PlayStation tile mapping table.
    pub psxm: Option<crate::ps1::Psxm>,
    /// Raw GTA1 `.CMP` data retained for later metadata and style phases.
    pub gta1: Option<crate::gta1::Gta1Map>,
    /// Camera x/y used for GTA2 `flat`-face culling in `mesh`.
    pub(super) mesh_flat_camera: [f32; 2],
}

impl LoadedMap {
    pub(super) fn load(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        Self::from_bytes(path.to_path_buf(), &data)
    }

    pub(super) fn from_bytes(path: PathBuf, data: &[u8]) -> Result<Self, String> {
        let mut rgen = None;
        let mut psxm = None;
        let mut gta1 = None;
        let (inventory, map) = if data.len() >= 4 && &data[0..4] == b"GBMP" {
            let inventory = inspect_container(data)
                .map_err(|error| format!("could not inspect {}: {error}", path.display()))?;
            let map = gta2_rs::map::parse_gmp(data)
                .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
            if let Some(payload) = inventory_chunk_payload(data, &inventory, b"RGEN") {
                rgen = Some(crate::ps1::parse_rgen(payload).map_err(|error| {
                    format!("could not parse RGEN {}: {error}", path.display())
                })?);
            }
            if let Some(payload) = inventory_chunk_payload(data, &inventory, b"PSXM") {
                psxm = Some(crate::ps1::parse_psxm(payload).map_err(|error| {
                    format!("could not parse PSXM {}: {error}", path.display())
                })?);
            }
            (inventory, map)
        } else if crate::ps1::is_psx_gmp(data) {
            let details = crate::ps1::parse_psx_gmp_with_metadata(data)
                .map_err(|error| format!("could not parse PS1 {}: {error}", path.display()))?;
            let inventory = GmpInventory {
                file_type: *b"CMAP",
                version_code: 0,
                chunks: details.chunks,
                file_len: data.len(),
            };
            rgen = details.rgen;
            psxm = details.psxm;
            (inventory, details.map)
        } else if crate::gta1::is_cmp(data) {
            let parsed = crate::gta1::parse(data)
                .map_err(|error| format!("could not parse GTA1 CMP {}: {error}", path.display()))?;
            let map = crate::gta1::convert(&parsed).map_err(|error| {
                format!("could not convert GTA1 CMP {}: {error}", path.display())
            })?;
            let inventory = crate::gta1::inventory(&parsed, data.len());
            gta1 = Some(parsed);
            (inventory, map)
        } else {
            return Err(format!(
                "could not inspect {}: not a valid PC GBMP, PlayStation CMAP GMP, or GTA1 CMP file",
                path.display()
            ));
        };
        let summary = MapSummary::from_map(&map);
        let mesh = extract_mesh_with_projection(&map, Gta2Projection::default());

        Ok(Self {
            path,
            inventory,
            summary,
            map,
            mesh,
            rgen,
            psxm,
            gta1,
            mesh_flat_camera: [0.0, 0.0],
        })
    }
}

fn inventory_chunk_payload<'a>(
    data: &'a [u8],
    inventory: &GmpInventory,
    name: &[u8; 4],
) -> Option<&'a [u8]> {
    let chunk = inventory
        .chunks
        .iter()
        .find(|chunk| &chunk.chunk_type == name)?;
    let end = chunk.payload_offset.checked_add(chunk.size as usize)?;
    data.get(chunk.payload_offset..end)
}
