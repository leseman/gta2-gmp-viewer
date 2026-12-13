use super::*;
use crate::mesh::{FaceKind, Mesh3D};
use eframe::egui;

fn rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
}

fn camera() -> OrbitCamera {
    OrbitCamera {
        target: [0.0; 3],
        distance: 1.0,
        yaw: 0.0,
        pitch: 0.0,
        fov_y: 45.0_f32.to_radians(),
    }
}

fn render(mesh: &Mesh3D) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let mut camera = camera();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_mesh(ui, mesh, &mut camera);
    });
    output.textures_delta.clear();
    output
}

#[test]
fn target_projects_to_viewport_center() {
    let rect = rect();
    let projected = project_point([0.0; 3], &camera(), rect).unwrap();
    let center = rect.center();

    assert!((projected.screen.x - center.x).abs() < 1e-4);
    assert!((projected.screen.y - center.y).abs() < 1e-4);
    assert!(projected.depth.is_finite());
}

#[test]
fn right_and_up_map_to_screen_right_and_up() {
    let rect = rect();
    let center = rect.center();
    let right = project_point([0.0, -1.0, 0.0], &camera(), rect).unwrap();
    let up = project_point([0.0, 0.0, 1.0], &camera(), rect).unwrap();

    assert!(right.screen.x > center.x);
    assert!((right.screen.y - center.y).abs() < 1e-3);
    assert!(up.screen.y < center.y);
    assert!((up.screen.x - center.x).abs() < 1e-3);
}

#[test]
fn behind_near_plane_and_nonfinite_points_are_rejected() {
    let camera = camera();
    // Camera at +x looks toward target; x=+2 is behind it.
    assert_eq!(project_point([2.0, 0.0, 0.0], &camera, rect()), None);
    assert_eq!(project_point([f32::NAN; 3], &camera, rect()), None);
    assert_eq!(
        project_point([f32::INFINITY, 0.0, 0.0], &camera, rect()),
        None
    );
    assert_eq!(project_point([0.0; 3], &camera, egui::Rect::NOTHING), None);
}

#[test]
fn camera_fit_reset_orbit_pan_zoom_and_empty_bounds() {
    let mut camera = camera();
    camera.orbit(egui::vec2(10.0, -5.0));
    assert!(camera.yaw.is_finite() && camera.pitch.is_finite());
    assert!((-1.54..=1.54).contains(&camera.pitch));

    camera.pan(egui::vec2(4.0, 3.0));
    assert!(camera.target.iter().all(|value| value.is_finite()));

    let old_distance = camera.distance;
    camera.zoom(20.0);
    assert!(camera.distance < old_distance);
    camera.zoom(f32::NAN); // ignored
    assert!(camera.distance.is_finite());

    let bounds = Bounds3::new([1.0, 2.0, 3.0]);
    let mut bounds = bounds;
    bounds.expand([3.0, 4.0, 5.0]);
    camera.fit(Some(bounds));
    assert_eq!(camera.target, [2.0, 3.0, 4.0]);
    assert!(camera.distance.is_finite() && camera.distance > 0.0);

    camera.fit(None);
    assert_eq!(camera.target, [0.0; 3]);
    assert!(camera.distance.is_finite());

    let mut reset = camera;
    reset.reset();
    assert_eq!(reset, OrbitCamera::default());
}

#[test]
fn zoom_buttons_and_zoom_by_factor() {
    let mut camera = camera();
    let original = camera.distance;

    camera.zoom_in();
    assert!(camera.distance < original);
    camera.zoom_out();
    assert!((camera.distance - original).abs() < 1e-4);

    let before_factor = camera.distance;
    camera.zoom_by_factor(2.0);
    assert!((camera.distance - before_factor * 0.5).abs() < 1e-4);
    camera.zoom_by_factor(0.5);
    assert!((camera.distance - before_factor).abs() < 1e-3);

    let stable = camera.distance;
    camera.zoom_by_factor(0.0);
    camera.zoom_by_factor(-1.0);
    camera.zoom_by_factor(f32::NAN);
    camera.zoom_by_factor(f32::INFINITY);
    assert_eq!(camera.distance, stable);
}

fn key_event(key: egui::Key) -> egui::Event {
    key_event_with_modifiers(key, egui::Modifiers::NONE)
}

fn collect_texts(shape: &egui::Shape, output: &mut Vec<(String, egui::Pos2)>) {
    match shape {
        egui::Shape::Text(text) => output.push((text.galley.text().to_string(), text.pos)),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, output);
            }
        }
        _ => {}
    }
}

fn collect_segments(shape: &egui::Shape, output: &mut Vec<([egui::Pos2; 2], egui::Color32)>) {
    match shape {
        egui::Shape::LineSegment { points, stroke } => output.push((*points, stroke.color)),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_segments(shape, output);
            }
        }
        _ => {}
    }
}

fn render_with_camera(
    mesh: &Mesh3D,
    mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
    camera: &mut OrbitCamera,
) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(rect()),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        render_mesh_with_mode_and_selection(ui, mesh, camera, mode, selected_cell);
    });
    output.textures_delta.clear();
    output
}

