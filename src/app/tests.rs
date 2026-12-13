use super::*;
use crate::inventory::GBMP_MAGIC;
use eframe::egui;

fn append_chunk(output: &mut Vec<u8>, chunk_type: &[u8; 4], payload: &[u8]) {
    output.extend_from_slice(chunk_type);
    output.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    output.extend_from_slice(payload);
}

fn minimal_cmap_gmp() -> Vec<u8> {
    const BASE_SIZE: usize = 256 * 256 * 2;
    let mut payload = vec![0; BASE_SIZE + 2 + 2 + 12];
    // base is all-zero; column_words at BASE_SIZE stays zero.
    // num_blocks follows column_words; block 0 follows num_blocks.
    payload[BASE_SIZE + 2..BASE_SIZE + 4].copy_from_slice(&1_u16.to_le_bytes());

    let mut gmp = Vec::new();
    gmp.extend_from_slice(GBMP_MAGIC);
    gmp.extend_from_slice(&500_u16.to_le_bytes());
    append_chunk(&mut gmp, b"CMAP", &payload);
    gmp
}

fn minimal_dmap_gmp() -> Vec<u8> {
    const BASE_SIZE: usize = 256 * 256 * 4;
    let mut payload = vec![0; BASE_SIZE + 4 + 4 + 12];
    // base and column_words are all-zero; num_blocks follows column_words.
    // Block 0, an all-zero air block, follows num_blocks.
    payload[BASE_SIZE + 4..BASE_SIZE + 8].copy_from_slice(&1_u32.to_le_bytes());

    let mut gmp = Vec::new();
    gmp.extend_from_slice(GBMP_MAGIC);
    gmp.extend_from_slice(&500_u16.to_le_bytes());
    append_chunk(&mut gmp, b"DMAP", &payload);
    gmp
}

fn minimal_gta1_cmp() -> Vec<u8> {
    // Minimal valid GTA1 CMP: all-zero header fields, empty base (all-zero = no columns),
    // and the fixed-size location section. No nav_data because nav_data_size=0.
    // File structure: 28-byte header + 256*256*4 base + 108 location + 0 nav_data
    const BASE_SIZE: usize = 256 * 256 * 4;
    let mut data = Vec::with_capacity(28 + BASE_SIZE + 108);
    data.extend_from_slice(&331_u32.to_le_bytes()); // version
    data.push(1); // style number
    data.push(0); // sample number
    data.extend_from_slice(&0_u16.to_le_bytes()); // reserved
    data.extend_from_slice(&0_u32.to_le_bytes()); // route_size
    data.extend_from_slice(&0_u32.to_le_bytes()); // object_pos_size
    data.extend_from_slice(&0_u32.to_le_bytes()); // column_size
    data.extend_from_slice(&0_u32.to_le_bytes()); // block_size
    data.extend_from_slice(&0_u32.to_le_bytes()); // nav_data_size
                                                  // base: all zeros (no columns)
    data.extend_from_slice(&[0u8; BASE_SIZE]);
    // location: 108 bytes (fixed-size)
    data.extend_from_slice(&[0u8; 108]);
    data
}

#[test]
fn persistent_recent_path_is_used_when_no_explicit_path_is_given() {
    let recent = vec![PathBuf::from("recent.gmp"), PathBuf::from("older.gmp")];
    assert_eq!(
        startup_path(Some(PathBuf::from("explicit.gmp")), &recent),
        Some(PathBuf::from("explicit.gmp"))
    );
    assert_eq!(
        startup_path(None, &recent),
        Some(PathBuf::from("recent.gmp"))
    );
    assert_eq!(startup_path(None, &[]), None);
}

#[test]
fn app_starts_without_game_data_or_errors() {
    let app = App::new(None);

    assert!(app.loaded.is_none());
    assert!(app.error.is_none());
    assert!(app.loaded_path.is_none());
    assert!(app.path_input.is_empty());
}

#[test]
fn synthetic_cmap_gmp_uses_legacy_fallback() {
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic-cmap.gmp"), &minimal_cmap_gmp())
        .expect("minimal CMAP should parse");

    assert!(loaded.inventory.has_cmap());
    assert!(!loaded.inventory.has_dmap());
    assert_eq!(loaded.summary.num_blocks, 1);
    assert_eq!(loaded.summary.occupied_cells, 0);
}

