use serde::Deserialize;
use tauri::State;

use super::models::resolve_model;
use super::AppState;
use crate::audio::loopback::{LoopbackSource, MacosVersion};
use crate::audio::microphone::{CpalEnumerator, MicrophoneSource};
use crate::audio::{AudioError, AudioSource};
use crate::cli::{CliArgs, SourceChoice};
use crate::error::{to_payload, AppError};
use crate::events::schema::{ErrorPayload, RenderConfig};
use crate::pipeline::PipelineOpts;
use crate::speech::{create_engine, EngineConfig, EngineKind};
use crate::vad::SileroModel;

/// Sent by the control panel. Anything left out falls back to the command-line flags.
/// Engine name the panel sends for Chrome's Web Speech API.
pub const WEB_SPEECH: &str = "webspeech";

fn invalid_options(m: String) -> ErrorPayload {
    ErrorPayload { component: "audio".into(), code: "InvalidOptions".into(), message: m, hint: "Pilih sumber dan engine dari daftar.".into(), fatal: true }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartOptions {
    pub source: Option<String>,
    pub engine: Option<String>,
    pub model: Option<String>,
    pub mic: Option<String>,
    /// Caption style for the overlay window: one of `STYLES`. Absent means "pop".
    pub style: Option<String>,
    /// Caption style for OBS Browser Sources. Absent means "ael-run"; "same" means the overlay's style.
    pub obs_style: Option<String>,
    /// Keep the overlay window out of screen captures, so OBS does not record it next to its own caption.
    /// Absent means true.
    pub hide_overlay_from_capture: Option<bool>,
}

/// The OBS look: `None` when OBS should draw the overlay's style.
pub fn obs_config_for(obs_style: Option<&str>, style: &RenderConfig) -> Result<Option<RenderConfig>, String> {
    let obs = obs_style.unwrap_or(crate::events::schema::STYLE_AEL_RUN);
    if obs == "same" || obs == style.style {
        return Ok(None);
    }
    RenderConfig::preset(obs).map(Some).ok_or_else(|| format!("gaya OBS tidak dikenal: {obs}"))
}

/// The render preset for the chosen caption style.
pub fn render_config_for(style: Option<&str>) -> Result<RenderConfig, String> {
    let style = style.unwrap_or(crate::events::schema::STYLE_POP);
    RenderConfig::preset(style).ok_or_else(|| format!("gaya caption tidak dikenal: {style}"))
}

fn effective(cli: &CliArgs, o: &StartOptions) -> Result<CliArgs, String> {
    let mut out = cli.clone();
    match o.source.as_deref() {
        None => {}
        Some("mic") => out.source = SourceChoice::Mic,
        Some("system") => out.source = SourceChoice::System,
        Some(other) => return Err(format!("sumber tidak dikenal: {other}")),
    }
    match o.engine.as_deref() {
        None => {}
        Some("whisper") => out.engine = EngineKind::Whisper,
        Some(other) => return Err(format!("engine tidak dikenal: {other}")),
    }
    if let Some(m) = &o.model {
        out.model = Some(m.into());
    }
    // An empty name means "system default".
    if let Some(m) = &o.mic {
        out.mic = (!m.is_empty()).then(|| m.clone());
    }
    Ok(out)
}

/// Builds every real component for a session. Loading models can take seconds, so call it off the UI thread.
pub fn build_opts(args: &CliArgs, models_dir: &std::path::Path) -> Result<PipelineOpts, AppError> {
    let source: Box<dyn AudioSource> = match args.source {
        SourceChoice::Mic => {
            let mic = MicrophoneSource::new(CpalEnumerator);
            Box::new(match &args.mic {
                Some(name) => mic.with_device(name.clone()),
                None => mic,
            })
        }
        SourceChoice::System => {
            let v = MacosVersion::current().ok_or(AudioError::Unsupported { macos: "unknown".into() })?;
            Box::new(LoopbackSource::new(v)?)
        }
    };
    let vad = SileroModel::load(&models_dir.join("silero_vad.onnx"))?;
    let model = resolve_model(args.engine, args.model.as_deref(), models_dir);
    let engine = create_engine(&EngineConfig::new(args.engine, model))?;
    Ok(PipelineOpts::new(source, Box::new(vad), engine))
}

#[tauri::command]
pub async fn start_session(app: tauri::AppHandle, options: Option<StartOptions>, state: State<'_, AppState>) -> Result<String, ErrorPayload> {
    let mut options = options.unwrap_or_default();
    let render_config = render_config_for(options.style.as_deref()).map_err(invalid_options)?;
    let obs_config = obs_config_for(options.obs_style.as_deref(), &render_config).map_err(invalid_options)?;
    state.manager.hub.set_obs_config(obs_config);
    crate::overlay::window::set_hidden_from_capture(&app, options.hide_overlay_from_capture.unwrap_or(true));
    if options.engine.as_deref() == Some(WEB_SPEECH) {
        // Requirement 18: Chrome does the recognition; this app captures no audio.
        options.engine = None;
        let args = effective(&state.cli, &options).map_err(invalid_options)?;
        let (id, url) = state.manager.start_webspeech(&args, "id", render_config).map_err(|e| to_payload(&e))?;
        if let Err(e) = crate::webspeech::open_in_chrome(&url) {
            state.manager.hub.publish(crate::events::schema::SubtitlePayload::Error(to_payload(&e)));
        }
        return Ok(id);
    }
    let args = effective(&state.cli, &options).map_err(invalid_options)?;

    let models_dir = state.models_dir.clone();
    let built = tauri::async_runtime::spawn_blocking({
        let args = args.clone();
        move || build_opts(&args, &models_dir)
    })
    .await
    .map_err(|e| to_payload(&AppError::InferenceFailed { segment_id: 0 }).with_message(e.to_string()))?
    .map_err(|e| to_payload(&e))?;
    let mut built = built;
    built.render_config = render_config;
    // The panel listens for this event. Levels are numbers only and go to this app's own windows.
    built.on_level = Some(std::sync::Arc::new(move |db| {
        let _ = tauri::Emitter::emit(&app, "audio-level", db);
    }));
    state.manager.start(built, &args).map_err(|e| to_payload(&e))
}

#[tauri::command]
pub fn list_input_devices() -> Vec<crate::audio::microphone::DeviceInfo> {
    crate::audio::microphone::list_input_devices()
}

/// The Chrome page of the running Web Speech session, if any.
#[tauri::command]
pub fn webspeech_url(state: State<'_, AppState>) -> Option<String> {
    state.manager.speech_url()
}

/// Opens the Web Speech page in Chrome again (after the tab was closed).
#[tauri::command]
pub fn open_webspeech_page(state: State<'_, AppState>) -> Result<(), ErrorPayload> {
    let url = state.manager.speech_url().ok_or_else(|| invalid_options("Tidak ada sesi Chrome yang berjalan.".into()))?;
    crate::webspeech::open_in_chrome(&url).map_err(|e| to_payload(&e))
}

/// Changes the caption style of the running session. Before a session starts the panel just keeps the choice.
#[tauri::command]
pub fn set_style(style: String, state: State<'_, AppState>) -> Result<bool, ErrorPayload> {
    let config = render_config_for(Some(&style)).map_err(invalid_options)?;
    Ok(state.manager.change_style(config, &state.cli))
}

/// Overlay window settings. Each one applies at once to an open overlay and to the next session.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayOptions {
    /// One of nine spots: "top-left", "top", "top-right", "left", "center", "right", "bottom-left", "bottom",
    /// "bottom-right".
    pub position: Option<String>,
    /// Above every window, full-screen apps included (true), or above normal windows only (false).
    pub topmost: Option<bool>,
    pub hide_from_capture: Option<bool>,
}

