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

pub(super) fn render_cell_inspection(ui: &mut egui::Ui, map: &GmpMap, cell: [i32; 3]) {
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
}
