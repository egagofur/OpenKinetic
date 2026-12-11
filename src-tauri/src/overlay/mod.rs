pub mod activation;
pub mod tray;
pub mod window;

use tauri::AppHandle;

use crate::error::AppError;

/// What a session needs from the overlay. The real one opens a window; tests record calls.
pub trait Overlay: Send + Sync {
    fn show(&self, stage_w: u32, stage_h: u32) -> Result<(), AppError>;
    fn close(&self);
    /// Fits an open overlay to another caption area (a style change mid-session).
    fn resize(&self, _stage_w: u32, _stage_h: u32) {}
}

pub struct TauriOverlay(pub AppHandle);

impl Overlay for TauriOverlay {
    fn show(&self, stage_w: u32, stage_h: u32) -> Result<(), AppError> {
        window::show_overlay(&self.0, stage_w, stage_h)
    }

    fn close(&self) {
        window::close_overlay(&self.0)
    }

    fn resize(&self, stage_w: u32, stage_h: u32) {
        window::resize_overlay(&self.0, stage_w, stage_h)
    }
}