#[tauri::command]
pub fn set_overlay_options(app: tauri::AppHandle, options: OverlayOptions) -> Result<(), ErrorPayload> {
    use crate::overlay::window as w;
    if let Some(name) = options.position.as_deref() {
        let p = w::Placement::parse(name).ok_or_else(|| invalid_options(format!("posisi overlay tidak dikenal: {name}")))?;
        w::set_placement(&app, p);
    }
    if let Some(on) = options.topmost {
        w::set_topmost(&app, on);
    }
    if let Some(hidden) = options.hide_from_capture {
        w::set_hidden_from_capture(&app, hidden);
    }
    Ok(())
}

#[tauri::command]
pub fn stop_session(state: State<'_, AppState>) {
    state.manager.stop();
}

#[derive(serde::Serialize)]
pub struct AppInfo {
    pub port: u16,
    pub overlay: bool,
    pub source: &'static str,
    pub engine: &'static str,
    pub mic: Option<String>,
    pub config_error: Option<ErrorPayload>,
}

/// Defaults the control panel shows before the user changes anything.
#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        port: state.cli.port,
        overlay: state.cli.wants_overlay(),
        source: match state.cli.source {
            SourceChoice::Mic => "mic",
            SourceChoice::System => "system",
        },
        // Chrome's Web Speech engine is the default; Whisper only when --engine or config.json asks for it.
        engine: match (state.cli.engine_set, state.cli.engine) {
            (true, EngineKind::Whisper) => "whisper",
            (false, _) => "webspeech",
        },
        mic: state.cli.mic.clone(),
        config_error: state.config_error.clone(),
    }
}

