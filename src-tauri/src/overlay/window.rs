//! The floating overlay window (Requirement 11): transparent, borderless, always on top, never takes focus,
//! and lets clicks through to the app underneath.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::AppError;

pub const OVERLAY_LABEL: &str = "overlay";
const BOTTOM_MARGIN_PX: f64 = 80.0;
/// Room around the caption stage: the dark caption card (24 px by 20 px, tokens.css) plus 8 px so springs are not clipped.
const PADDING_PX: f64 = 32.0;

/// Every flag that makes the window an overlay, in one place so a test can pin them (Requirement 11.1, 11.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayWindowConfig {
    pub label: &'static str,
    pub url: &'static str,
    pub transparent: bool,
    pub decorations: bool,
    pub always_on_top: bool,
    pub skip_taskbar: bool,
    pub shadow: bool,
    pub focused: bool,
    pub resizable: bool,
    pub visible_on_all_workspaces: bool,
    pub ignore_cursor_events: bool,
}

pub fn overlay_window_config() -> OverlayWindowConfig {
    OverlayWindowConfig {
        label: OVERLAY_LABEL,
        url: "overlay.html",
        transparent: true,
        decorations: false,
        always_on_top: true,
        skip_taskbar: true,
        shadow: false,
        focused: false,
        resizable: false,
        visible_on_all_workspaces: true,
        ignore_cursor_events: true,
    }
}

/// Logical position that centres the window horizontally near the bottom of a monitor.
pub fn overlay_position(monitor_w: f64, monitor_h: f64, win_w: f64, win_h: f64) -> (f64, f64) {
    (((monitor_w - win_w) / 2.0).max(0.0), (monitor_h - win_h - BOTTOM_MARGIN_PX).max(0.0))
}

/// Opens the overlay for a caption area of the given size. Replaces a window left over from an earlier session.
pub fn show_overlay(app: &AppHandle, stage_w: u32, stage_h: u32) -> Result<(), AppError> {
    close_overlay(app);
    let cfg = overlay_window_config();
    let (w, h) = (stage_w as f64 + 2.0 * PADDING_PX, stage_h as f64 + 2.0 * PADDING_PX);
    let (x, y) = match app.primary_monitor() {
        Ok(Some(m)) => {
            let scale = m.scale_factor();
            overlay_position(m.size().width as f64 / scale, m.size().height as f64 / scale, w, h)
        }
        _ => (100.0, 100.0),
    };
    let fail = |e: tauri::Error| AppError::OverlayFailed { detail: e.to_string() };
    let win = WebviewWindowBuilder::new(app, cfg.label, WebviewUrl::App(cfg.url.into()))
        .title("OpenKinetic overlay")
        .inner_size(w, h)
        .position(x, y)
        .decorations(cfg.decorations)
        .transparent(cfg.transparent)
        .always_on_top(cfg.always_on_top)
        .skip_taskbar(cfg.skip_taskbar)
        .shadow(cfg.shadow)
        .focused(cfg.focused)
        .resizable(cfg.resizable)
        .visible_on_all_workspaces(cfg.visible_on_all_workspaces)
        .build()
        .map_err(fail)?;
    win.set_ignore_cursor_events(cfg.ignore_cursor_events).map_err(fail)?;
    Ok(())
}

/// Closing the window discards the webview and with it every word it showed (Requirement 11.4).
pub fn close_overlay(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = win.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_config_flags() {
        let c = overlay_window_config();
        assert!(c.transparent && !c.decorations && c.always_on_top, "11.1");
        assert!(!c.focused && c.ignore_cursor_events, "11.2: never takes focus, clicks pass through");
        assert!(c.skip_taskbar && !c.shadow && !c.resizable && c.visible_on_all_workspaces);
        assert_eq!((c.label, c.url), ("overlay", "overlay.html"));
    }

    #[test]
    fn position_centres_near_the_bottom_and_never_goes_off_screen() {
        assert_eq!(overlay_position(1920.0, 1080.0, 1200.0, 240.0), (360.0, 760.0));
        assert_eq!(overlay_position(800.0, 200.0, 1200.0, 240.0), (0.0, 0.0));
    }
}
