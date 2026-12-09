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
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn render_with_events(mesh: &Mesh3D, events: Vec<egui::Event>) -> OrbitCamera {
    let ctx = egui::Context::default();
    let mut camera = camera();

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
fn arrow_left_and_right_move_map_in_requested_directions() {
    let mesh = Mesh3D::default();
    let original = camera().target;
    let rect = rect();
    let before = project_point(original, &camera(), rect).unwrap();

    let left_camera = render_with_events(&mesh, vec![key_event(egui::Key::ArrowLeft)]);
    let left = project_point(original, &left_camera, rect).unwrap();
    assert!(left.screen.x < before.screen.x, "left arrow moves map left");
    assert!(left.screen.y == before.screen.y || (left.screen.y - before.screen.y).abs() < 1e-4);

    let right_camera = render_with_events(&mesh, vec![key_event(egui::Key::ArrowRight)]);
    let right = project_point(original, &right_camera, rect).unwrap();
    assert!(
        right.screen.x > before.screen.x,
        "right arrow moves map right"
    );
    assert!(
        ((left.screen.x - before.screen.x).abs() - (right.screen.x - before.screen.x).abs()).abs()
            < 1e-3
    );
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
