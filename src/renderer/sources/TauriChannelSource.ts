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
    let open = true;
    try {
      const channel = new Channel<SubtitleEnvelope>();
      channel.onmessage = (env) => {
        if (open) on(env);
      };
      // The backend forwarding thread ends by itself when this webview goes away.
      invoke("subscribe_events", { onEvent: channel }).catch((e: unknown) => console.error("subscribe_events failed", e));
    } catch (e) {
      // Outside the Tauri shell (a plain browser tab) there is no IPC. The page stays usable, just silent.
      console.error("Tauri IPC unavailable", e);
    }
    return () => {
      open = false;
    };
  }
}
