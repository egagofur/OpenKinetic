//! WebSocket endpoint: one subscription per client, so a slow or closed client never affects another.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};

use crate::events::hub::EventHub;

pub async fn serve_client(mut socket: WebSocket, hub: Arc<EventHub>) {
    // `session_started` and a snapshot come first, then every envelope after it (Requirement 12.5).
    let mut sub = hub.subscribe();
    loop {
        tokio::select! {
            env = sub.recv() => {
                let Some(env) = env else { break };
                let Ok(json) = serde_json::to_string(&env) else { continue };
                if socket.send(Message::Text(json.into())).await.is_err() {
                    break; // this client is gone; others are untouched (Requirement 12.7)
                }
            }
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {} // clients send nothing we need; pings are answered by axum
            }
        }
    }
}