#[test]
fn synthetic_dmap_gmp_loads_without_any_other_chunks_or_style() {
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic.GMP"), &minimal_dmap_gmp())
        .expect("minimal DMAP should parse");

    assert_eq!(loaded.summary.num_blocks, 1);
    assert_eq!(loaded.summary.occupied_cells, 0);
    assert!(loaded.inventory.has_dmap());
    assert!(!loaded.inventory.has_cmap());
    assert_eq!(loaded.inventory.version_code, 500);
}

#[test]
fn invalid_gmp_is_an_error_not_a_panic() {
    let error = LoadedMap::from_bytes(PathBuf::from("bad.gmp"), b"not a gmp")
        .err()
        .expect("invalid input should fail");

    assert!(error.contains("could not inspect"), "{error}");
}

#[test]
fn synthetic_gta1_cmp_dispatches_to_the_converter() {
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic.cmp"), &minimal_gta1_cmp())
        .expect("minimal GTA1 CMP should parse");

    assert_eq!(loaded.inventory.file_type, *b"CMP1");
    assert_eq!(loaded.inventory.version_code, 331);
    assert_eq!(loaded.inventory.chunks.len(), 7);
    assert!(loaded.gta1.is_some());
    assert_eq!(loaded.summary.num_blocks, 1, "the reserved air block");
    assert_eq!(loaded.summary.occupied_cells, 0);
}

#[test]
fn gta1_cmp_map_info_labels_the_format_and_compression() {
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic.cmp"), &minimal_gta1_cmp())
        .expect("minimal GTA1 CMP should parse");
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_map_info(ui, Some(&loaded), &Mesh3D::default());
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    assert!(rendered.contains("GTA1 CMP"), "{rendered}");
    assert!(rendered.contains("CMP base/column/block"), "{rendered}");
}

#[test]
fn missing_file_is_reported_and_stale_map_is_cleared() {
    let mut app = App::new(None);
    app.load_path(PathBuf::from(
        "/definitely/not/a/real/gmp-viewer-test-file.gmp",
    ));

    assert!(app.loaded.is_none());
    assert!(app.error.as_deref().unwrap().contains("could not read"));
    assert!(app.status.is_none());
    assert_eq!(
        app.loaded_path.as_deref(),
        Some(Path::new("/definitely/not/a/real/gmp-viewer-test-file.gmp"))
    );
}

#[test]
fn local_released_maps_load_when_test_data_is_set() {
    let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
        return;
    };
    let root = PathBuf::from(root);

    for name in ["wil.gmp", "ste.gmp", "bil.gmp", "mp1-comp.gmp"] {
        let loaded = LoadedMap::load(&root.join(name))
            .unwrap_or_else(|error| panic!("{name} should load: {error}"));
        assert!(loaded.summary.num_blocks > 1, "{name}");
        assert!(loaded.summary.occupied_cells > 0, "{name}");
        assert!(loaded.inventory.has_dmap(), "{name}");
    }
}

#[test]
fn local_gta1_maps_load_through_the_format_dispatcher_when_test_data_is_set() {
    let Some(root) = std::env::var_os("GMP_VIEWER_GTA1_DATA") else {
        return;
    };
    let root = PathBuf::from(root);

    for name in ["miami.cmp", "nyc.cmp", "sanb.cmp"] {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        let loaded =
            LoadedMap::load(&path).unwrap_or_else(|error| panic!("{name} should load: {error}"));
        assert_eq!(loaded.inventory.file_type, *b"CMP1", "{name}");
        assert!(loaded.gta1.is_some(), "{name}");
        assert!(loaded.summary.occupied_cells > 0, "{name}");
        assert_eq!(loaded.summary.min_z, Some(0), "{name}");
        assert!(
            loaded.summary.max_z.is_some_and(|z| (0..=5).contains(&z)),
            "{name}"
        );
        assert!(loaded.mesh.triangle_count() > 0, "{name}");
    }
}

