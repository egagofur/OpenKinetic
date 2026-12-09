//! The floating overlay window (Requirement 11): transparent, borderless, always on top, never takes focus,
//! and lets clicks through to the app underneath.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::AppError;
use crate::events::schema::{RenderConfig, STYLE_CARD};

pub const OVERLAY_LABEL: &str = "overlay";
/// Gap between the caption area and the top and side edges of the usable screen area (below the menu bar).
/// Measured from the caption, not the window: the window's transparent padding may run over the edge.
const EDGE_GAP_PX: f64 = 12.0;
/// Subtitle safe area: the last line of text sits this share of the usable height above its bottom (the Dock),
/// like subtitles on a streaming service: low, but clear of the edge.
const SAFE_AREA_SHARE: f64 = 0.08;
const SAFE_AREA_MIN_PX: f64 = 40.0;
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

/// Where the overlay sits on the screen: one of nine spots, rows top/middle/bottom by columns left/centre/right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// 0 top, 1 middle, 2 bottom.
    pub row: u8,
    /// 0 left, 1 centre, 2 right.
    pub col: u8,
}

impl Placement {
    pub const BOTTOM: Placement = Placement { row: 2, col: 1 };
    const NAMES: [&'static str; 9] = ["top-left", "top", "top-right", "left", "center", "right", "bottom-left", "bottom", "bottom-right"];

    pub fn parse(name: &str) -> Option<Placement> {
        let i = Self::NAMES.iter().position(|n| *n == name)? as u8;
        Some(Placement { row: i / 3, col: i % 3 })
    }

    fn index(self) -> u8 {
        self.row * 3 + self.col
    }

    fn from_index(i: u8) -> Placement {
        Placement { row: (i / 3).min(2), col: i % 3 }
    }
}

/// Bottom centre by default, the spot subtitles usually take.
static PLACEMENT: AtomicU8 = AtomicU8::new(7);
/// Keep the overlay above every window, full-screen apps and presentations included. On by default.
static TOPMOST: AtomicBool = AtomicBool::new(true);

pub fn placement() -> Placement {
    Placement::from_index(PLACEMENT.load(Ordering::Relaxed))
}

/// Moves an open overlay at once and remembers the spot for the next one.
pub fn set_placement(app: &AppHandle, p: Placement) {
    PLACEMENT.store(p.index(), Ordering::Relaxed);
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        place(app, &win);
    }
}

/// Sets how high the overlay floats, for an open overlay and the next one.
pub fn set_topmost(app: &AppHandle, on: bool) {
    TOPMOST.store(on, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        apply_level(&win, on);
    }
}

pub fn topmost() -> bool {
    TOPMOST.load(Ordering::Relaxed)
}

/// NSWindow levels (NSWindowLevel): floating sits over normal windows; screen-saver level sits over everything,
/// the menu bar, the Dock and full-screen apps included.
const NS_FLOATING_WINDOW_LEVEL: isize = 3;
const NS_SCREEN_SAVER_WINDOW_LEVEL: isize = 1000;
/// NSWindowCollectionBehavior: on every Space, left alone by Mission Control and window cycling, and allowed
/// next to another app's full-screen window.
const NS_COLLECTION: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);