fn angled_camera() -> OrbitCamera {
    let mut camera = camera();
    camera.target = [0.5, 0.5, 0.5];
    camera.distance = 5.0;
    camera.yaw = 0.7;
    camera.pitch = 0.6;
    camera
}

#[test]
fn compass_shows_cardinal_labels_in_the_viewport_top_right() {
    let mesh = Mesh3D::default();
    let mut camera = angled_camera();
    let output = render_with_camera(&mesh, RenderMode::Wireframe, None, &mut camera);
    let rect = rect();

    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect_texts(&clipped.shape, &mut texts);
    }
    for label in ["N", "E", "S", "W"] {
        assert!(
            texts.iter().any(|(text, pos)| {
                text == label && pos.x > rect.center().x && pos.y < rect.center().y
            }),
            "missing {label} compass label in the top-right quadrant: {texts:?}"
        );
    }
    for label in ["X", "Y", "Z"] {
        assert!(
            !texts.iter().any(|(text, _)| text == label),
            "the XYZ orientation gizmo should be gone, found {label}: {texts:?}"
        );
    }
}

#[test]
fn compass_directions_follow_camera_yaw() {
    use super::overlay::compass_screen_direction;
    use std::f32::consts::FRAC_PI_2;

    let north = compass_screen_direction([0.0, -1.0, 0.0], 0.0);
    let east = compass_screen_direction([1.0, 0.0, 0.0], 0.0);
    assert!((north - egui::vec2(1.0, 0.0)).length() < 1e-6);
    assert!((east - egui::vec2(0.0, 1.0)).length() < 1e-6);

    // A quarter turn puts north at the top of the dial instead.
    let north = compass_screen_direction([0.0, -1.0, 0.0], FRAC_PI_2);
    assert!((north - egui::vec2(0.0, -1.0)).length() < 1e-6);
}

#[test]
fn selection_highlight_draws_all_12_edges_in_wireframe_but_only_outer_edges_in_solid() {
    let yellow = egui::Color32::from_rgb(255, 225, 85);
    let count_yellow = |mode: RenderMode| {
        let mesh = Mesh3D::default();
        let mut camera = angled_camera();
        let output = render_with_camera(&mesh, mode, Some([0, 0, 0]), &mut camera);
        let mut segments = Vec::new();
        for clipped in &output.shapes {
            collect_segments(&clipped.shape, &mut segments);
        }
        segments
            .iter()
            .filter(|(_, color)| *color == yellow)
            .count()
    };

    assert_eq!(count_yellow(RenderMode::Wireframe), 12);
    // With a generic view direction exactly the 3 far-corner edges are
    // inner, leaving 9 outer edges.
    assert_eq!(count_yellow(RenderMode::Solid), 9);
    assert_eq!(count_yellow(RenderMode::Tiles), 9);
}

/// Render through the deepest entry point, passing the map used for
/// world-exposed edge culling.
fn render_deep_with_map(
    mesh: &Mesh3D,
    mode: RenderMode,
    selected_cell: Option<[i32; 3]>,
    camera: &mut OrbitCamera,
    map: Option<&GmpMap>,
) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(rect()),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        render_mesh_with_mode_and_selection_and_style_remapped_and_zones(
            ui,
            mesh,
            camera,
            mode,
            selected_cell,
            None,
            None,
            &[],
            map,
        );
    });
    output.textures_delta.clear();
    output
}

fn test_block(slope_type: u8) -> gta2_rs::map::BlockInfo {
    gta2_rs::map::BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type,
    }
}

/// Build a map from `(cell, block_id)` placements. Cells sharing an (x, y)
/// column are merged into one proper vertical stack (offset/height), with
/// gaps filled by air block 0.
fn build_map(placements: &[([i32; 3], u16)], blocks: Vec<gta2_rs::map::BlockInfo>) -> GmpMap {
    use gta2_rs::map::Column;
    let mut map = GmpMap {
        base: vec![[0; 256]; 256],
        columns: vec![None; 256 * 256],
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    };
    let mut stacks: std::collections::HashMap<(i32, i32), Vec<(i32, u16)>> =
        std::collections::HashMap::new();
    for (cell, id) in placements {
        stacks
            .entry((cell[0], cell[1]))
            .or_default()
            .push((cell[2], *id));
    }
    for ((x, y), mut stack) in stacks {
        stack.sort_by_key(|(z, _)| *z);
        let offset = stack[0].0 as u8;
        let height = stack[stack.len() - 1].0 as u8 + 1;
        let mut block_ids = vec![0u16; (height - offset) as usize];
        for (z, id) in stack {
            block_ids[(z as u8 - offset) as usize] = id;
        }
        map.columns[y as usize * 256 + x as usize] = Some(Column {
            height,
            offset,
            block_ids,
        });
    }
    map
}

/// A map with one solid (road) block at [5,5,5] and solid neighbours at
/// -X, -Y, -Z and +X; the +Y and +Z faces stay exposed to air.
fn map_with_solid_neighbors() -> GmpMap {
    build_map(
        &[
            ([5, 5, 5], 1),
            ([4, 5, 5], 1),
            ([5, 4, 5], 1),
            ([5, 5, 4], 1),
            ([6, 5, 5], 1),
        ],
        // id 0: air, id 1: road, not air
        vec![test_block(0), test_block(1)],
    )
}

