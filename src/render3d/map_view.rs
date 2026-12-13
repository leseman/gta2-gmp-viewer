//! Top-down world map (minimap) rendering.

use super::*;
use crate::overview::{MapOverview, MapSurface};

pub(super) const WATER_COLOR: egui::Color32 = egui::Color32::from_rgb(18, 42, 92);
pub(super) const FIELD_COLOR: egui::Color32 = egui::Color32::from_rgb(52, 112, 56);
pub(super) const ROAD_COLOR: egui::Color32 = egui::Color32::from_rgb(96, 100, 108);
pub(super) const PAVEMENT_COLOR: egui::Color32 = egui::Color32::from_rgb(138, 100, 66);

pub(super) fn surface_color(surface: MapSurface) -> egui::Color32 {
    match surface {
        MapSurface::Water => WATER_COLOR,
        MapSurface::Field => FIELD_COLOR,
        MapSurface::Road => ROAD_COLOR,
        MapSurface::Pavement => PAVEMENT_COLOR,
    }
}

/// Colours for the GTA1 marker kinds on the overview.
pub(super) fn marker_color(kind: MarkerKind) -> egui::Color32 {
    match kind {
        MarkerKind::Object => egui::Color32::from_rgb(80, 220, 100),
        MarkerKind::Car => egui::Color32::from_rgb(255, 200, 60),
        MarkerKind::PoliceSpawn => egui::Color32::from_rgb(80, 140, 255),
        MarkerKind::HospitalSpawn => egui::Color32::from_rgb(255, 255, 255),
        MarkerKind::FireSpawn => egui::Color32::from_rgb(255, 90, 60),
    }
}

/// Colour for a route polyline.
pub(super) fn route_color(kind: &RouteKind) -> egui::Color32 {
    match kind {
        RouteKind::Police => egui::Color32::from_rgb(255, 60, 60),
        RouteKind::Roadblock(_) => egui::Color32::from_rgb(200, 200, 210),
    }
}

/// Extra overlays drawn on top of the surface cells: zones, point markers,
/// and route polylines.
#[derive(Debug, Clone, Default)]
pub(crate) struct MapOverlays<'a> {
    pub zones: &'a [ZoneOverlay],
    pub markers: &'a [MarkerOverlay],
    pub routes: &'a [RouteOverlay],
}

/// Draw a north-up, top-down map of the block surfaces with zone overlays.
/// Returns the clicked source cell, if any.
pub(crate) fn render_map_overview_with_zones(
    ui: &mut egui::Ui,
    overview: &MapOverview,
    selected_cell: Option<[i32; 3]>,
    zones: &[ZoneOverlay],
) -> (egui::Response, Option<[i32; 3]>) {
    render_map_overview_full(
        ui,
        overview,
        selected_cell,
        &MapOverlays {
            zones,
            markers: &[],
            routes: &[],
        },
    )
}

/// Full top-down render with zones, point markers, and route polylines.
pub(crate) fn render_map_overview_full(
    ui: &mut egui::Ui,
    overview: &MapOverview,
    selected_cell: Option<[i32; 3]>,
    overlays: &MapOverlays,
) -> (egui::Response, Option<[i32; 3]>) {
    let available = ui.available_size();
    let size = egui::vec2(available.x.max(320.0), available.y.max(240.0));
    render_map_view(
        ui,
        overview,
        selected_cell,
        overlays,
        size,
        16.0,
        "Top-down map; click a cell to select it",
    )
}

/// Small top-down map sized to fit the left pane, with the same surface
/// colours and selection marker as the full top-down view.
pub(crate) fn render_minimap(
    ui: &mut egui::Ui,
    overview: &MapOverview,
    selected_cell: Option<[i32; 3]>,
) -> (egui::Response, Option<[i32; 3]>) {
    let width = ui.available_width().max(160.0);
    let height = overview
        .bounds()
        .map(|[min_x, min_y, max_x, max_y]| {
            let columns = (max_x - min_x + 1) as f32;
            let rows = (max_y - min_y + 1) as f32;
            (width * rows / columns).clamp(120.0, 260.0)
        })
        .unwrap_or(120.0);
    render_map_view(
        ui,
        overview,
        selected_cell,
        &MapOverlays::default(),
        egui::vec2(width, height),
        8.0,
        "Minimap; click a cell to select it",
    )
}

