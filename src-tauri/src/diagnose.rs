//! `openkinetic --check`: says what would stop a session from starting, without starting one.

use std::path::Path;

use crate::audio::loopback::{select_loopback_backend, MacosVersion};
use crate::audio::microphone::{MicAuth, MicPermission, SystemMicPermission};
use crate::cli::CliArgs;
use crate::commands::models::resolve_model;
use crate::error::{to_payload, AppError};
use crate::speech::{create_engine, EngineConfig};
use crate::vad::SileroModel;

fn line(ok: bool, what: &str, detail: &str) -> String {
    format!("[{}] {what}: {detail}", if ok { " ok " } else { "GAGAL" })
}

fn fail_text(e: AppError) -> String {
    let p = to_payload(&e);
    format!("{} Saran: {}", p.message, p.hint)
}

/// Returns the report and whether everything needed is usable.
pub fn report(args: &CliArgs, models_dir: &Path) -> (String, bool) {
    let mut out = vec![format!("Folder model: {}", models_dir.display())];
    let mut all_ok = true;
    let mut add = |ok: bool, what: &str, detail: String| {
        all_ok &= ok;
        out.push(line(ok, what, &detail));
    };

    let vad_path = models_dir.join("silero_vad.onnx");
    match SileroModel::load(&vad_path) {
        Ok(_) => add(true, "Silero VAD", vad_path.display().to_string()),
        Err(e) => add(false, "Silero VAD", fail_text(e.into())),
    }

    let model = resolve_model(args.engine, args.model.as_deref(), models_dir);
    match create_engine(&EngineConfig::new(args.engine, &model)) {
        Ok(e) => add(true, &format!("Mesin {}", e.name()), model.display().to_string()),
        Err(e) => add(false, "Mesin ucapan", fail_text(e.into())),
    }

    match SystemMicPermission.status() {
        MicAuth::Authorized => add(true, "Izin Microphone", "diberikan".into()),
        MicAuth::NotDetermined => add(true, "Izin Microphone", "belum ditanyakan; macOS akan bertanya saat sesi pertama".into()),
        MicAuth::Denied => add(false, "Izin Microphone", "ditolak. Buka System Settings > Privacy & Security > Microphone".into()),
    }

    match MacosVersion::current().map(|v| (v, select_loopback_backend(v))) {
        Some((v, Ok(b))) => add(true, "Audio sistem", format!("macOS {v}, backend {b:?}")),
        Some((v, Err(_))) => add(false, "Audio sistem", format!("macOS {v} di bawah 13")),
        None => add(false, "Audio sistem", "versi macOS tidak terbaca".into()),
    }
    (out.join("\n"), all_ok)
}
