//! OpenKinetic core: audio capture, speech-to-text, reconciliation and event delivery.

pub mod audio;
pub mod bench;
pub mod error;
pub mod events;
pub mod metrics;
pub mod pipeline;
pub mod redact;
pub mod speech;
pub mod vad;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running OpenKinetic");
}
