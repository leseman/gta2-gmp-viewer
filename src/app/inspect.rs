//! Selected-cell inspection.

use super::*;
use crate::mesh::FaceKind;

use crate::render3d::cell_block_id as block_id_at;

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
    let mut selected_face = None;
    render_cell_inspection_with_style(ui, map, cell, None, &mut selected_face);
}

/// The block at `cell`, if the cell holds a resolved, non-air block.
pub(super) fn block_at(map: &GmpMap, cell: [i32; 3]) -> Option<gta2_rs::map::BlockInfo> {
    let block_id = block_id_at(map, cell)?;
    if block_id == 0 {
        return None;
    }
    map.blocks.get(usize::from(block_id)).copied()
}

pub(super) fn render_cell_inspection_with_style(
    ui: &mut egui::Ui,
    map: &GmpMap,
    cell: [i32; 3],
    style_texture: Option<egui::TextureId>,
    selected_face: &mut Option<FaceKind>,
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
    stat_row(
        ui,
        "Ground type",
        format!(
            "{} ({})",
            block.slope_type & 3,
            ground_type_name(block.slope_type)
        ),
    );
    if block.block_type() == gta2_rs::map::BlockType::Road {
        stat_row(
            ui,
            "Green arrows",
            arrow_direction_label(block.arrows & 0x0F),
        );
        stat_row(ui, "Red arrows", arrow_direction_label(block.arrows >> 4));
    }
    render_block_net(ui, *block, style_texture, selected_face);
}

/// Draw an unfolded cube net of the block's five tiles. Each box is
/// clickable: clicking selects that face and shows the tile info below.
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
    selected_face: &mut Option<FaceKind>,
) {
    const CELL: f32 = 48.0;
    const SPACING: f32 = 6.0;
    const EXTENT: f32 = CELL * 3.0 + SPACING * 2.0;

    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(EXTENT, EXTENT), egui::Sense::hover());
    let origin = rect.left_top();
    let cell_rect = |column: f32, row: f32| {
        egui::Rect::from_min_size(
            origin + egui::vec2(column * (CELL + SPACING), row * (CELL + SPACING)),
            egui::vec2(CELL, CELL),
        )
    };

    render_tile_box(
        ui,
        cell_rect(1.0, 0.0),
        FaceKind::Top,
        block,
        style_texture,
        selected_face,
    );
    render_tile_box(
        ui,
        cell_rect(0.0, 1.0),
        FaceKind::Left,
        block,
        style_texture,
        selected_face,
    );
    render_tile_box(
        ui,
        cell_rect(1.0, 1.0),
        FaceKind::Lid,
        block,
        style_texture,
        selected_face,
    );
    render_tile_box(
        ui,
        cell_rect(2.0, 1.0),
        FaceKind::Right,
        block,
        style_texture,
        selected_face,
    );
    render_tile_box(
        ui,
        cell_rect(1.0, 2.0),
        FaceKind::Bottom,
        block,
        style_texture,
        selected_face,
    );
}

fn render_tile_box(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    face: FaceKind,
    block: gta2_rs::map::BlockInfo,
    style_texture: Option<egui::TextureId>,
    selected_face: &mut Option<FaceKind>,
) {
    let label = net_face_label(face);
    let raw_face = face_raw(block, face);
    let tile_id = gta2_rs::map::face_tile(raw_face);
    let painter = ui.painter_at(rect);
    let selected = *selected_face == Some(face);
    let frame_stroke = if selected {
        egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 225, 85))
    } else {
        egui::Stroke::new(1.0, egui::Color32::from_rgb(75, 82, 96))
    };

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
        egui::Sense::click(),
    );
    if response.clicked() {
        // Click again to deselect.
        *selected_face = if selected { None } else { Some(face) };
    }
    let hover = if rendered_tile {
        format!("{label} — tile {tile_id}")
    } else {
        format!("{label} — no rendered tile")
    };
    let hover = if selected {
        format!("{hover} (selected; click to deselect)")
    } else {
        hover
    };
    response.on_hover_text(hover);
}

