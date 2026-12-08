use tauri::ipc::Channel;
use tauri::State;

use super::AppState;
use crate::events::schema::SubtitleEnvelope;

/// Streams envelopes to a webview: `session_started` and a snapshot first, then everything after.
/// The forwarding thread ends when the webview closes its channel.
#[tauri::command]
pub fn subscribe_events(on_event: Channel<SubtitleEnvelope>, state: State<'_, AppState>) {
    let mut sub = state.manager.hub.subscribe();
    std::thread::Builder::new()
        .name("openkinetic-channel".into())
        .spawn(move || {
            while let Some(env) = sub.recv_blocking() {
                if on_event.send(env).is_err() {
                    break;
                }
            }
        })
        .expect("spawn channel forwarder");
}
