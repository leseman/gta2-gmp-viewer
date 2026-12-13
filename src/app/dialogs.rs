//! Dialogs for Go to, map dimensions, and controls.

use super::*;

impl App {
    pub(super) fn open_go_to(&mut self) {
        self.go_to_input = self.selected_cell.unwrap_or([0, 0, 0]);
        self.go_to_block_id = self
            .loaded
            .as_ref()
            .zip(self.selected_cell)
            .and_then(|(loaded, cell)| crate::render3d::cell_block_id(&loaded.map, cell))
            .unwrap_or(0);
        self.go_to_error = None;
        self.show_go_to = true;
    }

    pub(super) fn render_map_dimensions(&mut self, ui: &mut egui::Ui) {
        let mut filter = self.filter;
        let original = filter;

        ui.add(
            egui::Slider::new(&mut filter.x_min, 0..=255)
                .text("X min")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.x_max, 0..=255)
                .text("X max")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.y_min, 0..=255)
                .text("Y min")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.y_max, 0..=255)
                .text("Y max")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.z_min, 0..=7)
                .text("Z min")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut filter.z_max, 0..=7)
                .text("Z max")
                .clamping(egui::SliderClamping::Always),
        );

        if filter.x_min > filter.x_max {
            filter.x_min = filter.x_max;
        }
        if filter.y_min > filter.y_max {
            filter.y_min = filter.y_max;
        }
        if filter.z_min > filter.z_max {
            filter.z_min = filter.z_max;
        }

        ui.separator();
        if ui.button("Reset dimensions").clicked() {
            filter.reset();
        }

        if filter != original {
            self.filter = filter;
            self.selected_cell = None;
            self.selected_face = None;
            self.rendered_mesh_dirty = true;
            self.overview_dirty = true;
        }
    }

    pub(super) fn render_go_to_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.show_go_to {
            return;
        }

        let mut open = self.show_go_to;
        let mut submit = false;
        let mut submit_block = false;
        let mut cancel = false;
        egui::Window::new("Go to")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |dialog| {
                dialog.small("Select a cell. X/Y: 0–255; Z: 0–7.");
                dialog.add_space(4.0);
                dialog.horizontal(|ui| {
                    ui.label("X pos");
                    ui.add(egui::DragValue::new(&mut self.go_to_input[0]).range(0..=255));
                });
                dialog.horizontal(|ui| {
                    ui.label("Y pos");
                    ui.add(egui::DragValue::new(&mut self.go_to_input[1]).range(0..=255));
                });
                dialog.horizontal(|ui| {
                    ui.label("Z pos");
                    ui.add(egui::DragValue::new(&mut self.go_to_input[2]).range(0..=7));
                });
                dialog.add_space(8.0);
                dialog.horizontal(|ui| {
                    if ui.button("Go to").clicked() {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                dialog.separator();
                dialog.small("Or jump to the first cell using a block ID:");
                dialog.horizontal(|ui| {
                    ui.label("Block ID");
                    ui.add(egui::DragValue::new(&mut self.go_to_block_id).range(0..=u16::MAX));
                    if ui.button("Go to block").clicked() {
                        submit_block = true;
                    }
                });
                if let Some(error) = &self.go_to_error {
                    dialog.colored_label(egui::Color32::LIGHT_RED, error);
                }
            });

        if cancel {
            open = false;
        }
        if submit {
            let cell = self.go_to_input;
            self.select_cell(cell);
            open = false;
        }
        if submit_block {
            let block_id = self.go_to_block_id;
            if self.go_to_block(block_id) {
                open = false;
            }
        }
        self.show_go_to = open;
    }

    pub(super) fn render_map_dimensions_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.show_map_dimensions {
            return;
        }

        let mut open = self.show_map_dimensions;
        egui::Window::new("Map dimensions")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .show(ui.ctx(), |dialog| {
                dialog.small("Limit which cells are rendered. X/Y: 0–255; Z: 0–7.");
                dialog.add_space(4.0);
                self.render_map_dimensions(dialog);
            });
        self.show_map_dimensions = open;
    }

    pub(super) fn render_controls_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.show_controls {
            return;
        }

        let mut open = self.show_controls;
        egui::Window::new("Controls")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(ui.ctx(), |dialog| {
                dialog.heading("Map navigation");
                dialog.add_space(4.0);
                egui::Grid::new("controls-navigation")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(dialog, |grid| {
                        for (action, input) in [
                            ("Orbit", "Left-drag"),
                            ("Pan", "Right-drag or middle-drag"),
                            ("Zoom", "Scroll or pinch"),
                            ("Zoom in / out", "+ or -"),
                            ("Move", "Arrow keys (across map)"),
                            ("Fit map", "F or double-click"),
                            ("Reset view", "R"),
                            ("Select block", "Click a rendered block"),
                            ("Go to cell / block ID", "Edit → Go to"),
                            ("Move selection", "Edit → Move selection"),
                        ] {
                            grid.label(action);
                            grid.label(input);
                            grid.end_row();
                        }
                        // One row per direction: Left/Right are X, Forward/Backward
                        // are Y, Up/Down are the Z level.
                        for direction in SelectionDirection::ALL {
                            grid.label(format!("Selection {}", direction.label().to_lowercase()));
                            grid.label(direction.shortcut());
                            grid.end_row();
                        }
                    });
                dialog.add_space(8.0);
                dialog.heading("Rendering");
                dialog.add_space(4.0);
                egui::Grid::new("controls-rendering")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(dialog, |grid| {
                        for (action, input) in [
                            ("Render mode", "View → Render"),
                            ("Load style tiles", "File → Open Style…"),
                            ("Map details", "Map → Show map info"),
                        ] {
                            grid.label(action);
                            grid.label(input);
                            grid.end_row();
                        }
                    });
                dialog.add_space(8.0);
                dialog.small(
                    "Arrow keys, +/-, F and R apply while the 3D view is hovered or focused; \
                     Ctrl+arrow keys move the selection anywhere outside text fields.",
                );
            });
        self.show_controls = open;
    }
}