#[tauri::command]
pub fn latency_samples_ms(state: State<'_, AppState>) -> Vec<f64> {
    state.manager.latency_samples_ms()
}

impl ErrorPayload {
    fn with_message(mut self, message: String) -> Self {
        self.message = message;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_override_flags_and_reject_unknown_values() {
        let cli = CliArgs::default();
        let a = effective(&cli, &StartOptions { source: Some("system".into()), engine: Some("whisper".into()), model: Some("m".into()), mic: Some("Hollyland".into()), style: None, obs_style: None, hide_overlay_from_capture: None }).unwrap();
        assert_eq!((a.source, a.engine), (SourceChoice::System, EngineKind::Whisper));
        assert_eq!(a.model.as_deref(), Some(std::path::Path::new("m")));
        assert_eq!(a.mic.as_deref(), Some("Hollyland"));
        let reset = effective(&a, &StartOptions { mic: Some(String::new()), ..Default::default() }).unwrap();
        assert_eq!(reset.mic, None, "an empty name goes back to the system default");
        assert_eq!(effective(&cli, &StartOptions::default()).unwrap(), cli);
        assert!(effective(&cli, &StartOptions { source: Some("radio".into()), ..Default::default() }).is_err());
        assert!(effective(&cli, &StartOptions { engine: Some("sherpa".into()), ..Default::default() }).is_err(), "Sherpa-ONNX was removed");
    }

    #[test]
    fn caption_style_picks_its_preset() {
        assert_eq!(render_config_for(None).unwrap().style, "pop", "pop is the default style");
        assert_eq!(render_config_for(Some("pop")).unwrap().style, "pop");
        assert!(render_config_for(Some("disko")).is_err());
        assert_eq!(render_config_for(Some("neon")).unwrap().style, "neon");
    }

    #[test]
    fn obs_gets_the_ael_panel_unless_told_otherwise() {
        let pop = render_config_for(None).unwrap();
        assert_eq!(obs_config_for(None, &pop).unwrap().unwrap().style, "ael-run");
        assert_eq!(obs_config_for(Some("ael-headline"), &pop).unwrap().unwrap().style, "ael-headline");
        assert_eq!(obs_config_for(Some("same"), &pop).unwrap(), None);
        assert_eq!(obs_config_for(Some("pop"), &pop).unwrap(), None, "the same style needs no second look");
        assert!(obs_config_for(Some("disko"), &pop).is_err());
    }

    #[test]
    fn missing_vad_model_reports_its_path() {
        let dir = std::env::temp_dir().join("ok-no-models");
        let _ = std::fs::create_dir_all(&dir);
        let err = build_opts(&CliArgs { source: SourceChoice::Mic, ..CliArgs::default() }, &dir).err().expect("must fail");
        let p = to_payload(&err);
        assert_eq!(p.code, "ModelLoadFailed");
        assert!(p.message.contains("silero_vad.onnx"), "{}", p.message);
    }
}

#[cfg(test)]
mod real_models {
    use super::*;

    /// Loads the real models the way `start_session` does: on a Tauri blocking-pool thread, twice in a row.
    #[test]
    #[ignore = "needs models/silero_vad.onnx and a Whisper model"]
    fn build_opts_works_on_the_tauri_blocking_pool_and_twice() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models");
        for round in 1..=2 {
            let args = CliArgs { source: SourceChoice::Mic, ..CliArgs::default() };
            let d = dir.clone();
            let r = tauri::async_runtime::block_on(tauri::async_runtime::spawn_blocking(move || build_opts(&args, &d))).unwrap();
            match r {
                Ok(_) => {}
                Err(e) => panic!("round {round}: {}", to_payload(&e).message),
            }
        }
    }
}
