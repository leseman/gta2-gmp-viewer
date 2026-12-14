//! Map info window content.

use super::*;

pub(super) fn render_mesh_stats(ui: &mut egui::Ui, mesh: &Mesh3D) {
    ui.heading("Rendered mesh");
    let stats = mesh.stats();
    stat_row(ui, "Triangles", stats.triangles.to_string());
    stat_row(ui, "Vertices", stats.vertices.to_string());
    stat_row(ui, "Edges", stats.edges.to_string());
    stat_row(ui, "Cells", stats.cells.to_string());
    stat_row(ui, "Emitted cells", stats.blocks.to_string());
    stat_row(ui, "Unresolved cells", mesh.skipped_cells.to_string());
}

pub(super) fn render_extra_metadata(ui: &mut egui::Ui, loaded: &LoadedMap) {
    if let Some(gta1) = &loaded.gta1 {
        let header = &gta1.header();
        let nav_sectors = &gta1.nav_sectors;

        ui.heading("GTA1 map data");
        stat_row(ui, "Style", format!("style{:03}", header.style));
        stat_row(ui, "Sample", header.sample.to_string());
        stat_row(ui, "Block count", gta1.cmp.header.block_count().to_string());
        stat_row(
            ui,
            "Object positions",
            gta1.cmp.header.object_count().to_string(),
        );
        stat_row(ui, "Routes", gta1.cmp.header.route_size.to_string());
        stat_row(ui, "Nav sectors", nav_sectors.len().to_string());

        ui.add_space(12.0);
        ui.heading("Nav areas (NAVD)");
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .id_salt("gta1-nav")
            .show(ui, |ui| {
                if nav_sectors.is_empty() {
                    ui.small("No nav sectors.");
                } else {
                    for sector in nav_sectors {
                        if sector.name.is_empty()
                            || (sector.x == 0 && sector.y == 0 && sector.w == 0 && sector.h == 0)
                        {
                            continue;
                        }
                        let details = format!(
                            "x{} y{} · {}×{} · sample {}",
                            sector.x, sector.y, sector.w, sector.h, sector.sam
                        );
                        stat_row(ui, &sector.name, details);
                    }
                }
            });
    } else {
        ui.heading("Zone inventory");
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .id_salt("zones")
            .show(ui, |ui| {
                if loaded.map.zones.is_empty() {
                    ui.small("No zones.");
                }
                for zone in &loaded.map.zones {
                    let name = if zone.name.is_empty() {
                        "(unnamed)".to_string()
                    } else {
                        zone.name.clone()
                    };
                    let details = format!(
                        "type {} · x{} y{} · {}×{}",
                        zone.zone_type, zone.x, zone.y, zone.w, zone.h
                    );
                    stat_row(ui, &name, details);
                }
            });

        ui.add_space(12.0);
        ui.heading("Tile animations");
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .id_salt("animations")
            .show(ui, |ui| {
                if loaded.map.tile_animations.is_empty() {
                    ui.small("No tile animations.");
                }
                for (index, animation) in loaded.map.tile_animations.iter().enumerate() {
                    let details = format!(
                        "base {} · rate {} · repeat {} · {} frame(s)",
                        animation.base,
                        animation.frame_rate,
                        animation.repeat,
                        animation.tiles.len()
                    );
                    stat_row(ui, &format!("Animation {index}"), details);
                }
            });

        ui.add_space(12.0);
        ui.heading("Map objects (MOBJ)");
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .id_salt("map-objects")
            .show(ui, |ui| {
                if loaded.map.map_objects.is_empty() {
                    ui.small("No map objects.");
                }
                for (index, object) in loaded.map.map_objects.iter().enumerate() {
                    let details = format!(
                        "type {} · x{:.3} y{:.3} · rotation {:.1}°",
                        object.object_type, object.x, object.y, object.rotation
                    );
                    stat_row(ui, &format!("Object {index}"), details);
                }
            });

        ui.add_space(12.0);
        ui.heading("Static lights (LGHT)");
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .id_salt("lights")
            .show(ui, |ui| {
                if loaded.map.lights.is_empty() {
                    ui.small("No static lights.");
                }
                for (index, light) in loaded.map.lights.iter().enumerate() {
                    let [r, g, b] = light.color;
                    let details = format!(
                        "RGB {r:.3} {g:.3} {b:.3} · pos {:.3},{:.3},{:.3} · radius {:.3} · intensity {:.3}",
                        light.x, light.y, light.z, light.radius, light.intensity
                    );
                    stat_row(ui, &format!("Light {index}"), details);
                    stat_row(
                        ui,
                        "Timing",
                        format!(
                            "jitter {} · on {} · off {}",
                            light.jitter, light.on_time, light.off_time
                        ),
                    );
                }
            });

        ui.add_space(12.0);
        ui.heading("Route finding (RGEN)");
        if let Some(rgen) = &loaded.rgen {
            stat_row(ui, "Junctions", rgen.junction_count.to_string());
            stat_row(
                ui,
                "Horizontal segments",
                rgen.horizontal_segment_count.to_string(),
            );
            stat_row(
                ui,
                "Vertical segments",
                rgen.vertical_segment_count.to_string(),
            );
            if let Some(junction) = rgen.junctions.first() {
                stat_row(
                    ui,
                    "First junction",
                    format!(
                        "n{} s{} e{} w{} · ({}, {})–({}, {})",
                        junction.north.junction_id,
                        junction.south.junction_id,
                        junction.east.junction_id,
                        junction.west.junction_id,
                        junction.min_x,
                        junction.min_y,
                        junction.max_x,
                        junction.max_y
                    ),
                );
            }
        } else {
            ui.small("No RGEN chunk.");
        }

        ui.add_space(12.0);
        ui.heading("PlayStation tile mapping (PSXM)");
        if let Some(psxm) = &loaded.psxm {
            let nonzero = psxm.mappings.iter().filter(|m| m.psx_tile != 0).count();
            let max_tile = psxm.mappings.iter().map(|m| m.psx_tile).max().unwrap_or(0);
            let reserved = psxm.mappings.iter().filter(|m| m.reserved != 0).count();
            stat_row(ui, "Entries", psxm.mappings.len().to_string());
            stat_row(ui, "Nonzero PSX tiles", nonzero.to_string());
            stat_row(ui, "Maximum PSX tile", max_tile.to_string());
            stat_row(ui, "Reserved nonzero", reserved.to_string());
        } else {
            ui.small("No PSXM chunk.");
        }
    }
}

