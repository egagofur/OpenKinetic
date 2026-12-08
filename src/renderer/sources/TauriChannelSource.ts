import { Channel, invoke } from "@tauri-apps/api/core";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import type { SubtitleSource } from "./types";

/**
 * Receives envelopes from the Rust side through a Tauri Channel (overlay window).
 * The backend sends `session_started` and a snapshot before anything else, so a window that opens
 * mid-sentence catches up on its own.
 */
export class TauriChannelSource implements SubtitleSource {
  subscribe(on: (envelope: SubtitleEnvelope) => void): () => void {
    const channel = new Channel<SubtitleEnvelope>();
    let open = true;
    channel.onmessage = (env) => {
      if (open) on(env);
    };
    // The backend forwarding thread ends by itself when this webview goes away.
    void invoke("subscribe_events", { onEvent: channel });
    return () => {
      open = false;
    };
  }
}
