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
fn render_empty_and_populated_meshes_without_panic() {
    let empty_output = render(&Mesh3D::default());
    assert!(!empty_output.shapes.is_empty()); // viewport + instructions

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
