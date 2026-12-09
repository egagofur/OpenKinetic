//! The floating overlay window (Requirement 11): transparent, borderless, always on top, never takes focus,
//! and lets clicks through to the app underneath.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::AppError;
use crate::events::schema::{RenderConfig, STYLE_CARD};

pub const OVERLAY_LABEL: &str = "overlay";
const BOTTOM_MARGIN_PX: f64 = 80.0;
/// Room around the caption stage: the dark caption card (24 px by 20 px, tokens.css) plus 8 px so springs are not clipped.
const PADDING_PX: f64 = 32.0;

/// Whether the overlay is left out of screen captures (OBS display capture, screenshots, Zoom/Meet shares). On
/// by default: OBS draws its own caption, so a captured overlay would show the words twice. The panel turns it
/// off for a screen share that should carry the overlay.
static HIDDEN_FROM_CAPTURE: AtomicBool = AtomicBool::new(true);

/// Sets the capture flag for the next overlay and applies it to one that is already open.
pub fn set_hidden_from_capture(app: &AppHandle, hidden: bool) {
    HIDDEN_FROM_CAPTURE.store(hidden, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = win.set_content_protected(hidden);
    }
}

pub fn hidden_from_capture() -> bool {
    HIDDEN_FROM_CAPTURE.load(Ordering::Relaxed)
}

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

/// Room around the stage for glows, plates and bounces, in ems of the caption font: 0.5 em above, 1.8 em below
/// (POP_GLOW_ROOM_EM, vertical total) and 1.8 em on each side (SIDE_ROOM_EM, horizontal total). Every style but
/// the dark card gets it. Must match the margins of `.ok-card:not([data-style="card"]) .ok-stage` in caption.css.
pub const POP_GLOW_ROOM_EM: f32 = 2.3;
pub const SIDE_ROOM_EM: f32 = 3.6;

/// Window content size for a caption config: the stage, plus room around it for effects.
pub fn overlay_stage_size(config: &RenderConfig) -> (u32, u32) {
    if config.style == STYLE_CARD {
        return (config.max_width_px, config.max_height_px);
    }
    let em = |n: f32| (config.font_size_px as f32 * n).ceil() as u32;
    (config.max_width_px + em(SIDE_ROOM_EM), config.max_height_px + em(POP_GLOW_ROOM_EM))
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
        .content_protected(hidden_from_capture())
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
    fn every_style_but_the_card_gets_room_around_the_stage() {
        let mut c = RenderConfig::default_preset();
        c.style = "card".into();
        assert_eq!(overlay_stage_size(&c), (c.max_width_px, c.max_height_px));
        c.style = "pop".into();
        c.font_size_px = 58;
        // 58 px x 2.3 em = 133.4 and 58 px x 3.6 em = 208.8, rounded up.
        assert_eq!(overlay_stage_size(&c), (c.max_width_px + 209, c.max_height_px + 134));
    }

    #[test]
    fn position_centres_near_the_bottom_and_never_goes_off_screen() {
        assert_eq!(overlay_position(1920.0, 1080.0, 1200.0, 240.0), (360.0, 760.0));
        assert_eq!(overlay_position(800.0, 200.0, 1200.0, 240.0), (0.0, 0.0));
    }
}