#[test]
fn selection_highlight_in_solid_hides_edges_buried_against_neighbouring_blocks() {
    let yellow = egui::Color32::from_rgb(255, 225, 85);
    let map = map_with_solid_neighbors();
    let count_yellow = |mode: RenderMode| {
        let mesh = Mesh3D::default();
        let mut camera = angled_camera();
        camera.target = [5.5, 5.5, 5.5];
        let output = render_deep_with_map(&mesh, mode, Some([5, 5, 5]), &mut camera, Some(&map));
        let mut segments = Vec::new();
        for clipped in &output.shapes {
            collect_segments(&clipped.shape, &mut segments);
        }
        segments
            .iter()
            .filter(|(_, color)| *color == yellow)
            .count()
    };

    // Wireframe still draws all 12 edges of the selection box.
    assert_eq!(count_yellow(RenderMode::Wireframe), 12);
    // At this camera angle the +X, +Y and +Z faces face the camera, but +X
    // is buried against the solid neighbour at [6,5,5], so only edges
    // adjacent to +Y or +Z survive: 7 of the 12.
    assert_eq!(count_yellow(RenderMode::Solid), 7);
    assert_eq!(count_yellow(RenderMode::Tiles), 7);
}

/// A map with full solid blocks (id 1) around [5,5,4..=5] and partial
/// "bottom strip" blocks (id 2, slope byte 227 = slope index 56, footprint
/// y in [0.625, 1]) at [5,5,5] and [5,5,6], like ste.gmp's block 8466.
fn map_with_partial_blocks() -> GmpMap {
    build_map(
        &[
            ([5, 5, 3], 1),
            ([5, 5, 4], 1),
            ([5, 5, 5], 2),
            ([5, 5, 6], 2),
            ([4, 5, 4], 1),
            ([6, 5, 4], 1),
            ([5, 6, 4], 1),
            ([4, 5, 5], 1),
            ([6, 5, 5], 1),
            ([5, 6, 5], 1),
        ],
        vec![
            test_block(0),   // id 0: air
            test_block(1),   // id 1: full solid (road)
            test_block(227), // id 2: partial bottom strip, not air
        ],
    )
}

fn count_yellow_edges(map: &GmpMap, mode: RenderMode, cell: [i32; 3]) -> usize {
    let yellow = egui::Color32::from_rgb(255, 225, 85);
    let mesh = Mesh3D::default();
    let mut camera = angled_camera();
    camera.target = [
        cell[0] as f32 + 0.5,
        cell[1] as f32 + 0.5,
        cell[2] as f32 + 0.5,
    ];
    let output = render_deep_with_map(&mesh, mode, Some(cell), &mut camera, Some(map));
    let mut segments = Vec::new();
    for clipped in &output.shapes {
        collect_segments(&clipped.shape, &mut segments);
    }
    segments
        .iter()
        .filter(|(_, color)| *color == yellow)
        .count()
}

#[test]
fn selection_highlight_on_partial_block_shows_edges_of_the_empty_half() {
    let map = map_with_partial_blocks();
    // Selecting the partial block at [5,5,5] (fills only y in [0.625, 1]):
    // wireframe still draws all 12 edges, while Solid/Tiles draw the 3
    // visible pieces of the top edges on the empty north half — the +X/+Y
    // side edges stay buried against the full neighbours.
    assert_eq!(
        count_yellow_edges(&map, RenderMode::Wireframe, [5, 5, 5]),
        12
    );
    assert_eq!(count_yellow_edges(&map, RenderMode::Solid, [5, 5, 5]), 3);
    assert_eq!(count_yellow_edges(&map, RenderMode::Tiles, [5, 5, 5]), 3);
}

#[test]
fn selection_highlight_under_partial_block_shows_exposed_half_of_top_edges() {
    let map = map_with_partial_blocks();
    // Selecting the full block at [5,5,4] with the partial block at [5,5,5]
    // on top: the top face is covered only on the south strip y in
    // [0.625, 1], so of the 4 top edges only the +Y one (6,7) is buried —
    // and it is also buried via the solid +Y neighbour. 3 drawn pieces
    // remain: (4,5) full, (5,6) and (7,4) clipped at y=0.625.
    assert_eq!(
        count_yellow_edges(&map, RenderMode::Wireframe, [5, 5, 4]),
        12
    );
    assert_eq!(count_yellow_edges(&map, RenderMode::Solid, [5, 5, 4]), 3);
}

/// Like [`map_with_partial_blocks`], but the block on top of [5,5,4] is a
/// corner block (id 2, slope byte 243 = slope index 60, footprint x in
/// [0, 0.375], y in [0.625, 1]), like ste.gmp's block 8646.
fn map_with_corner_block() -> GmpMap {
    build_map(
        &[
            ([5, 5, 3], 1),
            ([5, 5, 4], 1),
            ([5, 5, 5], 2),
            ([4, 5, 4], 1),
            ([6, 5, 4], 1),
            ([5, 6, 4], 1),
        ],
        vec![
            test_block(0),   // id 0: air
            test_block(1),   // id 1: full solid (road)
            test_block(243), // id 2: corner partial, not air
        ],
    )
}