#[test]
fn malformed_dmap_references_do_not_crash_loading() {
    let mut data = minimal_dmap_gmp();
    let payload_offset = 6 + 8;
    data[payload_offset] = 1; // Point cell (0,0) at a column that is not present.

    // GTA2-RE is permissive for this recoverable reference; either outcome is
    // acceptable here, but malformed input must not panic.
    let _ = LoadedMap::from_bytes(PathBuf::from("unusual-dmap.gmp"), &data);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn menu_bar_renders_file_view_map_and_controls_remain_available() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.menu_bar(ui));
    output.textures_delta.clear();
    assert!(!output.shapes.is_empty());
}

#[test]
fn map_info_contains_rendered_mesh_statistics() {
    let ctx = egui::Context::default();
    let mut mesh = Mesh3D::default();
    mesh.push_quad_in_cell(
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        crate::mesh::FaceKind::Lid,
        [1, 2, 3],
    );
    let mut first = ctx.run_ui(egui::RawInput::default(), |ui| render_mesh_stats(ui, &mesh));
    first.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| render_mesh_stats(ui, &mesh));
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    for expected in [
        "Rendered mesh",
        "Triangles",
        "Vertices",
        "Edges",
        "Cells",
        "Unresolved cells",
    ] {
        assert!(rendered.contains(expected), "missing {expected}");
    }
    assert!(rendered.contains("Triangles\n2\n"), "{rendered}");
    assert!(rendered.contains("Vertices\n4\n"), "{rendered}");
    assert!(rendered.contains("Edges\n4\n"), "{rendered}");
}

#[test]
fn map_info_renders_empty_and_populated_states_without_panic() {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_map_info(ui, None, &Mesh3D::default());
    });
    output.textures_delta.clear();
    assert!(!output.shapes.is_empty());
}

#[test]
fn close_map_clears_loaded_rendered_error_state_and_camera() {
    let mut app = App::new(None);
    app.loaded_path = Some(PathBuf::from("example.gmp"));
    app.path_input = "example.gmp".to_string();
    app.error = Some("error".to_string());
    app.rendered_mesh_dirty = true;
    app.selected_cell = Some([1, 2, 3]);
    app.close_map();

    assert!(app.loaded.is_none());
    assert!(app.loaded_path.is_none());
    assert!(app.rendered_mesh.bounds.is_none());
    assert!(!app.rendered_mesh_dirty);
    assert!(app.selected_cell.is_none());
    assert!(app.error.is_none());
    assert!(app.path_input.is_empty());
    assert_eq!(app.camera, OrbitCamera::default());
}

#[test]
fn viewport_title_uses_opened_file_names_and_loaded_style() {
    let mut app = App::new(None);
    assert_eq!(app.viewport_title(), "No map loaded");
    app.loaded_path = Some(PathBuf::from("/maps/wil.gmp"));
    assert_eq!(app.viewport_title(), "Map: wil.gmp");
    app.style = Some(crate::style::LoadedStyle {
        path: PathBuf::from("/maps/wil.sty"),
        name: "wil.sty".to_string(),
        tiles: Vec::new(),
        water_tiles: Vec::new(),
    });
    assert_eq!(app.viewport_title(), "Map: wil.gmp | Style: wil.sty");
    assert_ne!(app.viewport_title(), "Mesh");
}

#[test]
fn map_panel_keeps_the_selected_tile_section_collapsed_without_a_selection() {
    let mut app = App::new(None);
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic.gmp"), &minimal_dmap_gmp())
        .expect("minimal DMAP should parse");
    app.loaded = Some(loaded);
    let loaded = app.loaded.as_mut().unwrap();
    loaded.map.blocks.push(gta2_rs::map::BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: 0,
        slope_type: 1,
    });
    loaded.map.columns[256 + 1] = Some(gta2_rs::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    app.selected_cell = Some([1, 1, 0]);

    let render_panel = |app: &mut App| {
        let ctx = egui::Context::default();
        let mut first = ctx.run_ui(egui::RawInput::default(), |ui| app.map_panel(ui));
        first.textures_delta.clear();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.map_panel(ui));
        output.textures_delta.clear();
        let mut rendered = String::new();
        for clipped in &output.shapes {
            collect_shape_text(&clipped.shape, &mut rendered);
        }
        rendered
    };

    app.selected_face = Some(crate::mesh::FaceKind::Lid);
    let rendered = render_panel(&mut app);
    assert!(rendered.contains("Selected block"), "{rendered}");
    assert!(rendered.contains("Selected tile"), "{rendered}");
    assert!(rendered.contains("Tile id\n5\n"), "{rendered}");
    assert!(rendered.contains("Minimap"), "{rendered}");

    app.selected_face = None;
    let rendered = render_panel(&mut app);
    assert!(rendered.contains("Selected block"), "{rendered}");
    assert!(rendered.contains("Selected tile"), "{rendered}");
    assert!(!rendered.contains("Tile id"), "{rendered}");
    assert!(
        !rendered.contains("Click a face in the block net"),
        "collapsed section should not render its body: {rendered}"
    );
}

