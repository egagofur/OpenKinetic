//! Tray menu data and the Quit call sequence (Requirement 2.2, 2.5): kept separate from the real
//! `AppHandle`-based wiring so both are testable without an AppKit event loop.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager};

/// Raw bytes of the monochrome tray template icon (Requirement 2.1), embedded at compile time so no
/// file lookup is needed at runtime.
static TRAY_ICON_BYTES: &[u8] = include_bytes!("../../icons/tray-icon.png");

/// Tray menu item id for "Show Panel".
pub const TRAY_ITEM_SHOW_PANEL: &str = "show_panel";
/// Tray menu item id for "Quit".
pub const TRAY_ITEM_QUIT: &str = "quit";

/// Tray menu items as pure data: `(item_id, label)`, so the content is testable without a tray event
/// loop (Requirement 2.2).
pub fn tray_menu_items() -> Vec<(&'static str, &'static str)> {
    vec![(TRAY_ITEM_SHOW_PANEL, "Show Panel"), (TRAY_ITEM_QUIT, "Quit")]
}

/// Pure Quit sequence: stop the running session, then close the overlay, then exit — in that order
/// (Requirement 2.5). Takes closures instead of a real `AppHandle` so the order is testable without
/// Tauri/AppKit; the real `quit(app: &AppHandle)` wraps this with closures that call the real APIs.
pub fn quit_sequence(stop_session: impl FnOnce(), close_overlay: impl FnOnce(), exit: impl FnOnce()) {
    stop_session();
    close_overlay();
    exit();
}

/// Builds the real menu bar Tray_Icon: menu items from `tray_menu_items()` (never hardcoded twice),
/// a template icon so it recolours correctly in macOS light/dark menu bars, and a click handler that
/// routes through `handle_tray_event` (Requirement 2.1, 2.2).
pub fn build_tray(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let items: Vec<MenuItem<_>> = tray_menu_items()
        .into_iter()
        .map(|(id, label)| MenuItem::with_id(app, id, label, true, None::<&str>))
        .collect::<tauri::Result<_>>()?;
    let item_refs: Vec<&dyn tauri::menu::IsMenuItem<_>> =
        items.iter().map(|item| item as &dyn tauri::menu::IsMenuItem<_>).collect();
    let menu = Menu::with_items(app, &item_refs)?;

    let icon = Image::from_bytes(TRAY_ICON_BYTES)?;

    TrayIconBuilder::new()
        .menu(&menu)
        .icon_templated(icon)
        .on_menu_event(|app, event| handle_tray_event(app, event.id().as_ref()))
        .build(app)
}

/// Routes a tray menu click to its handler (Requirement 2.3, 2.5).
/// Whether OpenKinetic runs as an Accessory app (no Dock icon). Set once in setup after the policy applied.
pub static ACCESSORY_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Closing the Control_Panel must hide it, not destroy it (Requirement 2.4). A destroyed panel cannot come back
/// through "Show Panel", and with no window left Tauri exits the process. Only in Accessory mode: with a Dock
/// icon the normal close behaviour still gives the user a way out.
pub fn should_hide_on_close(window_label: &str, accessory_active: bool) -> bool {
    accessory_active && window_label == "main"
}

pub fn handle_tray_event(app: &AppHandle, item_id: &str) {
    match item_id {
        TRAY_ITEM_SHOW_PANEL => show_panel(app),
        TRAY_ITEM_QUIT => quit(app),
        _ => {}
    }
}

/// Shows the Control_Panel and gives it focus (Requirement 2.3). Full placement/behaviour lives in
/// task 4.2; this is enough to wire the tray without blocking on it.
fn show_panel(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// Stops the active session, closes the overlay, then exits — wiring `quit_sequence` to the real
/// `AppState`/overlay/process APIs (Requirement 2.5).
fn quit(app: &AppHandle) {
    quit_sequence(
        || {
            if let Some(state) = app.try_state::<crate::commands::AppState>() {
                state.manager.stop();
            }
        },
        || crate::overlay::window::close_overlay(app),
        || app.exit(0),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn menu_items_are_show_panel_then_quit() {
        assert_eq!(
            tray_menu_items(),
            vec![(TRAY_ITEM_SHOW_PANEL, "Show Panel"), (TRAY_ITEM_QUIT, "Quit")],
            "2.2"
        );
    }

    #[test]
    fn closing_panel_hides_it_only_in_accessory_mode() {
        assert!(should_hide_on_close("main", true), "2.4");
        assert!(!should_hide_on_close("main", false), "regular mode keeps default close");
        assert!(!should_hide_on_close("overlay", true), "overlay is never intercepted");
    }

    #[test]
    fn quit_sequence_stops_session_before_closing_overlay_before_exiting() {
        let calls: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
        quit_sequence(
            || calls.lock().unwrap().push("stop_session"),
            || calls.lock().unwrap().push("close_overlay"),
            || calls.lock().unwrap().push("exit"),
        );
        assert_eq!(*calls.lock().unwrap(), vec!["stop_session", "close_overlay", "exit"], "2.5");
    }
}