#[test]
fn selection_highlight_under_corner_block_clips_top_edges_at_the_corner() {
    let map = map_with_corner_block();
    // The top face of [5,5,4] is covered only on the corner x in [0, 0.375],
    // y in [0.625, 1]: edges (4,5) and (5,6) stay fully visible, (6,7) and
    // (7,4) are clipped to the part outside the corner — 4 drawn pieces.
    assert_eq!(
        count_yellow_edges(&map, RenderMode::Wireframe, [5, 5, 4]),
        12
    );
    assert_eq!(count_yellow_edges(&map, RenderMode::Solid, [5, 5, 4]), 4);
}

#[test]
fn edge_hidden_interval_clips_partially_covered_edges_exactly() {
    // View direction of angled_camera() (yaw 0.7, pitch 0.6): all components
    // negative, so the +X/+Y/+Z faces face the camera.
    let view: Point3 = [-0.6312515, -0.5316957, -0.56464255];
    let cell = [5, 5, 4];
    let edges = selection_edges(cell);
    let local = |p: Point3| [p[0] - 5.0, p[1] - 5.0, p[2] - 4.0];
    let hidden = |map: &GmpMap, index: usize| {
        let [a, b] = edges[index];
        picking::edge_hidden_interval(
            local(a),
            local(b),
            picking::EDGE_FACE_NORMALS[index],
            view,
            Some(map),
            cell,
        )
    };

    // Strip block on top (covers y in [0.625, 1] of the top face):
    let strip = map_with_partial_blocks();
    assert_eq!(hidden(&strip, 4), None); // top edge at y=0: fully exposed
    assert_eq!(hidden(&strip, 6), Some((0.0, 1.0))); // y=1 edge: fully buried
    assert_eq!(hidden(&strip, 7), Some((0.0, 0.375))); // x=0 edge: y>0.625 buried
    assert_eq!(hidden(&strip, 5), Some((0.625, 1.0))); // x=1 edge: y>0.625 buried

    // Corner block on top (covers x in [0, 0.375], y in [0.625, 1]):
    let corner = map_with_corner_block();
    assert_eq!(hidden(&corner, 4), None); // y=0 edge: corner doesn't reach
    assert_eq!(hidden(&corner, 5), None); // x=1 edge: corner doesn't reach
    assert_eq!(hidden(&corner, 6), Some((0.625, 1.0))); // buried for x<0.375
    assert_eq!(hidden(&corner, 7), Some((0.0, 0.375))); // buried for y>0.625
}

