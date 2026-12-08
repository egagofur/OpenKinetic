//! Every way a session can fail names the component and a fix (Requirement 14.1, Property 19).

use openkinetic_lib::audio::{AudioError, Permission};
use openkinetic_lib::error::{to_payload, AppError};
use openkinetic_lib::server::ServerError;
use openkinetic_lib::speech::{SegmentId, SpeechError};
use openkinetic_lib::vad::VadError;

fn all() -> Vec<(&'static str, AppError)> {
    let mut v: Vec<(&'static str, AppError)> = vec![];
    for p in [Permission::Microphone, Permission::ScreenRecording, Permission::AudioCapture] {
        v.push(("audio", AudioError::PermissionDenied { permission: p }.into()));
    }
    v.push(("audio", AudioError::NoInputDevice.into()));
    v.push(("audio", AudioError::DeviceLost.into()));
    v.push(("audio", AudioError::Unsupported { macos: "12.7".into() }.into()));
    v.push(("audio", AudioError::Backend { source_message: "boom".into() }.into()));
    v.push(("speech", VadError::ModelLoad { path: "models/silero_vad.onnx".into(), reason: "gone".into() }.into()));
    v.push(("speech", VadError::Inference("x".into()).into()));
    v.push(("speech", SpeechError::ModelLoadFailed { path: "models/m.bin".into(), reason: "gone".into() }.into()));
    v.push(("speech", SpeechError::InferenceFailed { segment_id: SegmentId(7), reason: "x".into() }.into()));
    v.push(("speech", SpeechError::BackendUnavailable { name: "whisper" }.into()));
    v.push(("server", ServerError::PortInUse { port: 8787 }.into()));
    v.push(("overlay", ServerError::Io("x".into()).into()));
    v.push(("overlay", AppError::OverlayFailed { detail: "no display".into() }));
    v
}

#[test]
fn every_error_has_component_and_hint() {
    for (component, e) in all() {
        let p = to_payload(&e);
        assert_eq!(p.component, component, "{e:?}");
        assert!(!p.code.is_empty() && !p.message.trim().is_empty() && !p.hint.trim().is_empty(), "{e:?}");
        assert!(p.message.len() < 300 && p.hint.len() < 300);
    }
}

#[test]
fn permission_errors_name_the_exact_setting() {
    let p = to_payload(&AudioError::PermissionDenied { permission: Permission::ScreenRecording }.into());
    assert!(p.message.contains("Screen & System Audio Recording") && p.hint.contains("Privacy & Security"));
    let p = to_payload(&AudioError::PermissionDenied { permission: Permission::Microphone }.into());
    assert!(p.message.contains("Microphone") && p.hint.contains("Microphone"));
}

#[test]
fn errors_name_the_path_or_port_that_is_wrong() {
    assert!(to_payload(&ServerError::PortInUse { port: 9123 }.into()).message.contains("9123"));
    let p = to_payload(&SpeechError::ModelLoadFailed { path: "models/ggml-small.bin".into(), reason: "x".into() }.into());
    assert!(p.message.contains("models/ggml-small.bin") && p.hint.contains("setup-models.md"));
}

#[test]
fn errors_serialise_for_the_wire_with_every_field() {
    let p = to_payload(&AudioError::DeviceLost.into());
    let v = serde_json::to_value(&p).unwrap();
    for k in ["component", "code", "message", "hint", "fatal"] {
        assert!(v.get(k).is_some(), "{k}");
    }
}
