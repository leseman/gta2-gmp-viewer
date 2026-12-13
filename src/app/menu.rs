//! Menu bar and native macOS menu dispatch.

use super::*;

impl App {
    #[cfg(not(target_os = "macos"))]
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.heading("GTA2 GMP Viewer");
            ui.separator();

            ui.menu_button("File", |ui| self.file_menu(ui));

            let bounds = self
                .rendered_mesh
                .bounds
                .or_else(|| self.loaded.as_ref().and_then(|loaded| loaded.mesh.bounds));
            let has_map = self.loaded.is_some();
            ui.menu_button("Edit", |ui| self.edit_menu(ui));

            ui.menu_button("View", |ui| {
                if ui
                    .add_enabled(has_map, egui::Button::new("Zoom in"))
                    .clicked()
                {
                    self.camera.zoom_in();
                    ui.close();
                }
                if ui
                    .add_enabled(has_map, egui::Button::new("Zoom out"))
                    .clicked()
                {
                    self.camera.zoom_out();
                    ui.close();
                }
                if ui.add_enabled(has_map, egui::Button::new("Fit")).clicked() {
                    self.camera.fit(bounds);
                    ui.close();
                }
                if ui
                    .add_enabled(has_map, egui::Button::new("Reset"))
                    .clicked()
                {
                    self.camera.reset();
                    self.camera.fit(bounds);
                    ui.close();
                }
                ui.separator();
                if ui
                    .checkbox(&mut self.animations_enabled, "Animations (ANIM)")
                    .changed()
                {
                    self.reset_animation_playback();
                }
                ui.separator();
                ui.menu_button("Zones", |ui| {
                    let is_gta1 = self
                        .loaded
                        .as_ref()
                        .is_some_and(|loaded| loaded.gta1.is_some());
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            for zone_type in crate::zones::ZONE_TYPES {
                                if !crate::zones::zone_type_applicable(zone_type.id, is_gta1) {
                                    continue;
                                }
                                let id = usize::from(zone_type.id);
                                ui.checkbox(&mut self.zones_enabled[id], zone_type.label);
                            }
                        });
                });