fn key_event_with_modifiers(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn ctrl_arrow_keys_do_not_pan_the_camera() {
    // Ctrl+arrows move the block selection at app level; the camera must not
    // also pan when they are held.
    let mesh = Mesh3D::default();
    let original = camera().target;
    for (key, modifiers) in [
        (egui::Key::ArrowLeft, egui::Modifiers::CTRL),
        (egui::Key::ArrowRight, egui::Modifiers::CTRL),
        (egui::Key::ArrowUp, egui::Modifiers::CTRL),
        (egui::Key::ArrowDown, egui::Modifiers::CTRL),
        (
            egui::Key::ArrowUp,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        ),
        (
            egui::Key::ArrowDown,
            egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        ),
    ] {
        let target = render_with_events(
            &mesh,
            vec![
                egui::Event::ModifiersChanged(modifiers),
                key_event_with_modifiers(key, modifiers),
            ],
        )
        .target;
        assert_eq!(
            target, original,
            "{key:?} with {modifiers:?} panned the camera"
        );
    }
}

fn render_with_events(mesh: &Mesh3D, events: Vec<egui::Event>) -> OrbitCamera {
    render_with_events_and_camera(mesh, events, camera())
}

fn render_with_events_and_camera(
    mesh: &Mesh3D,
    events: Vec<egui::Event>,
    mut camera: OrbitCamera,
) -> OrbitCamera {
    let ctx = egui::Context::default();

    // Establish hover in an earlier frame, then send this frame's key/gesture.
    let mut hover_raw = egui::RawInput::default();
    hover_raw
        .events
        .push(egui::Event::PointerMoved(egui::pos2(10.0, 10.0)));
    let mut hover_output = ctx.run_ui(hover_raw, |ui| {
        render_mesh(ui, mesh, &mut camera);
    });
    hover_output.textures_delta.clear();

    let mut raw = egui::RawInput::default();
    raw.events
        .push(egui::Event::PointerMoved(egui::pos2(10.0, 10.0)));
    raw.events.extend(events);
    let mut output = ctx.run_ui(raw, |ui| {
        render_mesh(ui, mesh, &mut camera);
    });
    output.textures_delta.clear();
    camera
}

#[test]
fn arrow_keys_move_the_view_in_cardinal_directions() {
    let mesh = Mesh3D::default();
    let original = camera().target;

    // The view (camera target) travels in cardinal map directions —
    // left = west, right = east, up = north, down = south — and the height
    // never changes.
    let left = render_with_events(&mesh, vec![key_event(egui::Key::ArrowLeft)]).target;
    assert!(
        left[0] < original[0],
        "left arrow should move the view west"
    );
    assert!((left[1] - original[1]).abs() < 1e-6);
    assert!((left[2] - original[2]).abs() < 1e-6);

    let right = render_with_events(&mesh, vec![key_event(egui::Key::ArrowRight)]).target;
    assert!(
        right[0] > original[0],
        "right arrow should move the view east"
    );
    assert!((right[1] - original[1]).abs() < 1e-6);

    let up = render_with_events(&mesh, vec![key_event(egui::Key::ArrowUp)]).target;
    assert!(up[1] < original[1], "up arrow should move the view north");
    assert!((up[0] - original[0]).abs() < 1e-6);

    let down = render_with_events(&mesh, vec![key_event(egui::Key::ArrowDown)]).target;
    assert!(
        down[1] > original[1],
        "down arrow should move the view south"
    );
    assert!((down[0] - original[0]).abs() < 1e-6);

    // Symmetric step sizes on both axes.
    assert!(((original[0] - left[0]) - (right[0] - original[0])).abs() < 1e-3);
    assert!(((original[1] - up[1]) - (down[1] - original[1])).abs() < 1e-3);

    // With the default camera (+X screen-right, +Y screen-down, so x:1 y:1
    // sits at the top), the map content slides the opposite way on screen:
    // left arrow slides it screen-right, up arrow screen-down.
    let rect = rect();
    let anchor = [128.0, 128.0, 3.0];
    let before = project_point(anchor, &OrbitCamera::default(), rect).unwrap();
    let left_camera = render_with_events_and_camera(
        &mesh,
        vec![key_event(egui::Key::ArrowLeft)],
        OrbitCamera::default(),
    );
    let left = project_point(anchor, &left_camera, rect).unwrap();
    assert!(
        left.screen.x > before.screen.x,
        "left arrow slides the map screen-right"
    );
    let right_camera = render_with_events_and_camera(
        &mesh,
        vec![key_event(egui::Key::ArrowRight)],
        OrbitCamera::default(),
    );
    let right = project_point(anchor, &right_camera, rect).unwrap();
    assert!(
        right.screen.x < before.screen.x,
        "right arrow slides the map screen-left"
    );
    let up_camera = render_with_events_and_camera(
        &mesh,
        vec![key_event(egui::Key::ArrowUp)],
        OrbitCamera::default(),
    );
    let up = project_point(anchor, &up_camera, rect).unwrap();
    assert!(
        up.screen.y > before.screen.y,
        "up arrow slides the map screen-down"
    );
    let down_camera = render_with_events_and_camera(
        &mesh,
        vec![key_event(egui::Key::ArrowDown)],
        OrbitCamera::default(),
    );
    let down = project_point(anchor, &down_camera, rect).unwrap();
    assert!(
        down.screen.y < before.screen.y,
        "down arrow slides the map screen-up"
    );
}

#[test]
fn default_camera_looks_at_the_map_with_low_xy_at_the_top() {
    // +X (east) projects screen-right, +Y (south) screen-down, so cell
    // x:1 y:1 appears at the top of the viewport.
    let rect = rect();
    let camera = OrbitCamera::default();
    let center = project_point([128.0, 128.0, 3.0], &camera, rect).unwrap();
    let east = project_point([129.0, 128.0, 3.0], &camera, rect).unwrap();
    let south = project_point([128.0, 129.0, 3.0], &camera, rect).unwrap();
    let corner_1_1 = project_point([1.0, 1.0, 3.0], &camera, rect).unwrap();
    assert!(
        east.screen.x > center.screen.x,
        "+X should point screen-right"
    );
    assert!(
        south.screen.y > center.screen.y,
        "+Y should point screen-down"
    );
    assert!(
        corner_1_1.screen.y < center.screen.y,
        "x:1 y:1 should appear above the map centre"
    );
}

#[test]
fn world_axes_are_anchored_at_the_selected_cell() {
    let mesh = Mesh3D::default();
    let cell = [40, 60, 5];
    let mut camera = angled_camera();
    camera.target = [
        cell[0] as f32 + 0.5,
        cell[1] as f32 + 0.5,
        cell[2] as f32 + 0.5,
    ];
    let output = render_with_camera(&mesh, RenderMode::Wireframe, Some(cell), &mut camera);

    let origin = [
        cell[0] as f32 + 0.5,
        cell[1] as f32 + 0.5,
        cell[2] as f32 + 0.5,
    ];
    let origin_screen = project_point(origin, &camera, rect()).unwrap().screen;
    let axis_colors = [
        egui::Color32::from_rgb(230, 90, 90),
        egui::Color32::from_rgb(100, 220, 110),
        egui::Color32::from_rgb(100, 150, 245),
    ];
    let mut segments = Vec::new();
    for clipped in &output.shapes {
        collect_segments(&clipped.shape, &mut segments);
    }
    for color in axis_colors {
        let anchored = segments
            .iter()
            .filter(|(points, segment_color)| {
                *segment_color == color
                    && points
                        .iter()
                        .any(|point| point.distance(origin_screen) < 2.0)
            })
            .count();
        assert_eq!(
            anchored, 1,
            "expected one {color:?} world axis line starting at the selected cell"
        );
    }
}

#[test]
fn world_axes_only_draw_for_a_selection() {
    let mesh = Mesh3D::default();
    let mut camera = angled_camera();
    let output = render_with_camera(&mesh, RenderMode::Wireframe, None, &mut camera);

    let axis_colors = [
        egui::Color32::from_rgb(230, 90, 90),
        egui::Color32::from_rgb(100, 220, 110),
        egui::Color32::from_rgb(100, 150, 245),
    ];
    let mut segments = Vec::new();
    for clipped in &output.shapes {
        collect_segments(&clipped.shape, &mut segments);
    }
    for color in axis_colors {
        assert!(
            !segments
                .iter()
                .any(|(_, segment_color)| *segment_color == color),
            "world axes should stay hidden without a selection ({color:?})"
        );
    }
}

#[test]
fn arrow_up_and_down_move_through_map_without_changing_height() {
    let mesh = Mesh3D::default();
    let original = camera().target;

    for key in [egui::Key::ArrowUp, egui::Key::ArrowDown] {
        let target = render_with_events(&mesh, vec![key_event(key)]).target;
        assert!(
            (target[2] - original[2]).abs() < 1e-6,
            "{key:?} changed the map height"
        );
        assert!(
            (target[0] - original[0]).abs() + (target[1] - original[1]).abs() > 0.001,
            "{key:?} did not move across the map"
        );
    }
}

#[test]
fn arrow_keys_move_map_and_pinch_and_plus_minus_zoom() {
    let mesh = Mesh3D::default();

    let original = camera().target;
    let moved_right = render_with_events(&mesh, vec![key_event(egui::Key::ArrowRight)]).target;
    assert!((moved_right[0] - original[0]).abs() + (moved_right[1] - original[1]).abs() > 0.001);

    let moved_left = render_with_events(&mesh, vec![key_event(egui::Key::ArrowLeft)]).target;
    assert!((moved_left[0] - original[0]).abs() + (moved_left[1] - original[1]).abs() > 0.001);

    let moved_up = render_with_events(&mesh, vec![key_event(egui::Key::ArrowUp)]).target;
    let moved_down = render_with_events(&mesh, vec![key_event(egui::Key::ArrowDown)]).target;
    assert!(moved_up != moved_down);

    let original_distance = camera().distance;
    let pinch_in = render_with_events(&mesh, vec![egui::Event::Zoom(1.2)]).distance;
    assert!(pinch_in < original_distance);
    let pinch_out = render_with_events(&mesh, vec![egui::Event::Zoom(0.8)]).distance;
    assert!(pinch_out > original_distance);

    let key_zoom_in = render_with_events(&mesh, vec![key_event(egui::Key::Plus)]).distance;
    let key_zoom_out = render_with_events(&mesh, vec![key_event(egui::Key::Minus)]).distance;
    assert!(key_zoom_in < original_distance);
    assert!(key_zoom_out > original_distance);

    let equals_zoom_in = render_with_events(&mesh, vec![key_event(egui::Key::Equals)]).distance;
    assert!(equals_zoom_in < original_distance);
}

#[test]
fn solid_mode_renders_empty_and_populated_meshes_without_panic() {
    let empty_output = render_solid(&Mesh3D::default());
    assert!(!empty_output.shapes.is_empty());

    let mut mesh = Mesh3D::default();
    mesh.push_quad(
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        FaceKind::Lid,
    );
    let output = render_solid(&mesh);
    assert!(!output.shapes.is_empty());
}

#[test]
fn solid_mode_covers_triangles_without_feathered_seams() {
    let mut mesh = Mesh3D::default();
    mesh.push_quad(
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        FaceKind::Lid,
    );
    let mut camera = angled_camera();
    let output = render_with_camera(&mesh, RenderMode::Solid, None, &mut camera);

    let rendered = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .expect("solid mode should emit an egui mesh");
    assert_eq!(rendered.texture_id, egui::TextureId::default());
    assert_eq!(rendered.indices.len(), 6, "one quad = two mesh triangles");
    assert!(rendered
        .vertices
        .iter()
        .all(|vertex| vertex.uv == egui::epaint::WHITE_UV));

    // Filled triangles must not be emitted as individual anti-aliased paths:
    // adjacent paths would leave dark seams where the grid shows through.
    assert!(
        !output.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Path(path) if path.fill != egui::Color32::TRANSPARENT
        )),
        "solid triangles should be filled through one mesh, not per-triangle paths"
    );
}