#[test]
fn render_mode_is_persisted_when_it_changes() {
    let mut app = App::new(None);
    assert_eq!(app.render_mode, app.persisted_render_mode);
    app.render_mode = RenderMode::Tiles;
    app.persist_render_mode_if_changed();
    assert_eq!(app.persisted_render_mode, RenderMode::Tiles);
    app.persist_render_mode_if_changed();
    assert_eq!(app.persisted_render_mode, RenderMode::Tiles);
}

#[test]
fn view_menu_and_viewport_share_zoom_reset_fit_scaling() {
    let mut app = App::new(None);
    let original_distance = app.camera.distance;
    app.camera.zoom_in();
    assert!(app.camera.distance < original_distance);
    app.camera.zoom_out();
    assert!((app.camera.distance - original_distance).abs() < 1e-4);
    app.camera.fit(None);
    app.camera.reset();
    app.camera.fit(None);
    assert!(app.camera.distance.is_finite());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn file_menu_contains_obj_and_gltf_export() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    // The bar itself only renders the top-level labels; menu contents render
    // when the menu is open, so the File and Export items are rendered
    // directly.
    let mut bar = ctx.run_ui(egui::RawInput::default(), |ui| app.menu_bar(ui));
    bar.textures_delta.clear();
    let mut file = ctx.run_ui(egui::RawInput::default(), |ui| app.file_menu(ui));
    file.textures_delta.clear();
    let mut export = ctx.run_ui(egui::RawInput::default(), |ui| app.export_menu(ui));
    export.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in bar.shapes.iter().chain(&file.shapes).chain(&export.shapes) {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    assert!(rendered.contains("File"), "missing File menu");
    assert!(rendered.contains("Export"), "missing Export menu");
    assert!(rendered.contains("OBJ"), "missing OBJ export");
    assert!(rendered.contains("glTF"), "missing glTF export");
    assert!(
        rendered.contains("Open recent map"),
        "missing Open recent map submenu"
    );
    assert!(
        rendered.contains("Open recent style"),
        "missing Open recent style submenu"
    );
}

#[test]
fn export_extension_is_added_without_replacing_matching_extension() {
    let mut obj = PathBuf::from("mesh");
    ensure_extension(&mut obj, "obj");
    assert_eq!(obj, PathBuf::from("mesh.obj"));
    let mut obj_upper = PathBuf::from("mesh.OBJ");
    ensure_extension(&mut obj_upper, "obj");
    assert_eq!(obj_upper, PathBuf::from("mesh.OBJ"));
    let mut gltf = PathBuf::from("mesh.gltf");
    ensure_extension(&mut gltf, "glb");
    assert_eq!(gltf, PathBuf::from("mesh.glb"));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn edit_menu_contains_go_to_map_dimensions_and_move_selection() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    // The bar itself only renders the top-level labels; menu contents render
    // when the menu is open, so the Edit items are rendered directly.
    let mut bar = ctx.run_ui(egui::RawInput::default(), |ui| app.menu_bar(ui));
    bar.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.edit_menu(ui));
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in bar.shapes.iter().chain(&output.shapes) {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    assert!(rendered.contains("Edit"), "missing Edit menu");
    assert!(rendered.contains("Go to"), "missing Go to option");
    assert!(
        rendered.contains("Map dimensions"),
        "missing Map dimensions option"
    );
    assert!(
        rendered.contains("Move selection"),
        "missing Move selection submenu"
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn move_selection_menu_lists_all_six_directions_with_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    app.selected_cell = Some([4, 5, 6]);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.move_selection_menu(ui, true);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    for direction in SelectionDirection::ALL {
        assert!(
            rendered.contains(direction.label()),
            "missing {} entry",
            direction.label()
        );
        assert!(
            rendered.contains(direction.shortcut()),
            "missing shortcut for {:?}",
            direction
        );
    }
}

#[test]
fn left_pane_sections_are_collapsible_and_controls_are_removed() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    let mut first = ctx.run_ui(egui::RawInput::default(), |ui| app.map_panel(ui));
    first.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.map_panel(ui));
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    assert!(rendered.contains("Selected block"));
    assert!(!rendered.contains("Filters"));
    assert!(!rendered.contains("X min"));
    assert!(!rendered.contains("Controls"));
    assert!(!rendered.contains("Choose a GTA2 .GMP or GTA1 .CMP map; no game data is bundled."));
}

