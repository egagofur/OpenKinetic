import type { SubtitleEnvelope } from "@/types/subtitle-event";
import type { SubtitleSource } from "./types";

export interface WebSocketLike {
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  onerror: ((ev: unknown) => void) | null;
  close(): void;
}

export interface WebSocketSourceOptions {
  url: string;
  /** Test seam. Defaults to the browser's WebSocket. */
  create?: (url: string) => WebSocketLike;
  setTimer?: (cb: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  minDelayMs?: number;
  maxDelayMs?: number;
}

/** Same address the OBS page was loaded from. */
export function defaultWebSocketUrl(loc: Pick<Location, "host" | "protocol"> = window.location): string {
  return `${loc.protocol === "https:" ? "wss" : "ws"}://${loc.host}/ws`;
}

function parse(data: unknown): SubtitleEnvelope | null {
  if (typeof data !== "string") return null;
  try {
    const v: unknown = JSON.parse(data);
    if (typeof v === "object" && v !== null && typeof (v as { v?: unknown }).v === "number" && typeof (v as { seq?: unknown }).seq === "number") {
      return v as SubtitleEnvelope;
    }
  } catch {
    // Not JSON: ignore.
  }
  return null;
}

/**
 * Receives envelopes from the local server. When the connection drops it reconnects with growing delays;
 * the server then sends `session_started` and a snapshot again, so the caption recovers by itself.
 * Unknown event types pass through untouched: the consumer ignores them (protocol rule 3).
 */
export class WebSocketSource implements SubtitleSource {
  private readonly o: Required<WebSocketSourceOptions>;

  constructor(o: WebSocketSourceOptions) {
    this.o = {
      create: (url) => new WebSocket(url) as unknown as WebSocketLike,
      setTimer: (cb, ms) => setTimeout(cb, ms),
      clearTimer: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
      minDelayMs: 250,
      maxDelayMs: 5000,
      ...o,
    };
  }

  subscribe(on: (envelope: SubtitleEnvelope) => void): () => void {
    let stopped = false;
    let socket: WebSocketLike | null = null;
    let timer: unknown = null;
    let delay = this.o.minDelayMs;

    const connect = (): void => {
      if (stopped) return;
      const ws = this.o.create(this.o.url);
      socket = ws;
      ws.onopen = () => {
        delay = this.o.minDelayMs;
      };
      ws.onmessage = (ev) => {
        const env = parse(ev.data);
        if (env && !stopped) on(env);
      };
      ws.onclose = () => {
        if (stopped || socket !== ws) return;
        timer = this.o.setTimer(connect, delay);
        delay = Math.min(delay * 2, this.o.maxDelayMs);
      };
      ws.onerror = () => {
        // `onclose` follows and schedules the retry.
      };
    };

    connect();
    return () => {
      stopped = true;
      if (timer !== null) this.o.clearTimer(timer);
      const s = socket;
      socket = null;
      s?.close();
    };
  }
}