fn render_solid(mesh: &Mesh3D) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let mut camera = camera();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_mesh_with_mode(ui, mesh, &mut camera, RenderMode::Solid);
    });
    output.textures_delta.clear();
    output
}

#[test]
fn near_plane_clipping_preserves_visible_triangle_and_rejects_hidden_triangle() {
    let hidden = [[0.0, 0.0, -1.0], [1.0, 0.0, -2.0], [0.0, 1.0, -3.0]];
    assert!(clip_polygon_near(&hidden).is_empty());

    let inside = [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
    let inside_clipped = clip_polygon_near(&inside);
    assert_eq!(inside_clipped.len(), 3);

    let crossing = [[0.0, 0.0, -1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
    let crossing_clipped = clip_polygon_near(&crossing);
    assert!(crossing_clipped.len() >= 3);
    assert!(crossing_clipped.iter().all(|point| point[2] >= NEAR - 1e-5));
}

#[test]
fn render_empty_and_populated_meshes_without_panic() {
    let empty_output = render(&Mesh3D::default());
    assert!(!empty_output.shapes.is_empty()); // viewport background and border

    let mut mesh = Mesh3D::default();
    mesh.push_quad(
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        FaceKind::Lid,
    );
    let output = render(&mesh);
    assert!(!output.shapes.is_empty());
    assert!(mesh.triangle_count() == 2);
}

#[test]
fn every_face_has_a_colour() {
    for face in [
        FaceKind::Left,
        FaceKind::Right,
        FaceKind::Top,
        FaceKind::Bottom,
        FaceKind::Lid,
        FaceKind::DiagonalLeft,
        FaceKind::DiagonalRight,
        FaceKind::DiagonalLid,
    ] {
        assert!(face_color(face).a() > 0);
        assert!(!face.label().is_empty());
    }
}

#[test]
fn selection_highlight_outlines_the_picked_source_cell() {
    let edges = selection_edges([3, 4, 5]);
    assert_eq!(edges.len(), 12);
    assert!(edges.iter().flatten().all(|point| point[0] >= 3.0));
    assert!(edges.contains(&[[3.0, 4.0, 5.0], [4.0, 4.0, 5.0]]));
    assert!(edges.contains(&[[3.0, 4.0, 5.0], [3.0, 4.0, 6.0]]));
}

#[test]
fn pick_cell_prefers_nearest_rendered_source_cell_when_triangles_overlap() {
    let rect = rect();
    let camera = camera();
    let eye = camera.eye();
    let (right, up, forward) = camera.basis();
    let view_to_world = |point: Point3| {
        [
            eye[0] + right[0] * point[0] + up[0] * point[1] + forward[0] * point[2],
            eye[1] + right[1] * point[0] + up[1] * point[1] + forward[1] * point[2],
            eye[2] + right[2] * point[0] + up[2] * point[1] + forward[2] * point[2],
        ]
    };
    let view_triangle = |z: f32| {
        [
            [-0.1 * z, -0.1 * z, z],
            [0.1 * z, -0.1 * z, z],
            [0.0, 0.1 * z, z],
        ]
    };
    let world_triangle = |z: f32| view_triangle(z).map(view_to_world);
    let far_cell = [2, 2, 2];
    let near_cell = [1, 1, 1];
    let mut mesh = Mesh3D::default();
    mesh.push_tri_in_cell(world_triangle(2.0), FaceKind::Lid, far_cell);
    mesh.push_tri_in_cell(world_triangle(1.0), FaceKind::Lid, near_cell);

    assert_eq!(
        pick_cell(&mesh, &camera, rect, rect.center()),
        Some(near_cell)
    );
}

#[test]
fn tiles_render_mode_emits_textured_atlas_triangles() {
    let ctx = egui::Context::default();
    let mut mesh = Mesh3D::default();
    mesh.push_tri_rendered_in_cell(
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        FaceKind::Lid,
        [0, 0, 0],
        1,
        [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
    );
    let mut camera = camera();
    camera.pitch = 1.4;
    camera.distance = 3.0;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_mesh_with_mode_and_selection_and_style(
            ui,
            &mesh,
            &mut camera,
            RenderMode::Tiles,
            None,
            Some(egui::TextureId::default()),
        );
    });
    output.textures_delta.clear();

    let rendered_mesh = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .expect("tiles render mode should emit an egui mesh");
    assert_eq!(rendered_mesh.vertices.len(), 3);
    assert_eq!(rendered_mesh.indices, vec![0, 1, 2]);
    assert_eq!(rendered_mesh.texture_id, egui::TextureId::default());
    assert!(rendered_mesh
        .vertices
        .iter()
        .all(|vertex| vertex.uv.is_finite()));
}

#[test]
fn tiles_are_shaded_without_face_palette_tint() {
    // Tile textures must keep their own colours; the solid-mode face palette
    // (for example the purple diagonal faces) must not tint them.
    for world in [
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 1.0]],
    ] {
        let color = shaded_tile_color(world);
        assert_eq!(color.r(), color.g());
        assert_eq!(color.g(), color.b());
        assert_eq!(color.a(), 255);
    }
}