pub(super) fn render_map_info(
    ui: &mut egui::Ui,
    loaded: Option<&LoadedMap>,
    rendered_mesh: &Mesh3D,
) {
    let Some(loaded) = loaded else {
        ui.label("No map loaded.");
        ui.small("Open a PC GBMP, PlayStation CMAP GMP, or GTA1 CMP file.");
        ui.small(
            "CMAP/DMAP maps are read through GTA2-RE; GTA1 CMP uses the shared mesh pipeline.",
        );
        return;
    };

    ui.heading("Container");
    let playstation = loaded.inventory.file_type == *b"CMAP";
    let gta1 = loaded.gta1.is_some();
    stat_row(ui, "File", file_name(&loaded.path));
    stat_row(ui, "Path", loaded.path.display().to_string());
    stat_row(
        ui,
        "Format",
        if playstation {
            "PlayStation 1 GMP".to_string()
        } else if gta1 {
            "GTA1 CMP".to_string()
        } else {
            "PC GBMP".to_string()
        },
    );
    stat_row(
        ui,
        "Version",
        if playstation {
            "not present".to_string()
        } else {
            loaded.inventory.version_code.to_string()
        },
    );
    stat_row(
        ui,
        "File size",
        format!("{} bytes", loaded.inventory.file_len),
    );
    stat_row(
        ui,
        "Compression",
        if gta1 {
            "CMP base/column/block".to_string()
        } else if loaded.inventory.has_dmap() {
            "DMAP (preferred)".to_string()
        } else if loaded.inventory.has_cmap() && playstation {
            "CMAP (PlayStation layout)".to_string()
        } else if loaded.inventory.has_cmap() {
            "CMAP (legacy)".to_string()
        } else {
            "neither CMAP nor DMAP".to_string()
        },
    );
    stat_row(ui, "Chunks", loaded.inventory.chunks.len().to_string());

    ui.add_space(12.0);
    ui.heading("Blocks");
    let summary = &loaded.summary;
    stat_row(ui, "Distinct blocks", summary.num_blocks.to_string());
    stat_row(
        ui,
        "Referenced blocks",
        summary.referenced_blocks.to_string(),
    );
    stat_row(ui, "Occupied cells", summary.occupied_cells.to_string());
    stat_row(ui, "Occupied columns", summary.occupied_columns.to_string());
    stat_row(
        ui,
        "Z range",
        match (summary.min_z, summary.max_z) {
            (Some(min), Some(max)) => format!("{min}…{max}"),
            _ => "empty".to_string(),
        },
    );
    stat_row(
        ui,
        "Drawn face words",
        format!(
            "L {}  R {}  N {}  S {}  lid {}",
            summary.nonzero_tile_face_words[0],
            summary.nonzero_tile_face_words[1],
            summary.nonzero_tile_face_words[2],
            summary.nonzero_tile_face_words[3],
            summary.nonzero_tile_face_words[4]
        ),
    );

    ui.add_space(12.0);
    render_mesh_stats(ui, rendered_mesh);

    ui.add_space(12.0);
    ui.heading("Other chunks");
    stat_row(ui, "Zones", summary.zones.to_string());
    stat_row(ui, "Map objects", summary.map_objects.to_string());
    stat_row(ui, "Lights", summary.lights.to_string());
    stat_row(ui, "Tile animations", summary.tile_animations.to_string());

    ui.add_space(12.0);
    render_extra_metadata(ui, loaded);

    ui.add_space(12.0);
    ui.heading("Slope indexes");
    egui::ScrollArea::vertical()
        .max_height(180.0)
        .id_salt("slopes")
        .show(ui, |ui| {
            if summary.slope_index_counts.is_empty() {
                ui.small("No referenced blocks.");
            }
            for (&slope, &count) in &summary.slope_index_counts {
                stat_row(ui, &format!("Slope {slope}"), count.to_string());
            }
        });

    ui.add_space(12.0);
    ui.heading("Chunk inventory");
    egui::ScrollArea::vertical()
        .max_height(240.0)
        .id_salt("chunks")
        .show(ui, |ui| {
            for chunk in &loaded.inventory.chunks {
                let label = format!(
                    "{}  {} byte(s)  @ {}",
                    chunk.name(),
                    chunk.size,
                    chunk.offset
                );
                ui.small(label);
            }
        });
}