/// Details of the tile on the currently selected cube-net face. Rendered in
/// its own collapsible "Selected tile" section of the left pane.
pub(super) fn render_selected_tile_info(
    ui: &mut egui::Ui,
    block: gta2_rs::map::BlockInfo,
    face: FaceKind,
    water_tiles: Option<&[u16]>,
) {
    let raw = face_raw(block, face);
    let tile_id = gta2_rs::map::face_tile(raw);
    let rendered_tile = tile_id != 0 && tile_id < crate::mesh::TILE_COUNT;

    stat_row(ui, "Face", net_face_label(face));
    stat_row(ui, "Tile id", tile_id.to_string());
    stat_row(ui, "Flipped", yes_no(gta2_rs::map::face_flip(raw)));
    stat_row(ui, "Rotation", gta2_rs::map::face_rotation(raw).to_string());
    stat_row(ui, "Wall", yes_no(gta2_rs::map::face_wall(raw)));
    stat_row(
        ui,
        "Bullet wall",
        yes_no(gta2_rs::map::face_bullet_wall(raw)),
    );
    stat_row(ui, "Flat", yes_no(gta2_rs::map::face_flat(raw)));
    if !rendered_tile {
        ui.small("No rendered tile on this face.");
    } else if let Some(water_tiles) = water_tiles {
        stat_row(ui, "Water tile", yes_no(water_tiles.contains(&tile_id)));
    }
}

fn net_face_label(face: FaceKind) -> &'static str {
    match face {
        FaceKind::Top => "Top",
        FaceKind::Left => "Left",
        FaceKind::Lid => "Lid",
        FaceKind::Right => "Right",
        FaceKind::Bottom => "Bottom",
        FaceKind::DiagonalLeft => "Diagonal left",
        FaceKind::DiagonalRight => "Diagonal right",
        FaceKind::DiagonalLid => "Diagonal lid",
    }
}

fn face_raw(block: gta2_rs::map::BlockInfo, face: FaceKind) -> u16 {
    match face {
        FaceKind::Left => block.left,
        FaceKind::Right => block.right,
        FaceKind::Top => block.top,
        FaceKind::Bottom => block.bottom,
        FaceKind::Lid => block.lid,
        // Diagonal faces are not part of the cube net.
        FaceKind::DiagonalLeft | FaceKind::DiagonalRight | FaceKind::DiagonalLid => 0,
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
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

/// Human-readable name of the ground surface in the slope byte's low bits.
pub fn ground_type_name(slope_type: u8) -> &'static str {
    match gta2_rs::map::BlockType::from_slope_byte(slope_type) {
        gta2_rs::map::BlockType::Air => "air",
        gta2_rs::map::BlockType::Road => "road",
        gta2_rs::map::BlockType::Pavement => "pavement",
        gta2_rs::map::BlockType::Field => "field",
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
    fn ground_type_names_match_the_low_two_slope_bits() {
        assert_eq!(ground_type_name(0), "air");
        assert_eq!(ground_type_name(1), "road");
        assert_eq!(ground_type_name(2), "pavement");
        assert_eq!(ground_type_name(3), "field");
        // Higher bits encode the slope; only the low two select the surface.
        assert_eq!(ground_type_name(0b1010_0010), "pavement");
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
        let mut selected_face = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_block_net(ui, block, Some(texture_id), &mut selected_face);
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

    #[test]
    fn clicking_a_net_tile_box_selects_then_deselects_the_face() {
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
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(48.0, 48.0));
        let center = rect.center();
        let mut selected = None;

        let run = |events: Vec<egui::Event>, selected: &mut Option<FaceKind>| {
            let mut raw = egui::RawInput::default();
            raw.events.push(egui::Event::PointerMoved(center));
            raw.events.extend(events);
            let mut output = ctx.run_ui(raw, |ui| {
                render_tile_box(ui, rect, FaceKind::Lid, block, None, selected);
            });
            output.textures_delta.clear();
        };
        fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }
        }

        // Hover frame first so the widget is registered for hit-testing.
        run(vec![], &mut selected);
        run(vec![pointer_button(center, true)], &mut selected);
        assert_eq!(selected, None, "press alone does not click");
        run(vec![pointer_button(center, false)], &mut selected);
        assert_eq!(selected, Some(FaceKind::Lid), "click selects the lid face");

        run(vec![pointer_button(center, true)], &mut selected);
        run(vec![pointer_button(center, false)], &mut selected);
        assert_eq!(selected, None, "clicking again deselects");
    }

    #[test]
    fn selected_tile_info_shows_face_tile_id_and_flags() {
        let block = gta2_rs::map::BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0x2000 | 54, // flipped (bit 13) lid, tile 54
            arrows: 0,
            slope_type: 0,
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_selected_tile_info(ui, block, FaceKind::Lid, Some(&[54]));
        });
        output.textures_delta.clear();

        let mut rendered = String::new();
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                rendered.push_str(text.galley.text());
                rendered.push('\n');
            }
        }
        for expected in ["Lid", "54", "yes", "Water tile"] {
            assert!(
                rendered.contains(expected),
                "missing {expected}: {rendered}"
            );
        }
    }
}