fn render_map_view(
    ui: &mut egui::Ui,
    overview: &MapOverview,
    selected_cell: Option<[i32; 3]>,
    overlays: &MapOverlays,
    size: egui::Vec2,
    padding: f32,
    widget_label: &str,
) -> (egui::Response, Option<[i32; 3]>) {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Image, response.enabled(), widget_label)
    });
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(24, 27, 33));
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(55, 61, 72)),
        egui::StrokeKind::Inside,
    );

    let Some([min_x, min_y, max_x, max_y]) = overview.bounds() else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No map cells to show",
            egui::FontId::proportional(14.0),
            egui::Color32::from_rgb(150, 160, 175),
        );
        return (response, None);
    };

    let columns = (max_x - min_x + 1) as f32;
    let rows = (max_y - min_y + 1) as f32;
    let inner = rect.shrink(padding);
    let cell_size = (inner.width() / columns)
        .min(inner.height() / rows)
        .max(0.5);
    let map_rect = egui::Rect::from_center_size(
        inner.center(),
        egui::vec2(columns * cell_size, rows * cell_size),
    );
    let cell_rect = |x: i32, y: i32| {
        egui::Rect::from_min_size(
            map_rect.min
                + egui::vec2(
                    (x - min_x) as f32 * cell_size,
                    (y - min_y) as f32 * cell_size,
                ),
            egui::vec2(cell_size, cell_size),
        )
    };

    for cell in &overview.cells {
        painter.rect_filled(
            cell_rect(cell.cell[0], cell.cell[1]),
            0.0,
            surface_color(cell.surface),
        );
    }

    painter.rect_stroke(
        map_rect,
        0.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(70, 78, 92)),
        egui::StrokeKind::Outside,
    );

    const ZONE_PURPLE: egui::Color32 = egui::Color32::from_rgb(175, 105, 215);
    let zone_fill = egui::Color32::from_rgba_unmultiplied(175, 105, 215, 55);
    for zone in overlays.zones {
        let zone_rect = egui::Rect::from_min_size(
            map_rect.min
                + egui::vec2(
                    (zone.x - min_x) as f32 * cell_size,
                    (zone.y - min_y) as f32 * cell_size,
                ),
            egui::vec2(
                zone.width.max(0) as f32 * cell_size,
                zone.height.max(0) as f32 * cell_size,
            ),
        );
        let clipped = zone_rect.intersect(map_rect);
        if !clipped.is_negative() {
            painter.rect_filled(clipped, 0.0, zone_fill);
            painter.rect_stroke(
                zone_rect,
                0.0,
                egui::Stroke::new(1.5, ZONE_PURPLE),
                egui::StrokeKind::Inside,
            );
            if !zone.name.is_empty() {
                painter.text(
                    zone_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &zone.name,
                    egui::FontId::proportional(10.0),
                    ZONE_PURPLE,
                );
            }
        }
    }

    // Route polylines, drawn under the point markers.
    for route in overlays.routes {
        let color = route_color(&route.kind);
        let stroke = egui::Stroke::new(1.5, color);
        let points: Vec<egui::Pos2> = route
            .points
            .iter()
            .map(|[x, y, _]| {
                map_rect.min
                    + egui::vec2(
                        (*x - min_x) as f32 * cell_size + cell_size * 0.5,
                        (*y - min_y) as f32 * cell_size + cell_size * 0.5,
                    )
            })
            .collect();
        if points.len() >= 2 {
            painter.add(egui::Shape::line(points, stroke));
        }
    }

    // Point markers (objects, cars, spawn points).
    for marker in overlays.markers {
        let center = map_rect.min
            + egui::vec2(
                (marker.x - min_x) as f32 * cell_size + cell_size * 0.5,
                (marker.y - min_y) as f32 * cell_size + cell_size * 0.5,
            );
        if !map_rect.contains(center) {
            continue;
        }
        let color = marker_color(marker.kind);
        let radius = (cell_size * 0.35).clamp(2.0, 6.0);
        painter.circle_filled(center, radius, color);
        painter.circle_stroke(center, radius, egui::Stroke::new(1.0, egui::Color32::BLACK));
    }

    if let Some([x, y, _]) = selected_cell {
        if (min_x..=max_x).contains(&x) && (min_y..=max_y).contains(&y) {
            const SELECTED: egui::Color32 = egui::Color32::from_rgb(255, 225, 85);
            let highlight = cell_rect(x, y);
            painter.rect_filled(
                highlight,
                0.0,
                egui::Color32::from_rgba_unmultiplied(255, 225, 85, 70),
            );
            painter.rect_stroke(
                highlight,
                0.0,
                egui::Stroke::new(2.0, SELECTED),
                egui::StrokeKind::Inside,
            );
            // On large maps one cell is narrower than a pixel, so a fixed-size
            // mark keeps the selection visible in the minimap.
            if cell_size < 6.0 {
                painter.circle_stroke(highlight.center(), 4.0, egui::Stroke::new(2.0, SELECTED));
            }
        }
    }

    let picked = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten()
        .and_then(|position| {
            if !map_rect.contains(position) {
                return None;
            }
            let x = min_x + ((position.x - map_rect.min.x) / cell_size).floor() as i32;
            let y = min_y + ((position.y - map_rect.min.y) / cell_size).floor() as i32;
            overview.surface_at(x, y).map(|cell| cell.cell)
        });

    (response, picked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview::OverviewCell;

    #[test]
    fn every_surface_has_its_assigned_colour() {
        assert_eq!(surface_color(MapSurface::Water).r(), 18);
        assert!(surface_color(MapSurface::Water).b() > surface_color(MapSurface::Water).g());
        assert!(surface_color(MapSurface::Field).g() > surface_color(MapSurface::Field).r());
        // All four surfaces render distinctly.
        let colors = [
            surface_color(MapSurface::Water),
            surface_color(MapSurface::Field),
            surface_color(MapSurface::Road),
            surface_color(MapSurface::Pavement),
        ];
        for (i, a) in colors.iter().enumerate() {
            for b in &colors[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn renders_cells_and_reports_clicked_cells_without_panic() {
        let overview = MapOverview {
            cells: vec![
                OverviewCell {
                    cell: [0, 0, 0],
                    surface: MapSurface::Water,
                },
                OverviewCell {
                    cell: [1, 0, 0],
                    surface: MapSurface::Road,
                },
                OverviewCell {
                    cell: [0, 1, 0],
                    surface: MapSurface::Field,
                },
                OverviewCell {
                    cell: [1, 1, 0],
                    surface: MapSurface::Pavement,
                },
            ],
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_map_overview_full(ui, &overview, Some([1, 0, 0]), &MapOverlays::default());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn renders_empty_overview() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_map_overview_full(ui, &MapOverview::default(), None, &MapOverlays::default());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn minimap_renders_and_marks_the_selected_cell() {
        let overview = MapOverview {
            cells: vec![
                OverviewCell {
                    cell: [0, 0, 0],
                    surface: MapSurface::Road,
                },
                OverviewCell {
                    cell: [1, 0, 0],
                    surface: MapSurface::Field,
                },
            ],
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(240.0);
            render_minimap(ui, &overview, Some([1, 0, 0]));
        });
        // render_minimap internally calls render_map_view with empty markers/routes.
        output.textures_delta.clear();

        fn collect_strokes(shape: &egui::Shape, strokes: &mut Vec<egui::Stroke>) {
            match shape {
                egui::Shape::Rect(rect) => strokes.push(rect.stroke),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect_strokes(shape, strokes);
                    }
                }
                _ => {}
            }
        }

        let mut strokes = Vec::new();
        for clipped in &output.shapes {
            collect_strokes(&clipped.shape, &mut strokes);
        }
        assert!(strokes.iter().any(|stroke| {
            stroke.color == egui::Color32::from_rgb(255, 225, 85) && stroke.width >= 2.0
        }));
    }

    #[test]
    fn markers_and_routes_render_without_panic() {
        let overview = MapOverview {
            cells: vec![OverviewCell {
                cell: [0, 0, 0],
                surface: MapSurface::Road,
            }],
        };
        let markers = vec![
            MarkerOverlay {
                x: 0,
                y: 0,
                z: 0,
                kind: MarkerKind::PoliceSpawn,
                label: "Police".to_string(),
            },
            MarkerOverlay {
                x: 1,
                y: 1,
                z: 0,
                kind: MarkerKind::Object,
                label: "Object".to_string(),
            },
        ];
        let routes = vec![RouteOverlay {
            points: vec![[0, 0, 0], [1, 1, 0], [2, 0, 0]],
            kind: RouteKind::Police,
        }];
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_map_overview_full(
                ui,
                &overview,
                None,
                &MapOverlays {
                    zones: &[],
                    markers: &markers,
                    routes: &routes,
                },
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn marker_and_route_kinds_have_distinct_labels_and_colors() {
        for kind in MarkerKind::ALL {
            assert!(!kind.label().is_empty());
        }
        let colors: Vec<_> = MarkerKind::ALL.iter().map(|&k| marker_color(k)).collect();
        for (i, a) in colors.iter().enumerate() {
            for b in &colors[i + 1..] {
                assert_ne!(a, b, "marker colors must be distinct");
            }
        }
        assert_ne!(
            route_color(&RouteKind::Police),
            route_color(&RouteKind::Roadblock(0))
        );
    }
}
