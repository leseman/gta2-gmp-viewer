//! Selected-cell inspection.

use super::*;

fn block_id_at(map: &GmpMap, cell: [i32; 3]) -> Option<u16> {
    let [x, y, z] = cell;
    if !(0..256).contains(&x) || !(0..256).contains(&y) || !(0..8).contains(&z) {
        return None;
    }
    let column = map.columns[(y as usize) * 256 + x as usize].as_ref()?;
    let slot = z - i32::from(column.offset);
    if slot < 0 {
        return None;
    }
    column.block_ids.get(slot as usize).copied()
}

pub(super) fn render_cell_inspection_placeholder(ui: &mut egui::Ui) {
    stat_row(ui, "X pos", "—");
    stat_row(ui, "Y pos", "—");
    stat_row(ui, "Z pos", "—");
    stat_row(ui, "Slope type", "—");
}

/// Directions encoded in one arrow nibble, in display order.
pub(super) fn arrow_direction_label(arrows: u8) -> String {
    let mut directions = Vec::new();
    if arrows & 0x01 != 0 {
        directions.push("left");
    }
    if arrows & 0x02 != 0 {
        directions.push("right");
    }
    if arrows & 0x04 != 0 {
        directions.push("up");
    }
    if arrows & 0x08 != 0 {
        directions.push("down");
    }
    if directions.is_empty() {
        "none".to_string()
    } else {
        directions.join(", ")
    }
}

#[cfg(test)]
pub(super) fn render_cell_inspection(ui: &mut egui::Ui, map: &GmpMap, cell: [i32; 3]) {
    render_cell_inspection_with_style(ui, map, cell, None);
}

pub(super) fn render_cell_inspection_with_style(
    ui: &mut egui::Ui,
    map: &GmpMap,
    cell: [i32; 3],
    style_texture: Option<egui::TextureId>,
) {
    let [x, y, z] = cell;
    stat_row(ui, "X pos", x.to_string());
    stat_row(ui, "Y pos", y.to_string());
    stat_row(ui, "Z pos", z.to_string());
    let Some(block_id) = block_id_at(map, cell) else {
        ui.small("No block at this cell.");
        return;
    };
    if block_id == 0 {
        ui.small("Explicit air slot.");
        return;
    }
    stat_row(ui, "Block id", block_id.to_string());
    let Some(block) = map.blocks.get(usize::from(block_id)) else {
        ui.colored_label(egui::Color32::LIGHT_RED, "Unresolved block id.");
        return;
    };

    stat_row(ui, "Slope type", block.slope_type.to_string());
    stat_row(ui, "Slope index", (block.slope_type >> 2).to_string());
    stat_row(ui, "Slope kind", slope_kind_name(block.slope_type));
    stat_row(ui, "Ground type", (block.slope_type & 3).to_string());
    if block.block_type() == gta2_rs::map::BlockType::Road {
        stat_row(
            ui,
            "Green arrows",
            arrow_direction_label(block.arrows & 0x0F),
        );
        stat_row(ui, "Red arrows", arrow_direction_label(block.arrows >> 4));
    }
    stat_row(ui, "Arrows raw", format!("0x{:02X}", block.arrows));
    stat_row(
        ui,
        "Left tile",
        gta2_rs::map::face_tile(block.left).to_string(),
    );
    stat_row(
        ui,
        "Right tile",
        gta2_rs::map::face_tile(block.right).to_string(),
    );
    stat_row(
        ui,
        "Top tile",
        gta2_rs::map::face_tile(block.top).to_string(),
    );
    stat_row(
        ui,
        "Bottom tile",
        gta2_rs::map::face_tile(block.bottom).to_string(),
    );
    stat_row(
        ui,
        "Lid tile",
        gta2_rs::map::face_tile(block.lid).to_string(),
    );
    stat_row(ui, "Left raw", format!("0x{:04X}", block.left));
    stat_row(ui, "Right raw", format!("0x{:04X}", block.right));
    stat_row(ui, "Top raw", format!("0x{:04X}", block.top));
    stat_row(ui, "Bottom raw", format!("0x{:04X}", block.bottom));
    stat_row(ui, "Lid raw", format!("0x{:04X}", block.lid));

    render_block_net(ui, *block, style_texture);
}

/// Draw an unfolded cube net of the block's five tiles.
///
/// ```text
///     Top
/// Left Lid Right
///     Bottom
/// ```
fn render_block_net(
    ui: &mut egui::Ui,
    block: gta2_rs::map::BlockInfo,
    style_texture: Option<egui::TextureId>,
) {
    const CELL: f32 = 48.0;
    const SPACING: f32 = 6.0;
    const EXTENT: f32 = CELL * 3.0 + SPACING * 2.0;

    ui.add_space(8.0);
    ui.small("Unfolded block");

    let (rect, _) = ui.allocate_exact_size(egui::vec2(EXTENT, EXTENT), egui::Sense::hover());
    let origin = rect.left_top();
    let cell_rect = |column: f32, row: f32| {
        egui::Rect::from_min_size(
            origin + egui::vec2(column * (CELL + SPACING), row * (CELL + SPACING)),
            egui::vec2(CELL, CELL),
        )
    };

    render_tile_box(ui, cell_rect(1.0, 0.0), "Top", block.top, style_texture);
    render_tile_box(ui, cell_rect(0.0, 1.0), "Left", block.left, style_texture);
    render_tile_box(ui, cell_rect(1.0, 1.0), "Lid", block.lid, style_texture);
    render_tile_box(ui, cell_rect(2.0, 1.0), "Right", block.right, style_texture);
    render_tile_box(
        ui,
        cell_rect(1.0, 2.0),
        "Bottom",
        block.bottom,
        style_texture,
    );
}

