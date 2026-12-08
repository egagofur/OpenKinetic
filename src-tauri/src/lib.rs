//! OpenKinetic core: audio capture, speech-to-text, reconciliation and event delivery.

pub mod audio;
pub mod error;
pub mod events;
pub mod redact;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running OpenKinetic");
}