#[test]
fn atlas_uv_maps_tiles_to_distinct_atlas_cells() {
    let tile0 = atlas_uv(0, 0.0, 0.0);
    let tile1 = atlas_uv(1, 0.0, 0.0);
    let tile32 = atlas_uv(32, 0.0, 0.0);
    assert!(tile0.x < tile1.x);
    assert!((tile1.x - tile0.x - (1.0 / 32.0)).abs() < 1e-6);
    assert!(tile32.y > tile0.y);
    assert!((tile32.y - tile0.y - (1.0 / 32.0)).abs() < 1e-6);
}

#[test]
fn near_clipping_interpolates_tile_uvs() {
    let input = [
        TileViewVertex {
            view: [0.0, 0.0, -1.0],
            uv: [0.0, 0.0],
        },
        TileViewVertex {
            view: [0.0, 0.0, 1.0],
            uv: [1.0, 1.0],
        },
        TileViewVertex {
            view: [1.0, 0.0, 1.0],
            uv: [1.0, 0.0],
        },
    ];
    let clipped = clip_polygon_near_with_uv(&input);
    assert!(clipped.iter().any(|point| {
        (point.view[2] - NEAR).abs() < 1e-5
            && (point.uv[0] - 0.5005).abs() < 1e-4
            && (point.uv[1] - 0.5005).abs() < 1e-4
    }));
}

