import type { SubtitleEnvelope } from "@/types/subtitle-event";

/** A stream of envelopes: the Tauri Channel for the overlay, a WebSocket for OBS. */
export interface SubtitleSource {
  /** Starts delivering envelopes to `on`. Returns a function that stops and releases the source. */
  subscribe(on: (envelope: SubtitleEnvelope) => void): () => void;
}