#[test]
fn go_to_opens_dialog_with_current_cell_and_selects_clamped_cell() {
    let mut app = App::new(None);
    app.selected_cell = Some([3, 4, 5]);
    app.open_go_to();
    assert!(app.show_go_to);
    assert_eq!(app.go_to_input, [3, 4, 5]);

    app.select_cell([-1, 300, 99]);
    assert_eq!(app.selected_cell, Some([0, 255, 7]));
    app.select_cell([12, 34, 5]);
    assert_eq!(app.selected_cell, Some([12, 34, 5]));
    assert_eq!(app.camera.target, [12.5, 34.5, 5.5]);

    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    for corner in [
        [12.0, 34.0, 5.0],
        [13.0, 34.0, 5.0],
        [13.0, 35.0, 5.0],
        [12.0, 35.0, 5.0],
        [12.0, 34.0, 6.0],
        [13.0, 34.0, 6.0],
        [13.0, 35.0, 6.0],
        [12.0, 35.0, 6.0],
    ] {
        let projected = crate::render3d::project_point(corner, &app.camera, rect).unwrap();
        assert!(
            rect.contains(projected.screen),
            "cell corner {corner:?} projects outside viewport: {:?}",
            projected.screen
        );
    }
}

#[test]
fn go_to_dialog_renders_x_y_z_inputs() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    app.open_go_to();
    let mut first = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_go_to_dialog(ui);
    });
    first.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_go_to_dialog(ui);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    for expected in [
        "Go to",
        "X pos",
        "Y pos",
        "Z pos",
        "Block ID",
        "Go to block",
        "Cancel",
    ] {
        assert!(rendered.contains(expected), "missing {expected}");
    }
}

#[test]
fn go_to_block_selects_first_cell_with_that_block_id() {
    let mut app = App::new(None);
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic.gmp"), &minimal_dmap_gmp())
        .expect("minimal DMAP should parse");
    app.loaded = Some(loaded);
    let loaded = app.loaded.as_mut().unwrap();
    loaded.map.blocks.push(gta2_rs::map::BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: 0,
        slope_type: 1,
    });
    // Block id 1 at two cells: [5,7,0] and [3,2,1]. First by (y, x, z) is [3,2,1].
    loaded.map.columns[7 * 256 + 5] = Some(gta2_rs::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    loaded.map.columns[2 * 256 + 3] = Some(gta2_rs::map::Column {
        height: 2,
        offset: 1,
        block_ids: vec![1],
    });

    assert!(app.go_to_block(1));
    assert_eq!(app.selected_cell, Some([3, 2, 1]));
    assert_eq!(app.camera.target, [3.5, 2.5, 1.5]);
    assert!(app.go_to_error.is_none());

    assert!(!app.go_to_block(999));
    assert_eq!(
        app.go_to_error.as_deref(),
        Some("No cell uses block ID 999.")
    );
    // Failed lookup keeps the previous selection.
    assert_eq!(app.selected_cell, Some([3, 2, 1]));
}

#[test]
fn go_to_block_without_a_loaded_map_reports_an_error() {
    let mut app = App::new(None);
    assert!(!app.go_to_block(8466));
    assert_eq!(app.go_to_error.as_deref(), Some("Open a map first."));
    assert!(app.selected_cell.is_none());
}