#[test]
fn pick_cell_returns_rendered_source_cell_or_none() {
    let rect = rect();
    let mut camera = camera();
    camera.target = [0.5, 0.5, 0.0];
    camera.distance = 3.0;
    camera.yaw = 0.0;
    camera.pitch = 1.5;

    let mut mesh = Mesh3D::default();
    mesh.push_quad_in_cell(
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        FaceKind::Lid,
        [3, 4, 5],
    );

    let screen = project_point([0.5, 0.5, 0.0], &camera, rect)
        .unwrap()
        .screen;
    assert_eq!(pick_cell(&mesh, &camera, rect, screen), Some([3, 4, 5]));
    assert_eq!(pick_cell(&mesh, &camera, rect, egui::pos2(1.0, 1.0)), None);
    assert_eq!(pick_cell(&Mesh3D::default(), &camera, rect, screen), None);
}

#[test]
fn tile_remap_changes_atlas_tile_without_mutating_source_mesh() {
    let ctx = egui::Context::default();
    let mut mesh = Mesh3D::default();
    mesh.push_tri_rendered_in_cell(
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        FaceKind::Lid,
        [0, 0, 0],
        1,
        [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
    );
    let original_tile_ids = mesh.triangle_tile_ids.clone();
    let mut camera = camera();
    camera.pitch = 1.4;
    camera.distance = 3.0;
    let remap = |tile_id: u16| if tile_id == 1 { 2 } else { tile_id };

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 240.0));
        render_tiles_mesh_with_remap(
            &ui.painter_at(rect),
            rect,
            &mesh,
            &camera,
            egui::TextureId::default(),
            Some(&remap),
        );
    });
    output.textures_delta.clear();

    let rendered_mesh = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .expect("remapped tile mesh");
    let actual = rendered_mesh.vertices[0].uv;
    let expected = atlas_uv(2, 0.0, 0.0);
    assert!((actual.x - expected.x).abs() < 1e-6);
    assert!((actual.y - expected.y).abs() < 1e-6);
    assert_eq!(mesh.triangle_tile_ids, original_tile_ids);
}

#[test]
fn zones_render_purple_rectangles_and_names() {
    let ctx = egui::Context::default();
    let zones = [ZoneOverlay {
        x: 2,
        y: 3,
        width: 1,
        height: 1,
        name: "busstop1".to_string(),
    }];
    let mut camera = camera();
    camera.target = [2.5, 3.5, 0.0];
    camera.distance = 4.0;
    camera.pitch = 1.4;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 240.0));
        render_zones(&ui.painter_at(rect), rect, &camera, &zones);
    });
    output.textures_delta.clear();

    let purple_fill = egui::Color32::from_rgba_unmultiplied(175, 105, 215, 45);
    let has_purple_fill = output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Path(path) => path.fill == purple_fill,
        _ => false,
    });
    assert!(has_purple_fill, "purple zone fill");
    assert!(output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Text(text) => text.galley.text() == "busstop1",
        _ => false,
    }));
}

#[test]
fn markers_and_routes_render_in_3d_view() {
    let ctx = egui::Context::default();
    let markers = [MarkerOverlay {
        x: 2,
        y: 3,
        z: 0,
        kind: MarkerKind::PoliceSpawn,
        label: "Police".to_string(),
    }];
    let routes = [RouteOverlay {
        points: vec![[2, 3, 0], [5, 3, 0], [5, 8, 0]],
        kind: RouteKind::Police,
    }];
    let mut camera = camera();
    camera.target = [3.5, 4.0, 0.0];
    camera.distance = 10.0;
    camera.pitch = 1.0;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 240.0));
        let painter = ui.painter_at(rect);
        render_routes_3d(&painter, rect, &camera, &routes);
        render_markers(&painter, rect, &camera, &markers);
    });
    output.textures_delta.clear();

    // The marker should produce a filled circle with the police-spawn blue color.
    let police_blue = marker_color(MarkerKind::PoliceSpawn);
    assert!(output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Circle(circle) => circle.fill == police_blue,
        _ => false,
    }));
    // The route should produce a line path with the police red color.
    let police_red = route_color(&RouteKind::Police);
    assert!(output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Path(path) => {
            path.stroke.color == eframe::epaint::ColorMode::Solid(police_red)
        }
        _ => false,
    }));
}