fn render_tile_box(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    label: &str,
    raw_face: u16,
    style_texture: Option<egui::TextureId>,
) {
    let tile_id = gta2_rs::map::face_tile(raw_face);
    let painter = ui.painter_at(rect);
    let frame_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(75, 82, 96));

    painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(28, 32, 40));

    let inner = rect.shrink(3.0);
    let rendered_tile = tile_id != 0 && tile_id < crate::mesh::TILE_COUNT;
    if !rendered_tile {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "—",
            egui::FontId::proportional(13.0),
            egui::Color32::from_rgb(110, 118, 132),
        );
    } else if let Some(texture_id) = style_texture {
        let uv_min = crate::render3d::atlas_uv(tile_id, 0.0, 0.0);
        let uv_max = crate::render3d::atlas_uv(tile_id, 1.0, 1.0);
        let uv = egui::Rect::from_min_max(uv_min, uv_max);
        let image = egui::Image::new((texture_id, inner.size()))
            .uv(uv)
            .fit_to_exact_size(inner.size());
        ui.put(inner, image);
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            tile_id.to_string(),
            egui::FontId::proportional(13.0),
            egui::Color32::from_rgb(175, 185, 200),
        );
    }

    painter.rect_stroke(rect, 2.0, frame_stroke, egui::StrokeKind::Inside);

    let response = ui.interact(
        rect,
        ui.scope_id().with(("unfolded-block", label)),
        egui::Sense::hover(),
    );
    let hover = if rendered_tile {
        format!("{label} — tile {tile_id}")
    } else {
        format!("{label} — no rendered tile")
    };
    response.on_hover_text(hover);
}

pub fn slope_kind_name(slope_type: u8) -> &'static str {
    match slope_type >> 2 {
        0 => "ordinary",
        1..=8 => "half-height gradient",
        9..=40 => "eighth-height gradient",
        41..=44 => "full-height gradient",
        45..=48 => "diagonal wall",
        49..=52 => "triangular diagonal",
        53..=61 => "partial block",
        62 => "reserved",
        _ => "slope in block above",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_direction_label_lists_left_right_up_down() {
        assert_eq!(arrow_direction_label(0), "none");
        assert_eq!(arrow_direction_label(0x01), "left");
        assert_eq!(arrow_direction_label(0x02), "right");
        assert_eq!(arrow_direction_label(0x04), "up");
        assert_eq!(arrow_direction_label(0x08), "down");
        assert_eq!(arrow_direction_label(0x0F), "left, right, up, down");
        assert_eq!(arrow_direction_label(0x05), "left, up");
        assert_eq!(arrow_direction_label(0x0A), "right, down");
    }

    #[test]
    fn unfolded_net_places_each_face_tile_in_the_right_box() {
        let block = gta2_rs::map::BlockInfo {
            left: 11,
            right: 22,
            top: 33,
            bottom: 44,
            lid: 54,
            arrows: 0,
            slope_type: 0,
        };
        let ctx = egui::Context::default();
        let texture_id = egui::TextureId::User(1);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_block_net(ui, block, Some(texture_id));
        });
        output.textures_delta.clear();

        fn collect_brushes(shape: &egui::Shape, brushes: &mut Vec<egui::epaint::Brush>) {
            match shape {
                egui::Shape::Rect(rect) => {
                    if let Some(brush) = &rect.brush {
                        brushes.push(**brush);
                    }
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect_brushes(shape, brushes);
                    }
                }
                _ => {}
            }
        }

        let mut brushes = Vec::new();
        for clipped in &output.shapes {
            collect_brushes(&clipped.shape, &mut brushes);
        }
        let images: Vec<_> = brushes
            .into_iter()
            .filter(|brush| brush.fill_texture_id == texture_id)
            .collect();
        assert_eq!(images.len(), 5, "one image per face");

        let expected_faces = [block.top, block.left, block.lid, block.right, block.bottom];
        for (image, raw_face) in images.iter().zip(expected_faces) {
            let tile_id = gta2_rs::map::face_tile(raw_face);
            let uv_min = crate::render3d::atlas_uv(tile_id, 0.0, 0.0);
            let uv_max = crate::render3d::atlas_uv(tile_id, 1.0, 1.0);

            assert!((image.uv.min.x - uv_min.x).abs() < 1e-6);
            assert!((image.uv.min.y - uv_min.y).abs() < 1e-6);
            assert!((image.uv.max.x - uv_max.x).abs() < 1e-6);
            assert!((image.uv.max.y - uv_max.y).abs() < 1e-6);
        }
    }
}