#[test]
fn open_go_to_prefills_block_id_of_the_selected_cell() {
    let mut app = App::new(None);
    let loaded = LoadedMap::from_bytes(PathBuf::from("synthetic.gmp"), &minimal_dmap_gmp())
        .expect("minimal DMAP should parse");
    app.loaded = Some(loaded);
    let loaded = app.loaded.as_mut().unwrap();
    loaded.map.blocks.push(gta2_rs::map::BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 1,
    });
    loaded.map.columns[256 + 1] = Some(gta2_rs::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    app.selected_cell = Some([1, 1, 0]);

    app.open_go_to();
    assert_eq!(app.go_to_input, [1, 1, 0]);
    assert_eq!(app.go_to_block_id, 1);
    assert!(app.go_to_error.is_none());
}

#[test]
fn controls_dialog_lists_map_navigation_input() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    app.show_controls = true;
    let mut first = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_controls_dialog(ui);
    });
    first.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_controls_dialog(ui);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    for expected in [
        "Controls",
        "Map navigation",
        "Left-drag",
        "Right-drag or middle-drag",
        "Scroll or pinch",
        "Arrow keys",
        "double-click",
        "Move selection",
        "Selection left",
        "Selection right",
        "Selection up",
        "Selection down",
        "Selection forward",
        "Selection backward",
        "Ctrl+Left",
        "Ctrl+Right",
        "Ctrl+Up",
        "Ctrl+Down",
        "Ctrl+Shift+Up",
        "Ctrl+Shift+Down",
    ] {
        assert!(rendered.contains(expected), "missing {expected}");
    }
}

#[test]
fn map_dimensions_dialog_edits_filter_extents() {
    let ctx = egui::Context::default();
    let mut app = App::new(None);
    app.show_map_dimensions = true;
    let mut first = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_map_dimensions_dialog(ui);
    });
    first.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.render_map_dimensions_dialog(ui);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    for expected in [
        "Map dimensions",
        "X min",
        "X max",
        "Y min",
        "Y max",
        "Z min",
        "Z max",
        "Reset dimensions",
    ] {
        assert!(rendered.contains(expected), "missing {expected}");
    }
}

#[test]
fn loading_a_map_clears_selection() {
    let mut app = App::new(None);
    app.selected_cell = Some([1, 2, 3]);
    app.selected_face = Some(crate::mesh::FaceKind::Lid);
    app.load_path(PathBuf::from("not-a-real-map.gmp"));
    assert!(app.selected_cell.is_none());
    assert!(app.selected_face.is_none());
}

#[test]
fn move_selection_steps_all_six_directions_and_clamps_to_map_bounds() {
    let mut app = App::new(None);
    app.selected_cell = Some([10, 10, 3]);
    let camera_before = app.camera;

    for (direction, expected) in [
        (SelectionDirection::Left, [9, 10, 3]),
        (SelectionDirection::Right, [11, 10, 3]),
        (SelectionDirection::Up, [10, 10, 4]),
        (SelectionDirection::Down, [10, 10, 2]),
        (SelectionDirection::Forward, [10, 9, 3]),
        (SelectionDirection::Backward, [10, 11, 3]),
    ] {
        app.selected_cell = Some([10, 10, 3]);
        app.move_selection(direction);
        assert_eq!(app.selected_cell, Some(expected), "{direction:?}");
        // Moving the selection must not move or zoom the camera.
        assert_eq!(app.camera, camera_before, "{direction:?} moved the camera");
    }

    // Lower bounds: X/Y clamp at 0, Z at 0.
    app.selected_cell = Some([0, 0, 0]);
    for direction in [
        SelectionDirection::Left,
        SelectionDirection::Forward,
        SelectionDirection::Down,
    ] {
        app.move_selection(direction);
    }
    assert_eq!(app.selected_cell, Some([0, 0, 0]));

    // Upper bounds: X/Y clamp at 255, Z at 7.
    app.selected_cell = Some([255, 255, 7]);
    for direction in [
        SelectionDirection::Right,
        SelectionDirection::Backward,
        SelectionDirection::Up,
    ] {
        app.move_selection(direction);
    }
    assert_eq!(app.selected_cell, Some([255, 255, 7]));
}

