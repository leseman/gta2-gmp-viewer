//! Native macOS menu bar.
//!
//! Rendering/filters remain in egui. Native menus dispatch the same actions as
//! the in-window fallback; **Map → Show map info** opens the existing renderer.

#![cfg(target_os = "macos")]

use muda::{
    accelerator::{Accelerator, Code, Modifiers},
    Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeMenuAction {
    OpenMap,
    CloseMap,
    ReloadMap,
    ZoomIn,
    ZoomOut,
    Fit,
    Reset,
    ShowMapInfo,
}

pub struct NativeMenu {
    _menu: Menu,
    open_map: MenuId,
    close_map: MenuId,
    reload_map: MenuId,
    zoom_in: MenuId,
    zoom_out: MenuId,
    fit: MenuId,
    reset: MenuId,
    show_map_info: MenuId,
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

        let show_map_info = MenuItem::new(
            "Show map info",
            true,
            Some(Accelerator::new(command, Code::KeyI)),
        );

        let open_map_id = open_map.id().clone();
        let close_map_id = close_map.id().clone();
        let reload_map_id = reload_map.id().clone();
        let zoom_in_id = zoom_in.id().clone();
        let zoom_out_id = zoom_out.id().clone();
        let fit_id = fit.id().clone();
        let reset_id = reset.id().clone();
        let show_map_info_id = show_map_info.id().clone();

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
                &PredefinedMenuItem::separator(),
                &close_map,
                &reload_map,
            ],
        )
        .map_err(|error| format!("could not create File menu: {error}"))?;
        let view_menu = Submenu::with_items(
            "View",
            true,
            &[
                &zoom_in,
                &zoom_out,
                &PredefinedMenuItem::separator(),
                &fit,
                &reset,
            ],
        )
        .map_err(|error| format!("could not create View menu: {error}"))?;
        let map_menu = Submenu::with_items("Map", true, &[&show_map_info])
            .map_err(|error| format!("could not create Map menu: {error}"))?;

        let menu = Menu::new();
        menu.append_items(&[&app_menu, &file_menu, &view_menu, &map_menu])
            .map_err(|error| format!("could not append native menus: {error}"))?;
        menu.init_for_nsapp();

        Ok(Self {
            _menu: menu,
            open_map: open_map_id,
            close_map: close_map_id,
            reload_map: reload_map_id,
            zoom_in: zoom_in_id,
            zoom_out: zoom_out_id,
            fit: fit_id,
            reset: reset_id,
            show_map_info: show_map_info_id,
        })
    }

    pub fn drain_actions(&self) -> Vec<NativeMenuAction> {
        let mut actions = Vec::new();
        let receiver = MenuEvent::receiver();
        while let Ok(event) = receiver.try_recv() {
            let action = if event.id == self.open_map {
                NativeMenuAction::OpenMap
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
            } else if event.id == self.show_map_info {
                NativeMenuAction::ShowMapInfo
            } else {
                continue;
            };
            actions.push(action);
        }
        actions
    }
}