#[cfg(target_os = "macos")]
fn apply_level(win: &tauri::WebviewWindow, on: bool) {
    let w = win.clone();
    let _ = win.run_on_main_thread(move || {
        let Ok(ptr) = w.ns_window() else { return };
        if ptr.is_null() {
            return;
        }
        // SAFETY: `ns_window` is the live NSWindow of this webview window, used on the main thread.
        let obj = unsafe { &*(ptr as *const objc2::runtime::AnyObject) };
        let level = if on { NS_SCREEN_SAVER_WINDOW_LEVEL } else { NS_FLOATING_WINDOW_LEVEL };
        unsafe {
            let _: () = objc2::msg_send![obj, setLevel: level];
            let _: () = objc2::msg_send![obj, setCollectionBehavior: NS_COLLECTION];
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn apply_level(win: &tauri::WebviewWindow, _on: bool) {
    let _ = win.set_always_on_top(true);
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
/// The part of POP_GLOW_ROOM_EM that sits below the stage (`margin-bottom: 1.8em` in caption.css).
const BELOW_ROOM_EM: f32 = 1.8;

/// Transparent room between the bottom of the last line's glyphs and the bottom of the overlay window: the
/// window padding, the glow room under the stage and the half-leading under the line. The dark card draws its
/// own edge at the bottom of the stage, so it only has the padding.
pub fn text_room_below(config: &RenderConfig) -> u32 {
    if config.style == STYLE_CARD {
        return PADDING_PX as u32;
    }
    let half_leading = (config.line_height - 1.0).max(0.0) / 2.0;
    (PADDING_PX as f32 + config.font_size_px as f32 * (BELOW_ROOM_EM + half_leading)).round() as u32
}

/// Room below the text for the current style; set when the overlay opens or changes style.
static TEXT_ROOM_BELOW: AtomicU32 = AtomicU32::new(PADDING_PX as u32);

pub fn set_text_room_below(px: u32) {
    TEXT_ROOM_BELOW.store(px, Ordering::Relaxed);
}

/// Window content size for a caption config: the stage, plus room around it for effects.
pub fn overlay_stage_size(config: &RenderConfig) -> (u32, u32) {
    if config.style == STYLE_CARD {
        return (config.max_width_px, config.max_height_px);
    }
    let em = |n: f32| (config.font_size_px as f32 * n).ceil() as u32;
    (config.max_width_px + em(SIDE_ROOM_EM), config.max_height_px + em(POP_GLOW_ROOM_EM))
}

/// Logical position for a window of `win` size in the usable `area` (x, y, w, h) of a monitor. The caption area
/// inside the window keeps `EDGE_GAP_PX` from the top and sides; on the bottom row the last line of text sits on
/// the subtitle safe line. Only transparent room may cross the edges. `below` is `text_room_below`.
pub fn overlay_position(area: (f64, f64, f64, f64), win: (f64, f64), p: Placement, below: f64) -> (f64, f64) {
    let (ax, ay, aw, ah) = area;
    let (w, h) = win;
    let inset = EDGE_GAP_PX - PADDING_PX;
    let x = match p.col {
        0 => ax + inset,
        1 => ax + (aw - w) / 2.0,
        _ => ax + aw - w - inset,
    };
    let y = match p.row {
        0 => ay + inset,
        1 => ay + (ah - h) / 2.0,
        _ => ay + ah - (ah * SAFE_AREA_SHARE).max(SAFE_AREA_MIN_PX) - (h - below),
    };
    let fit = |v: f64, start: f64, room: f64, slack: f64| v.clamp(start - PADDING_PX, (start + room + slack).max(start - PADDING_PX));
    (fit(x, ax, aw - w, PADDING_PX), fit(y, ay, ah - h, below.max(PADDING_PX)))
}

/// The usable area of the primary monitor in logical points: below the menu bar and beside the Dock.
fn work_area(app: &AppHandle) -> Option<(f64, f64, f64, f64)> {
    let m = app.primary_monitor().ok()??;
    let scale = m.scale_factor();
    let a = m.work_area();
    Some((a.position.x as f64 / scale, a.position.y as f64 / scale, a.size.width as f64 / scale, a.size.height as f64 / scale))
}

fn room_below() -> f64 {
    TEXT_ROOM_BELOW.load(Ordering::Relaxed) as f64
}

fn window_size(stage_w: u32, stage_h: u32) -> (f64, f64) {
    (stage_w as f64 + 2.0 * PADDING_PX, stage_h as f64 + 2.0 * PADDING_PX)
}

/// Moves the window to the chosen spot for its current size.
fn place(app: &AppHandle, win: &tauri::WebviewWindow) {
    let (Some(area), Ok(size), Ok(scale)) = (work_area(app), win.inner_size(), win.scale_factor()) else { return };
    let (x, y) = overlay_position(area, (size.width as f64 / scale, size.height as f64 / scale), placement(), room_below());
    let _ = win.set_position(tauri::LogicalPosition::new(x, y));
}

/// Fits an open overlay to another caption style and puts it back on its spot.
pub fn resize_overlay(app: &AppHandle, stage_w: u32, stage_h: u32) {
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let (w, h) = window_size(stage_w, stage_h);
        let _ = win.set_size(tauri::LogicalSize::new(w, h));
        if let Some(area) = work_area(app) {
            let (x, y) = overlay_position(area, (w, h), placement(), room_below());
            let _ = win.set_position(tauri::LogicalPosition::new(x, y));
        }
    }
}

/// Opens the overlay for a caption area of the given size. Replaces a window left over from an earlier session.
pub fn show_overlay(app: &AppHandle, stage_w: u32, stage_h: u32) -> Result<(), AppError> {
    close_overlay(app);
    let cfg = overlay_window_config();
    let (w, h) = window_size(stage_w, stage_h);
    let (x, y) = work_area(app).map_or((100.0, 100.0), |area| overlay_position(area, (w, h), placement(), room_below()));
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
    apply_level(&win, topmost());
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
    fn position_follows_the_chosen_spot_and_never_goes_off_screen() {
        let screen = (0.0, 0.0, 1920.0, 1080.0);
        let at = |name| overlay_position(screen, (1200.0, 240.0), Placement::parse(name).unwrap(), 32.0);
        // Top and sides: the caption sits 12 px in; the window's 32 px transparent padding runs 20 px past it.
        assert_eq!(at("top-left"), (-20.0, -20.0));
        assert_eq!(at("center"), (360.0, 420.0));
        assert_eq!(at("top-right"), (740.0, -20.0));
        // The menu bar is outside the work area: the top row starts under it.
        assert_eq!(overlay_position((0.0, 33.0, 1920.0, 1047.0), (1200.0, 240.0), Placement::parse("top").unwrap(), 32.0), (360.0, 13.0));
        // A window wider than the screen goes no further than its padding past the left edge.
        assert_eq!(overlay_position((0.0, 0.0, 800.0, 200.0), (1200.0, 240.0), Placement::BOTTOM, 32.0), (-32.0, -32.0));
    }

    #[test]
    fn bottom_row_puts_the_last_line_on_the_subtitle_safe_line() {
        // 900 pt of usable height: the text ends 72 pt (8 %) above the Dock, whatever the room under it.
        let area = (0.0, 25.0, 1440.0, 900.0);
        for below in [32.0, 158.0] {
            let (_, y) = overlay_position(area, (1100.0, 400.0), Placement::BOTTOM, below);
            assert_eq!(y + 400.0 - below, 25.0 + 900.0 - 72.0, "text bottom for room {below}");
        }
        // A short screen keeps at least 40 pt.
        let (_, y) = overlay_position((0.0, 0.0, 1000.0, 300.0), (600.0, 200.0), Placement::BOTTOM, 32.0);
        assert_eq!(y + 200.0 - 32.0, 260.0);
    }

    #[test]
    fn room_below_the_text_counts_glow_and_half_leading() {
        let mut c = RenderConfig::default_preset();
        c.style = "pop".into();
        c.font_size_px = 58;
        c.line_height = 1.78;
        // 32 + 58 x (1.8 + 0.39) = 159.02
        assert_eq!(text_room_below(&c), 159);
        c.style = "card".into();
        assert_eq!(text_room_below(&c), 32, "the card draws its own edge");
    }

    #[test]
    fn placement_names_round_trip_and_bottom_is_the_default() {
        assert_eq!(placement(), Placement::BOTTOM);
        for name in Placement::NAMES {
            let p = Placement::parse(name).unwrap();
            assert_eq!(Placement::from_index(p.index()), p);
        }
        assert_eq!(Placement::parse("middle"), None);
    }
}
