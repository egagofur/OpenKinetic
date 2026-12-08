//! Tauri commands: the thin layer between the webviews and the pipeline.

pub mod models;
pub mod session;
pub mod subscribe;

use std::path::PathBuf;

use crate::cli::CliArgs;
use crate::session::SessionManager;

pub struct AppState {
    pub manager: SessionManager,
    pub cli: CliArgs,
    pub models_dir: PathBuf,
    /// Set when `config.json` was present but invalid; shown by the panel.
    pub config_error: Option<crate::events::schema::ErrorPayload>,
}
