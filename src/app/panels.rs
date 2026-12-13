//! Left inspection pane and the central map viewport.

use super::*;
use crate::render3d::{
    render_map_overview_full, render_map_overview_with_zones,
    render_mesh_with_mode_and_selection_and_style_remapped_and_zones, render_minimap, MapOverlays,
};

impl App {
    pub(super) fn map_panel(&mut self, ui: &mut egui::Ui) {
        if self.loaded.is_some() && self.overview_dirty {
            self.rebuild_overview();
        }

        egui::CollapsingHeader::new("Selected block")
            .default_open(true)
            .show(ui, |ui| {
                let style_texture = if self.loaded.is_some() && self.selected_cell.is_some() {
                    self.ensure_style_texture(ui.ctx())
                } else {
                    None
                };
                if let Some(loaded) = &self.loaded {
                    if let Some(cell) = self.selected_cell {
                        inspect::render_cell_inspection_with_style(
                            ui,
                            &loaded.map,
                            cell,
                            style_texture,
                            &mut self.selected_face,
                        );
                    } else {
                        inspect::render_cell_inspection_placeholder(ui);
                        ui.small("Click a rendered block in the map.");
                    }
                } else {
                    inspect::render_cell_inspection_placeholder(ui);
                    ui.small("Open a map, then click a rendered block.");
                }
            });

        // Always present; opens when a tile is selected and stays collapsed
        // otherwise. A different id per state re-opens it on a new selection.
        let selected_tile = self
            .loaded
            .as_ref()
            .zip(self.selected_cell)
            .and_then(|(loaded, cell)| inspect::block_at(&loaded.map, cell))
            .zip(self.selected_face);
        let water_tiles = self
            .style
            .as_ref()
            .map(|style| style.water_tiles.as_slice());
        let has_selected_tile = selected_tile.is_some();
        egui::CollapsingHeader::new("Selected tile")
            .id_salt(("selected-tile", has_selected_tile))
            .default_open(has_selected_tile)
            .show(ui, |ui| {
                if let Some((block, face)) = selected_tile {
                    inspect::render_selected_tile_info(ui, block, face, water_tiles);
                } else {
                    ui.small("Click a face in the block net to inspect its tile.");
                }
            });

        // Small top-down map for context; clicking selects a block.
        egui::CollapsingHeader::new("Minimap")
            .default_open(true)
            .show(ui, |ui| {
                let (response, picked) = render_minimap(ui, &self.overview, self.selected_cell);
                if response.clicked() {
                    self.selected_cell = picked;
                    self.selected_face = None;
                }
            });

        ui.add_space(8.0);
    }

    pub(super) fn ensure_style_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        if self.style_texture.is_none() {
            if let Some(style) = &self.style {
                self.style_texture = Some(crate::render3d::build_style_atlas(
                    ctx,
                    &style.tiles,
                    format!("style-atlas-{}", style.name),
                ));
            }
        }
        self.style_texture.as_ref().map(|texture| texture.id())
    }

    pub(super) fn viewport_title(&self) -> String {
        let map_name = if let Some(loaded) = &self.loaded {
            file_name(&loaded.path)
        } else if let Some(path) = &self.loaded_path {
            file_name(path)
        } else {
            return "No map loaded".to_string();
        };

        let mut title = format!("Map: {map_name}");
        if let Some(style) = &self.style {
            title.push_str(" | Style: ");
            title.push_str(&style.name);
        }
        title
    }

    pub(super) fn viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(self.viewport_title());
                if self.loaded.is_some() {
                    let bounds = self.rendered_mesh.bounds;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let reset = ui
                            .button("Reset")
                            .on_hover_text("Reset view and fit (R when viewport active)");
                        reset.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                reset.enabled(),
                                "Reset view",
                            )
                        });
                        if reset.clicked() {
                            self.camera.reset();
                            self.camera.fit(bounds);
                        }
                        let clear_selection = ui
                            .add_enabled(
                                self.selected_cell.is_some(),
                                egui::Button::new("Clear selection"),
                            )
                            .on_hover_text("Clear the selected block");
                        clear_selection.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                clear_selection.enabled(),
                                "Clear selection",
                            )
                        });
                        if clear_selection.clicked() {
                            self.selected_cell = None;
                            self.selected_face = None;
                        }
                        // Right-to-left layout: insert in reverse visual order.
                        let zoom_in = ui.button("+").on_hover_text("Zoom in (+ or =)");
                        zoom_in.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                zoom_in.enabled(),
                                "Zoom in",
                            )
                        });
                        if zoom_in.clicked() {
                            self.camera.zoom_in();
                        }
                        let zoom_out = ui.button("-").on_hover_text("Zoom out (-)");
                        zoom_out.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                zoom_out.enabled(),
                                "Zoom out",
                            )
                        });
                        if zoom_out.clicked() {
                            self.camera.zoom_out();
                        }
                    });
                }
            });
            if let Some(error) = &self.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            } else if let Some(error) = &self.style_error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            } else if let Some(status) = &self.status {
                ui.small(status);
            }
            ui.separator();

            if self.loaded.is_some() {
                if self.overview_dirty {
                    self.rebuild_overview();
                }
                let zones = if self.zones_enabled.iter().any(|enabled| *enabled) {
                    self.loaded
                        .as_ref()
                        .map(|loaded| zone_overlays(&loaded.map, &self.zones_enabled))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let (markers, routes) = self
                    .loaded
                    .as_ref()
                    .and_then(|loaded| loaded.gta1.as_ref())
                    .map(|gta1| {
                        (
                            marker_overlays(gta1, &self.markers_enabled),
                            route_overlays(gta1, self.routes_enabled),
                        )
                    })
                    .unwrap_or_default();
                if self.render_mode == RenderMode::TopDown {
                    let overlays = MapOverlays {
                        zones: &zones,
                        markers: &markers,
                        routes: &routes,
                    };
                    let (response, picked_cell) = if zones.is_empty()
                        && markers.is_empty()
                        && routes.is_empty()
                    {
                        render_map_overview_with_zones(
                            ui,
                            &self.overview,
                            self.selected_cell,
                            &zones,
                        )
                    } else {
                        render_map_overview_full(ui, &self.overview, self.selected_cell, &overlays)
                    };
                    if response.clicked() {
                        self.selected_cell = picked_cell;
                        self.selected_face = None;
                    }
                } else {
                    self.sync_mesh_with_camera();
                    if self.rendered_mesh_dirty {
                        self.rebuild_rendered_mesh();
                    }
                    let style_texture = self.ensure_style_texture(ui.ctx());
                    let animations_active = self.animations_active();
                    let animation_tiles = &self.animation_tiles;
                    let animation_remap = |tile_id: u16| animation_tiles.remap(tile_id);
                    let tile_remap: Option<&dyn Fn(u16) -> u16> = if animations_active {
                        Some(&animation_remap)
                    } else {
                        None
                    };
                    let map = self.loaded.as_ref().map(|loaded| &loaded.map);
                    let (response, picked_cell) =
                        render_mesh_with_mode_and_selection_and_style_remapped_and_zones(
                            ui,
                            &self.rendered_mesh,
                            &mut self.camera,
                            self.render_mode,
                            self.selected_cell,
                            style_texture,
                            tile_remap,
                            &zones,
                            map,
                        );
                    if response.clicked() {
                        self.selected_cell = picked_cell;
                        self.selected_face = None;
                    }
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    ui.label("Open a map file to inspect its map.");
                    ui.small("Drag a .GMP or .CMP map onto this window or use File → Open map…");
                });
            }
        });
    }
}