                // GTA1 markers: only shown when a GTA1 CMP map is loaded.
                let is_gta1 = self
                    .loaded
                    .as_ref()
                    .is_some_and(|loaded| loaded.gta1.is_some());
                if is_gta1 {
                    ui.menu_button("Markers", |ui| {
                        for (index, kind) in crate::render3d::MarkerKind::ALL.iter().enumerate() {
                            ui.checkbox(&mut self.markers_enabled[index], kind.label());
                        }
                        ui.separator();
                        ui.checkbox(&mut self.routes_enabled, "Routes");
                    });
                }
            });

            ui.menu_button("Map", |ui| {
                ui.menu_button("Render", |ui| {
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::Wireframe,
                        RenderMode::Wireframe.label(),
                    );
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::Solid,
                        RenderMode::Solid.label(),
                    );
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::Tiles,
                        RenderMode::Tiles.label(),
                    );
                    ui.radio_value(
                        &mut self.render_mode,
                        RenderMode::TopDown,
                        RenderMode::TopDown.label(),
                    );
                });
                ui.separator();
                if ui
                    .add_enabled(has_map, egui::Button::new("Show map info"))
                    .clicked()
                {
                    self.show_map_info = true;
                    ui.close();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Controls").clicked() {
                    self.show_controls = true;
                    ui.close();
                }
            });
        });
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Open map…").clicked() {
            self.browse_for_file();
            ui.close();
        }
        if ui.button("Open Style…").clicked() {
            self.browse_for_style();
            ui.close();
        }
        ui.menu_button("Open recent map", |ui| {
            if self.recent_paths.is_empty() {
                ui.add_enabled(false, egui::Button::new("No recent maps"));
            }
            let recent = self.recent_paths.clone();
            for (index, path) in recent.iter().take(crate::recent::RECENT_LIMIT).enumerate() {
                let label = recent_label(path, index);
                if ui
                    .button(label)
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    self.load_path(path.clone());
                    ui.close();
                }
            }
            if !recent.is_empty() {
                ui.separator();
                if ui.button("Clear recent maps").clicked() {
                    self.clear_recent();
                    ui.close();
                }
            }
        });
        ui.menu_button("Open recent style", |ui| {
            if self.recent_style_paths.is_empty() {
                ui.add_enabled(false, egui::Button::new("No recent styles"));
            }
            let recent = self.recent_style_paths.clone();
            for (index, path) in recent.iter().take(crate::recent::RECENT_LIMIT).enumerate() {
                let label = recent_label(path, index);
                if ui
                    .button(label)
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    self.load_style_path(path.clone());
                    ui.close();
                }
            }
            if !recent.is_empty() {
                ui.separator();
                if ui.button("Clear recent styles").clicked() {
                    self.clear_recent_styles();
                    ui.close();
                }
            }
        });
        ui.separator();
        ui.menu_button("Export", |ui| self.export_menu(ui));
        ui.separator();
        if ui
            .add_enabled(self.loaded.is_some(), egui::Button::new("Close map"))
            .clicked()
        {
            self.close_map();
            ui.close();
        }
        if ui
            .add_enabled(self.loaded.is_some(), egui::Button::new("Reload map"))
            .clicked()
        {
            self.reload();
            ui.close();
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn export_menu(&mut self, ui: &mut egui::Ui) {
        for format in [
            crate::mesh_export::ExportFormat::Obj,
            crate::mesh_export::ExportFormat::Gltf,
        ] {
            if ui
                .add_enabled(self.loaded.is_some(), egui::Button::new(format.label()))
                .clicked()
            {
                self.export_mesh(format);
                ui.close();
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn edit_menu(&mut self, ui: &mut egui::Ui) {
        let has_map = self.loaded.is_some();
        if ui.button("Go to").clicked() {
            self.open_go_to();
            ui.close();
        }
        if ui
            .add_enabled(has_map, egui::Button::new("Map dimensions"))
            .clicked()
        {
            self.show_map_dimensions = true;
            ui.close();
        }
        ui.separator();
        let can_move = has_map && self.selected_cell.is_some();
        ui.add_enabled_ui(can_move, |ui| {
            ui.menu_button("Move selection", |ui| {
                self.move_selection_menu(ui, can_move);
            });
        });
    }

    /// The **Move selection** submenu: one entry per direction, each showing
    /// its keyboard shortcut on the right.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn move_selection_menu(&mut self, ui: &mut egui::Ui, can_move: bool) {
        for direction in SelectionDirection::ALL {
            let button = egui::Button::new(direction.label()).shortcut_text(direction.shortcut());
            if ui.add_enabled(can_move, button).clicked() {
                self.move_selection(direction);
                ui.close();
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn handle_native_menu(&mut self) {
        let Some(menu) = &self.native_menu else {
            return;
        };
        menu.set_map_loaded(self.loaded.is_some());
        menu.set_selection_active(self.loaded.is_some() && self.selected_cell.is_some());
        menu.set_recent(&self.recent_paths);
        menu.set_recent_styles(&self.recent_style_paths);
        menu.set_render_mode(self.render_mode);
        menu.set_animations(self.animations_enabled);
        menu.set_zones(&self.zones_enabled);
        let is_gta1 = self
            .loaded
            .as_ref()
            .is_some_and(|loaded| loaded.gta1.is_some());
        menu.set_zone_types_applicable(is_gta1);
        menu.set_markers(&self.markers_enabled);
        menu.set_routes(self.routes_enabled);
        menu.set_markers_applicable(is_gta1);
        let actions = menu.drain_actions();
        for action in actions {
            match action {
                crate::native_menu::NativeMenuAction::OpenMap => self.browse_for_file(),
                crate::native_menu::NativeMenuAction::OpenStyle => self.browse_for_style(),
                crate::native_menu::NativeMenuAction::OpenRecent(index) => {
                    if let Some(path) = self.recent_paths.get(index).cloned() {
                        self.load_path(path);
                    }
                }
                crate::native_menu::NativeMenuAction::ClearRecent => self.clear_recent(),
                crate::native_menu::NativeMenuAction::OpenRecentStyle(index) => {
                    if let Some(path) = self.recent_style_paths.get(index).cloned() {
                        self.load_style_path(path);
                    }
                }
                crate::native_menu::NativeMenuAction::ClearRecentStyles => {
                    self.clear_recent_styles();
                }
                crate::native_menu::NativeMenuAction::GoTo => self.open_go_to(),
                crate::native_menu::NativeMenuAction::ExportObj => {
                    self.export_mesh(crate::mesh_export::ExportFormat::Obj);
                }
                crate::native_menu::NativeMenuAction::ExportGltf => {
                    self.export_mesh(crate::mesh_export::ExportFormat::Gltf);
                }
                crate::native_menu::NativeMenuAction::CloseMap => self.close_map(),
                crate::native_menu::NativeMenuAction::ReloadMap => self.reload(),
                crate::native_menu::NativeMenuAction::ZoomIn => self.camera.zoom_in(),
                crate::native_menu::NativeMenuAction::ZoomOut => self.camera.zoom_out(),
                crate::native_menu::NativeMenuAction::Fit => {
                    let bounds = self
                        .rendered_mesh
                        .bounds
                        .or_else(|| self.loaded.as_ref().and_then(|loaded| loaded.mesh.bounds));
                    self.camera.fit(bounds);
                }
                crate::native_menu::NativeMenuAction::Reset => {
                    let bounds = self
                        .rendered_mesh
                        .bounds
                        .or_else(|| self.loaded.as_ref().and_then(|loaded| loaded.mesh.bounds));
                    self.camera.reset();
                    self.camera.fit(bounds);
                }
                crate::native_menu::NativeMenuAction::RenderWireframe => {
                    self.render_mode = RenderMode::Wireframe;
                }
                crate::native_menu::NativeMenuAction::RenderSolid => {
                    self.render_mode = RenderMode::Solid;
                }
                crate::native_menu::NativeMenuAction::RenderTiles => {
                    self.render_mode = RenderMode::Tiles;
                }
                crate::native_menu::NativeMenuAction::RenderTopDown => {
                    self.render_mode = RenderMode::TopDown;
                }
                crate::native_menu::NativeMenuAction::ToggleAnimations => {
                    self.animations_enabled = !self.animations_enabled;
                    self.reset_animation_playback();
                }
                crate::native_menu::NativeMenuAction::ToggleZone(zone_type) => {
                    if let Some(enabled) = self.zones_enabled.get_mut(usize::from(zone_type)) {
                        *enabled = !*enabled;
                    }
                }
                crate::native_menu::NativeMenuAction::ToggleMarker(index) => {
                    if let Some(enabled) = self.markers_enabled.get_mut(index) {
                        *enabled = !*enabled;
                    }
                }
                crate::native_menu::NativeMenuAction::ToggleRoutes => {
                    self.routes_enabled = !self.routes_enabled;
                }
                crate::native_menu::NativeMenuAction::ShowMapInfo => self.show_map_info = true,
                crate::native_menu::NativeMenuAction::MapDimensions => {
                    self.show_map_dimensions = true
                }
                crate::native_menu::NativeMenuAction::MoveSelection(direction) => {
                    self.move_selection(direction);
                }
                crate::native_menu::NativeMenuAction::Controls => self.show_controls = true,
            }
        }
    }
}