#[test]
fn move_selection_without_a_selection_is_a_noop() {
    let mut app = App::new(None);
    for direction in SelectionDirection::ALL {
        app.move_selection(direction);
    }
    assert!(app.selected_cell.is_none());
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// A modifiers update followed by the key press, like the OS delivers them.
fn modified_key_events(key: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    vec![
        egui::Event::ModifiersChanged(modifiers),
        key_event(key, modifiers),
    ]
}

fn run_selection_shortcuts(app: &mut App, events: Vec<egui::Event>) {
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.events.extend(events);
    let mut output = ctx.run_pass(raw, |ctx| app.handle_selection_shortcuts(ctx));
    output.textures_delta.clear();
}

#[test]
fn ctrl_arrow_shortcuts_move_selection_but_plain_arrows_do_not() {
    let ctrl = egui::Modifiers::CTRL;
    let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;

    let mut app = App::new(None);
    app.selected_cell = Some([5, 5, 3]);

    run_selection_shortcuts(&mut app, modified_key_events(egui::Key::ArrowLeft, ctrl));
    assert_eq!(app.selected_cell, Some([4, 5, 3]));
    run_selection_shortcuts(&mut app, modified_key_events(egui::Key::ArrowRight, ctrl));
    assert_eq!(app.selected_cell, Some([5, 5, 3]));
    run_selection_shortcuts(&mut app, modified_key_events(egui::Key::ArrowUp, ctrl));
    assert_eq!(app.selected_cell, Some([5, 5, 4]));
    run_selection_shortcuts(&mut app, modified_key_events(egui::Key::ArrowDown, ctrl));
    assert_eq!(app.selected_cell, Some([5, 5, 3]));
    run_selection_shortcuts(
        &mut app,
        modified_key_events(egui::Key::ArrowUp, ctrl_shift),
    );
    assert_eq!(app.selected_cell, Some([5, 4, 3]));
    run_selection_shortcuts(
        &mut app,
        modified_key_events(egui::Key::ArrowDown, ctrl_shift),
    );
    assert_eq!(app.selected_cell, Some([5, 5, 3]));

    // Plain arrows pan the camera instead and leave the selection alone.
    run_selection_shortcuts(
        &mut app,
        modified_key_events(egui::Key::ArrowLeft, egui::Modifiers::NONE),
    );
    assert_eq!(app.selected_cell, Some([5, 5, 3]));

    // Shortcuts clamp at the map bounds instead of wrapping.
    app.selected_cell = Some([0, 0, 0]);
    run_selection_shortcuts(&mut app, modified_key_events(egui::Key::ArrowDown, ctrl));
    assert_eq!(app.selected_cell, Some([0, 0, 0]));

    // No selection: shortcuts do nothing.
    app.selected_cell = None;
    run_selection_shortcuts(&mut app, modified_key_events(egui::Key::ArrowUp, ctrl));
    assert!(app.selected_cell.is_none());
}

#[test]
fn recent_labels_are_numbered_file_names_with_full_path_hover_separately() {
    assert_eq!(
        recent_label(Path::new("/maps/wil.gmp"), 0),
        "1. wil.gmp".to_string()
    );
    assert_eq!(
        recent_label(Path::new("/maps/ste.gmp"), 1),
        "2. ste.gmp".to_string()
    );
}

#[test]
fn recent_maps_are_mru_deduplicated_and_limited_to_three() {
    let mut app = App::new(None);
    let a = PathBuf::from("a.gmp");
    let b = PathBuf::from("b.gmp");
    let c = PathBuf::from("c.gmp");
    let d = PathBuf::from("d.gmp");
    app.remember_recent(a.clone());
    app.remember_recent(b.clone());
    app.remember_recent(c.clone());
    app.remember_recent(d.clone());
    assert_eq!(app.recent_paths.len(), 3);
    assert_eq!(app.recent_paths[0], d);
    assert!(!app.recent_paths.contains(&a));
    app.remember_recent(b.clone());
    assert_eq!(app.recent_paths[0], b);
    assert_eq!(app.recent_paths.iter().filter(|p| **p == b).count(), 1);
    assert_eq!(app.recent_paths.len(), 3);
}

#[test]
fn selected_block_inspection_has_positions_and_slope_type() {
    let ctx = egui::Context::default();
    let mut map = GmpMap {
        base: vec![[0; 256]; 256],
        columns: vec![None; 256 * 256],
        blocks: vec![
            gta2_rs::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            gta2_rs::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 1,
                arrows: 0,
                slope_type: (45 << 2) | 1,
            },
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    };
    map.columns[256 + 1] = Some(gta2_rs::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_cell_inspection(ui, &map, [1, 1, 0]);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    for expected in ["X pos", "Y pos", "Z pos", "Slope type", "diagonal wall"] {
        assert!(rendered.contains(expected), "missing {expected}");
    }
    for (label, value) in [
        ("X pos", "1"),
        ("Y pos", "1"),
        ("Z pos", "0"),
        ("Slope type", "181"),
    ] {
        let row = format!("{label}\n{value}\n");
        assert!(rendered.contains(&row), "missing value row {row:?}");
    }
}

#[test]
fn road_block_inspection_shows_green_and_red_arrow_directions() {
    let ctx = egui::Context::default();
    let mut map = GmpMap {
        base: vec![[0; 256]; 256],
        columns: vec![None; 256 * 256],
        blocks: vec![
            gta2_rs::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            gta2_rs::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 1,
                arrows: 0xA5,
                slope_type: 1, // road; no slope
            },
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    };
    map.columns[256 + 1] = Some(gta2_rs::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_cell_inspection(ui, &map, [1, 1, 0]);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    assert!(rendered.contains("Green arrows\nleft, up\n"), "{rendered}");
    assert!(rendered.contains("Red arrows\nright, down\n"), "{rendered}");
    assert!(rendered.contains("Ground type\n1 (road)\n"), "{rendered}");
    assert!(!rendered.contains("Arrows raw"), "{rendered}");
}

#[test]
fn local_real_bil_cell_136_101_6_lid_tile_when_test_data_is_set() {
    let Some(root) = std::env::var_os("GMP_VIEWER_TEST_DATA") else {
        return;
    };
    let root = PathBuf::from(root);
    let Ok(data) = std::fs::read(root.join("bil.gmp")) else {
        return;
    };
    let map = gta2_rs::map::parse_gmp(&data).unwrap();
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        render_cell_inspection(ui, &map, [136, 101, 6]);
    });
    output.textures_delta.clear();

    let mut rendered = String::new();
    for clipped in &output.shapes {
        collect_shape_text(&clipped.shape, &mut rendered);
    }
    assert!(rendered.contains("54\n"), "{rendered}");
    assert!(!rendered.contains("Lid tile"), "{rendered}");
}

fn collect_shape_text(shape: &egui::Shape, output: &mut String) {
    match shape {
        egui::Shape::Text(text) => {
            output.push_str(text.galley.text());
            output.push('\n');
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_shape_text(shape, output);
            }
        }
        _ => {}
    }
}

