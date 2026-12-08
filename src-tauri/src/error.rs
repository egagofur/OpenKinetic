//! Application errors. Every error names its component and a fix (Requirement 14.1, Property 19).
//! Messages never contain speech content.

use crate::events::schema::ErrorPayload;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AppError {
    #[error("permission denied: {permission}")]
    PermissionDenied { permission: String },
    #[error("no input device")]
    NoInputDevice,
    #[error("input device lost")]
    DeviceLost,
    #[error("unsupported platform: {detail}")]
    UnsupportedPlatform { detail: String },
    #[error("model failed to load: {path}")]
    ModelLoadFailed { path: String, reason: String },
    #[error("inference failed for segment {segment_id}")]
    InferenceFailed { segment_id: u64 },
    #[error("port {port} is already in use")]
    PortInUse { port: u16 },
    #[error("overlay window failed: {detail}")]
    OverlayFailed { detail: String },
}

pub fn to_payload(err: &AppError) -> ErrorPayload {
    let (component, code, message, hint, fatal): (&str, &str, String, String, bool) = match err {
        AppError::PermissionDenied { permission } => (
            "audio",
            "PermissionDenied",
            format!("Izin {permission} belum diberikan."),
            format!("Buka System Settings > Privacy & Security > {permission} dan aktifkan OpenKinetic, lalu mulai ulang sesi."),
            true,
        ),
        AppError::NoInputDevice => (
            "audio",
            "NoInputDevice",
            "Tidak ada perangkat input audio.".into(),
            "Sambungkan mikrofon atau pilih sumber System audio.".into(),
            true,
        ),
        AppError::DeviceLost => (
            "audio",
            "DeviceLost",
            "Perangkat input terputus saat sesi berjalan.".into(),
            "Sambungkan kembali perangkat lalu mulai sesi baru.".into(),
            true,
        ),
        AppError::UnsupportedPlatform { detail } => (
            "audio",
            "UnsupportedPlatform",
            format!("Platform belum didukung: {detail}."),
            "Perbarui macOS ke versi 13 atau lebih baru.".into(),
            true,
        ),
        AppError::ModelLoadFailed { path, reason } => (
            "speech",
            "ModelLoadFailed",
            if reason.is_empty() { format!("Model tidak dapat dimuat dari {path}.") } else { format!("Model tidak dapat dimuat dari {path}: {reason}") },
            "Ikuti docs/setup-models.md untuk menaruh model di folder models/.".into(),
            true,
        ),
        AppError::InferenceFailed { segment_id } => (
            "speech",
            "InferenceFailed",
            format!("Inferensi gagal pada segmen {segment_id}."),
            "Sesi berlanjut. Jika berulang, coba model yang lebih kecil.".into(),
            false,
        ),
        AppError::PortInUse { port } => (
            "server",
            "PortInUse",
            format!("Port {port} sudah dipakai."),
            "Tutup aplikasi lain yang memakai port itu, atau jalankan dengan --port <nomor>.".into(),
            true,
        ),
        AppError::OverlayFailed { detail } => (
            "overlay",
            "OverlayFailed",
            format!("Jendela overlay gagal dibuat: {detail}."),
            "Jalankan dengan --no-overlay dan gunakan OBS Browser Source.".into(),
            false,
        ),
    };
    ErrorPayload { component: component.into(), code: code.into(), message, hint, fatal }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<AppError> {
        vec![
            AppError::PermissionDenied { permission: "Microphone".into() },
            AppError::NoInputDevice,
            AppError::DeviceLost,
            AppError::UnsupportedPlatform { detail: "macOS 12".into() },
            AppError::ModelLoadFailed { path: "models/ggml-small.bin".into(), reason: "gone".into() },
            AppError::InferenceFailed { segment_id: 3 },
            AppError::PortInUse { port: 8787 },
            AppError::OverlayFailed { detail: "no display".into() },
        ]
    }

    #[test]
    fn every_error_has_component_and_hint() {
        for e in all() {
            let p = to_payload(&e);
            assert!(["audio", "vad", "speech", "server", "overlay"].contains(&p.component.as_str()), "{e:?}");
            assert!(!p.code.is_empty() && !p.message.is_empty() && !p.hint.is_empty(), "{e:?}");
        }
    }

    #[test]
    fn port_in_use_names_the_port() {
        let p = to_payload(&AppError::PortInUse { port: 8787 });
        assert!(p.message.contains("8787"));
        assert_eq!(p.component, "server");
    }

    #[test]
    fn permission_denied_names_the_permission() {
        let p = to_payload(&AppError::PermissionDenied { permission: "Screen & System Audio Recording".into() });
        assert!(p.message.contains("Screen & System Audio Recording"));
        assert!(p.hint.contains("Screen & System Audio Recording"));
    }
}
