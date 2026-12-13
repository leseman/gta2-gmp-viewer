//! Native macOS menu bar.
//!
//! Filters and map dimensions open as egui dialogs. Native menus dispatch the
//! same actions as the in-window fallback; **Map → Show map info** opens the
//! existing renderer.

#![cfg(target_os = "macos")]

use muda::{
    accelerator::{Accelerator, Code, Modifiers},
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeMenuAction {
    OpenMap,
    OpenStyle,
    OpenRecent(usize),
    ClearRecent,
    OpenRecentStyle(usize),
    ClearRecentStyles,
    GoTo,
    MapDimensions,
    MoveSelection(crate::app::SelectionDirection),
    ExportObj,
    ExportGltf,
    CloseMap,
    ReloadMap,
    ZoomIn,
    ZoomOut,
    Fit,
    Reset,
    RenderWireframe,
    RenderSolid,
    RenderTiles,
    RenderTopDown,
    ToggleAnimations,
    ToggleZone(u8),
    ToggleMarker(usize),
    ToggleRoutes,
    ShowMapInfo,
    Controls,
}

struct MarkerMenuItem {
    id: MenuId,
    index: usize,
    item: CheckMenuItem,
}

struct ZoneMenuItem {
    id: MenuId,
    zone_type: u8,
    item: CheckMenuItem,
}

pub struct NativeMenu {
    _menu: Menu,
    open_map: MenuId,
    open_style: MenuId,
    open_recent: [MenuId; 3],
    open_recent_items: [MenuItem; 3],
    clear_recent: MenuId,
    clear_recent_item: MenuItem,
    open_recent_style: [MenuId; 3],
    open_recent_style_items: [MenuItem; 3],
    clear_recent_styles: MenuId,
    clear_recent_styles_item: MenuItem,
    go_to: MenuId,
    map_dimensions: MenuId,
    /// Ids of the **Move selection** items, in `SelectionDirection::ALL` order.
    move_selection: [MenuId; 6],
    export_obj: MenuId,
    export_gltf: MenuId,
    close_map: MenuId,
    reload_map: MenuId,
    zoom_in: MenuId,
    zoom_out: MenuId,
    fit: MenuId,
    reset: MenuId,
    render_wireframe: MenuId,
    render_wireframe_item: CheckMenuItem,
    render_solid: MenuId,
    render_solid_item: CheckMenuItem,
    render_tiles: MenuId,
    render_tiles_item: CheckMenuItem,
    render_top_down: MenuId,
    render_top_down_item: CheckMenuItem,
    animations: MenuId,
    animations_item: CheckMenuItem,
    zones: Vec<ZoneMenuItem>,
    markers_menu: Option<Submenu>,
    markers: Vec<MarkerMenuItem>,
    routes_item: Option<CheckMenuItem>,
    routes_id: Option<MenuId>,
    show_map_info: MenuId,
    controls: MenuId,
}

impl NativeMenu {
    pub fn install() -> Result<Self, String> {
        let command = Modifiers::META;

        let open_map = MenuItem::new(
            "Open map…",
            true,
            Some(Accelerator::new(command, Code::KeyO)),
        );
        let close_map = MenuItem::new(
            "Close map",
            true,
            Some(Accelerator::new(command, Code::KeyW)),
        );
        let reload_map = MenuItem::new(
            "Reload map",
            true,
            Some(Accelerator::new(command, Code::KeyR)),
        );

        let open_style = MenuItem::new("Open Style…", true, None);

        let zoom_in = MenuItem::new(
            "Zoom in",
            true,
            Some(Accelerator::new(command, Code::Equal)),
        );
        let zoom_out = MenuItem::new(
            "Zoom out",
            true,
            Some(Accelerator::new(command, Code::Minus)),
        );
        let fit = MenuItem::new("Fit", true, Some(Accelerator::new(command, Code::Digit1)));
        let reset = MenuItem::new("Reset", true, Some(Accelerator::new(command, Code::Digit0)));

        let go_to = MenuItem::new("Go to", true, None);
        let map_dimensions = MenuItem::new(
            "Map dimensions",
            true,
            Some(Accelerator::new(command, Code::KeyD)),
        );

        let ctrl = Modifiers::CONTROL;
        let ctrl_shift = Modifiers::CONTROL | Modifiers::SHIFT;
        let move_items = crate::app::SelectionDirection::ALL.map(|direction| {
            let (modifiers, code) = match direction {
                crate::app::SelectionDirection::Left => (ctrl, Code::ArrowLeft),
                crate::app::SelectionDirection::Right => (ctrl, Code::ArrowRight),
                crate::app::SelectionDirection::Up => (ctrl, Code::ArrowUp),
                crate::app::SelectionDirection::Down => (ctrl, Code::ArrowDown),
                crate::app::SelectionDirection::Forward => (ctrl_shift, Code::ArrowUp),
                crate::app::SelectionDirection::Backward => (ctrl_shift, Code::ArrowDown),
            };
            MenuItem::new(
                direction.label(),
                true,
                Some(Accelerator::new(modifiers, code)),
            )
        });
        let move_item_refs = move_items
            .iter()
            .map(|item| item as &dyn muda::IsMenuItem)
            .collect::<Vec<_>>();
        let move_selection_menu = Submenu::with_items("Move selection", true, &move_item_refs)
            .map_err(|error| format!("could not create Move selection menu: {error}"))?;

        let export_obj = MenuItem::new(crate::mesh_export::ExportFormat::Obj.label(), true, None);
        let export_gltf = MenuItem::new(crate::mesh_export::ExportFormat::Gltf.label(), true, None);

        let show_map_info = MenuItem::new(
            "Show map info",
            true,
            Some(Accelerator::new(command, Code::KeyI)),
        );
        let controls = MenuItem::new(
            "Controls",
            true,
            Some(Accelerator::new(command, Code::Slash)),
        );

        let open_map_id = open_map.id().clone();
        let open_style_id = open_style.id().clone();
        let close_map_id = close_map.id().clone();
        let reload_map_id = reload_map.id().clone();
        let zoom_in_id = zoom_in.id().clone();
        let zoom_out_id = zoom_out.id().clone();
        let fit_id = fit.id().clone();
        let reset_id = reset.id().clone();
        let show_map_info_id = show_map_info.id().clone();
        let controls_id = controls.id().clone();

        let recent_items = [
            MenuItem::new("Recent 1", false, None),
            MenuItem::new("Recent 2", false, None),
            MenuItem::new("Recent 3", false, None),
        ];
        let recent_ids = [
            recent_items[0].id().clone(),
            recent_items[1].id().clone(),
            recent_items[2].id().clone(),
        ];
        let clear_recent = MenuItem::new("Clear recent maps", false, None);
        let clear_recent_id = clear_recent.id().clone();
        let recent_separator = PredefinedMenuItem::separator();
        let recent_style_items = [
            MenuItem::new("Recent 1", false, None),
            MenuItem::new("Recent 2", false, None),
            MenuItem::new("Recent 3", false, None),
        ];
        let recent_style_ids = [
            recent_style_items[0].id().clone(),
            recent_style_items[1].id().clone(),
            recent_style_items[2].id().clone(),
        ];
        let clear_recent_styles = MenuItem::new("Clear recent styles", false, None);
        let clear_recent_styles_id = clear_recent_styles.id().clone();
        let go_to_id = go_to.id().clone();
        let map_dimensions_id = map_dimensions.id().clone();
        let move_selection_ids = move_items.each_ref().map(|item| item.id().clone());
        let export_obj_id = export_obj.id().clone();
        let export_gltf_id = export_gltf.id().clone();
        let open_recent = Submenu::with_items(
            "Open recent map",
            true,
            &[
                &recent_items[0],
                &recent_items[1],
                &recent_items[2],
                &recent_separator,
                &clear_recent,
            ],
        )
        .map_err(|error| format!("could not create Open recent map menu: {error}"))?;
        let open_recent_style = Submenu::with_items(
            "Open recent style",
            true,
            &[
                &recent_style_items[0],
                &recent_style_items[1],
                &recent_style_items[2],
                &PredefinedMenuItem::separator(),
                &clear_recent_styles,
            ],
        )
        .map_err(|error| format!("could not create Open recent style menu: {error}"))?;

        let render_wireframe_item = CheckMenuItem::new(
            crate::render3d::RenderMode::Wireframe.label(),
            true,
            true,
            None,
        );
        let render_solid_item = CheckMenuItem::new(
            crate::render3d::RenderMode::Solid.label(),
            true,
            false,
            None,
        );
        let render_wireframe_id = render_wireframe_item.id().clone();
        let render_solid_id = render_solid_item.id().clone();
        let render_tiles_item = CheckMenuItem::new(
            crate::render3d::RenderMode::Tiles.label(),
            true,
            false,
            None,
        );
        let render_tiles_id = render_tiles_item.id().clone();
        let render_top_down_item = CheckMenuItem::new(
            crate::render3d::RenderMode::TopDown.label(),
            true,
            false,
            None,
        );
        let render_top_down_id = render_top_down_item.id().clone();
        let render_menu = Submenu::with_items(
            "Render",
            true,
            &[
                &render_wireframe_item,
                &render_solid_item,
                &render_tiles_item,
                &render_top_down_item,
            ],
        )
        .map_err(|error| format!("could not create Render menu: {error}"))?;

        let animations_item = CheckMenuItem::new("Animations (ANIM)", true, false, None);
        let animations_id = animations_item.id().clone();

        let check_items = crate::zones::ZONE_TYPES
            .iter()
            .map(|zone_type| CheckMenuItem::new(zone_type.label, true, false, None))
            .collect::<Vec<_>>();
        let check_item_refs = check_items
            .iter()
            .map(|item| item as &dyn muda::IsMenuItem)
            .collect::<Vec<_>>();
        let zones_menu = Submenu::with_items("Zones", true, &check_item_refs)
            .map_err(|error| format!("could not create Zones menu: {error}"))?;

        // GTA1 markers submenu (populated but only enabled for GTA1 maps).
        let marker_items = crate::render3d::MarkerKind::ALL
            .iter()
            .map(|kind| CheckMenuItem::new(kind.label(), true, false, None))
            .collect::<Vec<_>>();
        let routes_item = CheckMenuItem::new("Routes", true, false, None);
        let routes_id = routes_item.id().clone();
        let mut marker_refs = marker_items
            .iter()
            .map(|item| item as &dyn muda::IsMenuItem)
            .collect::<Vec<_>>();
        marker_refs.push(&routes_item);
        let markers_menu = Submenu::with_items("Markers", true, &marker_refs)
            .map_err(|error| format!("could not create Markers menu: {error}"))?;

        let export_menu = Submenu::with_items("Export", true, &[&export_obj, &export_gltf])
            .map_err(|error| format!("could not create Export menu: {error}"))?;

        let app_menu = Submenu::with_items(
            "GTA2 GMP Viewer",
            true,
            &[
                &PredefinedMenuItem::about(Some("About GTA2 GMP Viewer"), None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(Some("Hide GTA2 GMP Viewer")),
                &PredefinedMenuItem::hide_others(Some("Hide Others")),
                &PredefinedMenuItem::show_all(Some("Show All")),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::quit(Some("Quit GTA2 GMP Viewer")),
            ],
        )
        .map_err(|error| format!("could not create application menu: {error}"))?;
        let file_menu = Submenu::with_items(
            "File",
            true,
            &[
                &open_map,
                &open_style,
                &open_recent,
                &open_recent_style,
                &PredefinedMenuItem::separator(),
                &export_menu,
                &PredefinedMenuItem::separator(),
                &close_map,
                &reload_map,
            ],
        )
        .map_err(|error| format!("could not create File menu: {error}"))?;
        let edit_menu = Submenu::with_items(
            "Edit",
            true,
            &[
                &go_to,
                &map_dimensions,
                &PredefinedMenuItem::separator(),
                &move_selection_menu,
            ],
        )
        .map_err(|error| format!("could not create Edit menu: {error}"))?;
        let view_menu = Submenu::with_items(
            "View",
            true,
            &[
                &zoom_in,
                &zoom_out,
                &PredefinedMenuItem::separator(),
                &fit,
                &reset,
                &PredefinedMenuItem::separator(),
                &animations_item,
                &PredefinedMenuItem::separator(),
                &zones_menu,
                &markers_menu,
            ],
        )
        .map_err(|error| format!("could not create View menu: {error}"))?;
        let map_menu = Submenu::with_items("Map", true, &[&render_menu, &show_map_info])
            .map_err(|error| format!("could not create Map menu: {error}"))?;
        let help_menu = Submenu::with_items("Help", true, &[&controls])
            .map_err(|error| format!("could not create Help menu: {error}"))?;

        let menu = Menu::new();
        menu.append_items(&[
            &app_menu, &file_menu, &edit_menu, &view_menu, &map_menu, &help_menu,
        ])
        .map_err(|error| format!("could not append native menus: {error}"))?;
        menu.init_for_nsapp();

        Ok(Self {
            _menu: menu,
            open_map: open_map_id,
            open_style: open_style_id,
            open_recent: recent_ids,
            open_recent_items: recent_items,
            clear_recent: clear_recent_id,
            clear_recent_item: clear_recent,
            open_recent_style: recent_style_ids,
            open_recent_style_items: recent_style_items,
            clear_recent_styles: clear_recent_styles_id,
            clear_recent_styles_item: clear_recent_styles,
            go_to: go_to_id,
            map_dimensions: map_dimensions_id,
            move_selection: move_selection_ids,
            export_obj: export_obj_id,
            export_gltf: export_gltf_id,
            close_map: close_map_id,
            reload_map: reload_map_id,
            zoom_in: zoom_in_id,
            zoom_out: zoom_out_id,
            fit: fit_id,
            reset: reset_id,
            render_wireframe: render_wireframe_id,
            render_wireframe_item,
            render_solid: render_solid_id,
            render_solid_item,
            render_tiles: render_tiles_id,
            render_tiles_item,
            render_top_down: render_top_down_id,
            render_top_down_item,
            animations: animations_id,
            animations_item,
            zones: check_items
                .into_iter()
                .enumerate()
                .map(|(index, item)| ZoneMenuItem {
                    id: item.id().clone(),
                    zone_type: crate::zones::ZONE_TYPES[index].id,
                    item,
                })
                .collect(),
            markers_menu: Some(markers_menu),
            markers: marker_items
                .into_iter()
                .enumerate()
                .map(|(index, item)| MarkerMenuItem {
                    id: item.id().clone(),
                    index,
                    item,
                })
                .collect(),
            routes_item: Some(routes_item),
            routes_id: Some(routes_id),
            show_map_info: show_map_info_id,
            controls: controls_id,
        })
    }

    pub fn set_map_loaded(&self, loaded: bool) {
        let items = self._menu.items();
        for id in [
            &self.export_obj,
            &self.export_gltf,
            &self.close_map,
            &self.reload_map,
            &self.map_dimensions,
            &self.zoom_in,
            &self.zoom_out,
            &self.fit,
            &self.reset,
            &self.show_map_info,
        ] {
            set_menu_item_enabled(&items, id, loaded);
        }
    }

    /// Enable the **Move selection** items only while a block is selected.
    pub fn set_selection_active(&self, active: bool) {
        let items = self._menu.items();
        for id in &self.move_selection {
            set_menu_item_enabled(&items, id, active);
        }
    }

    pub fn set_recent(&self, recent: &[std::path::PathBuf]) {
        for (index, item) in self.open_recent_items.iter().enumerate() {
            if let Some(path) = recent.get(index) {
                item.set_text(crate::app::recent_label(path, index));
                item.set_enabled(true);
            } else {
                item.set_text(format!("Recent {}", index + 1));
                item.set_enabled(false);
            }
        }
        self.clear_recent_item.set_enabled(!recent.is_empty());
    }

    pub fn set_recent_styles(&self, recent: &[std::path::PathBuf]) {
        for (index, item) in self.open_recent_style_items.iter().enumerate() {
            if let Some(path) = recent.get(index) {
                item.set_text(crate::app::recent_label(path, index));
                item.set_enabled(true);
            } else {
                item.set_text(format!("Recent {}", index + 1));
                item.set_enabled(false);
            }
        }
        self.clear_recent_styles_item
            .set_enabled(!recent.is_empty());
    }

    pub fn set_animations(&self, enabled: bool) {
        self.animations_item.set_checked(enabled);
    }

    pub fn set_zones(&self, enabled: &[bool; crate::zones::ZONE_TYPE_COUNT]) {
        for zone in &self.zones {
            zone.item.set_checked(
                enabled
                    .get(usize::from(zone.zone_type))
                    .copied()
                    .unwrap_or(false),
            );
        }
    }

    /// Enable only the zone types applicable to the loaded map format.
    /// GTA1 `.CMP` maps only have navigation zones (from `nav_data`).
    pub fn set_zone_types_applicable(&self, is_gta1: bool) {
        for zone in &self.zones {
            zone.item
                .set_enabled(crate::zones::zone_type_applicable(zone.zone_type, is_gta1));
        }
    }

    /// Set the checked state of the GTA1 marker checkboxes.
    pub fn set_markers(&self, enabled: &[bool]) {
        for marker in &self.markers {
            marker
                .item
                .set_checked(enabled.get(marker.index).copied().unwrap_or(false));
        }
    }

    /// Set the checked state of the routes checkbox.
    pub fn set_routes(&self, enabled: bool) {
        if let Some(item) = &self.routes_item {
            item.set_checked(enabled);
        }
    }

    /// Enable the Markers submenu only for GTA1 maps.
    pub fn set_markers_applicable(&self, is_gta1: bool) {
        if let Some(menu) = &self.markers_menu {
            menu.set_enabled(is_gta1);
        }
    }

    pub fn set_render_mode(&self, mode: crate::render3d::RenderMode) {
        self.render_wireframe_item
            .set_checked(mode == crate::render3d::RenderMode::Wireframe);
        self.render_solid_item
            .set_checked(mode == crate::render3d::RenderMode::Solid);
        self.render_tiles_item
            .set_checked(mode == crate::render3d::RenderMode::Tiles);
        self.render_top_down_item
            .set_checked(mode == crate::render3d::RenderMode::TopDown);
    }

    pub fn drain_actions(&self) -> Vec<NativeMenuAction> {
        let mut actions = Vec::new();
        let receiver = MenuEvent::receiver();
        while let Ok(event) = receiver.try_recv() {
            let action = if event.id == self.open_map {
                NativeMenuAction::OpenMap
            } else if event.id == self.open_style {
                NativeMenuAction::OpenStyle
            } else if let Some(index) = self.open_recent.iter().position(|id| *id == event.id) {
                NativeMenuAction::OpenRecent(index)
            } else if event.id == self.clear_recent {
                NativeMenuAction::ClearRecent
            } else if let Some(index) = self.open_recent_style.iter().position(|id| *id == event.id)
            {
                NativeMenuAction::OpenRecentStyle(index)
            } else if event.id == self.clear_recent_styles {
                NativeMenuAction::ClearRecentStyles
            } else if event.id == self.go_to {
                NativeMenuAction::GoTo
            } else if event.id == self.map_dimensions {
                NativeMenuAction::MapDimensions
            } else if let Some(index) = self.move_selection.iter().position(|id| *id == event.id) {
                NativeMenuAction::MoveSelection(crate::app::SelectionDirection::ALL[index])
            } else if event.id == self.export_obj {
                NativeMenuAction::ExportObj
            } else if event.id == self.export_gltf {
                NativeMenuAction::ExportGltf
            } else if event.id == self.close_map {
                NativeMenuAction::CloseMap
            } else if event.id == self.reload_map {
                NativeMenuAction::ReloadMap
            } else if event.id == self.zoom_in {
                NativeMenuAction::ZoomIn
            } else if event.id == self.zoom_out {
                NativeMenuAction::ZoomOut
            } else if event.id == self.fit {
                NativeMenuAction::Fit
            } else if event.id == self.reset {
                NativeMenuAction::Reset
            } else if event.id == self.render_wireframe {
                NativeMenuAction::RenderWireframe
            } else if event.id == self.render_solid {
                NativeMenuAction::RenderSolid
            } else if event.id == self.render_tiles {
                NativeMenuAction::RenderTiles
            } else if event.id == self.render_top_down {
                NativeMenuAction::RenderTopDown
            } else if event.id == self.animations {
                NativeMenuAction::ToggleAnimations
            } else if let Some(zone_type) = self
                .zones
                .iter()
                .find(|zone| zone.id == event.id)
                .map(|zone| zone.zone_type)
            {
                NativeMenuAction::ToggleZone(zone_type)
            } else if let Some(index) = self
                .markers
                .iter()
                .find(|marker| marker.id == event.id)
                .map(|marker| marker.index)
            {
                NativeMenuAction::ToggleMarker(index)
            } else if Some(&event.id) == self.routes_id.as_ref() {
                NativeMenuAction::ToggleRoutes
            } else if event.id == self.show_map_info {
                NativeMenuAction::ShowMapInfo
            } else if event.id == self.controls {
                NativeMenuAction::Controls
            } else {
                continue;
            };
            actions.push(action);
        }
        actions
    }
}

fn set_menu_item_enabled(items: &[muda::MenuItemKind], id: &MenuId, enabled: bool) {
    for item in items {
        match item {
            muda::MenuItemKind::MenuItem(menu_item) if menu_item.id() == id => {
                menu_item.set_enabled(enabled);
            }
            muda::MenuItemKind::Submenu(submenu) => {
                set_menu_item_enabled(&submenu.items(), id, enabled);
            }
            _ => {}
        }
    }
}