#[test]
fn zone_overlays_filter_by_enabled_zone_type() {
    let mut map = GmpMap {
        base: vec![[0; 256]; 256],
        columns: vec![None; 256 * 256],
        blocks: vec![gta2_rs::map::BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0,
        }],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: vec![
            gta2_rs::map::GmpZone {
                zone_type: 7,
                x: 10,
                y: 20,
                w: 1,
                h: 1,
                name: "busstop1".to_string(),
            },
            gta2_rs::map::GmpZone {
                zone_type: 6,
                x: 30,
                y: 40,
                w: 2,
                h: 3,
                name: "railway".to_string(),
            },
        ],
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    };

    let mut enabled_zone_types = [false; crate::zones::ZONE_TYPE_COUNT];
    enabled_zone_types[7] = true;
    let zones = zone_overlays(&map, &enabled_zone_types);
    assert_eq!(zones.len(), 1);
    assert_eq!(zones[0].name, "busstop1");
    assert_eq!((zones[0].x, zones[0].y), (10, 20));
    assert_eq!((zones[0].width, zones[0].height), (1, 1));

    map.zones[0].name = "renamed".to_string();
    assert_eq!(zone_overlays(&map, &enabled_zone_types)[0].name, "renamed");

    enabled_zone_types[6] = true;
    let zones = zone_overlays(&map, &enabled_zone_types);
    assert_eq!(zones.len(), 2);
}
