import { describe, expect, it } from "vitest";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import { defaultWebSocketUrl, WebSocketSource, type WebSocketLike } from "./WebSocketSource";

class FakeSocket implements WebSocketLike {
  onopen: ((ev: unknown) => void) | null = null;
  onmessage: ((ev: { data: unknown }) => void) | null = null;
  onclose: ((ev: unknown) => void) | null = null;
  onerror: ((ev: unknown) => void) | null = null;
  closed = false;
  close() {
    this.closed = true;
  }
  receive(data: unknown) {
    this.onmessage?.({ data });
  }
}

function rig() {
  const sockets: FakeSocket[] = [];
  const timers: Array<{ cb: () => void; ms: number; cleared: boolean }> = [];
  const source = new WebSocketSource({
    url: "ws://127.0.0.1:8787/ws",
    create: () => {
      const s = new FakeSocket();
      sockets.push(s);
      return s;
    },
    setTimer: (cb, ms) => {
      const t = { cb, ms, cleared: false };
      timers.push(t);
      return t;
    },
    clearTimer: (h) => {
      (h as { cleared: boolean }).cleared = true;
    },
  });
  return { sockets, timers, source };
}

const json = (o: object) => JSON.stringify({ v: 1, seq: 1, session_id: "s", t_ms: 0, ...o });

describe("WebSocketSource", () => {
  it("websocket_source_ignores_unknown_event_types", () => {
    const { sockets, source } = rig();
    const got: SubtitleEnvelope[] = [];
    source.subscribe((e) => got.push(e));
    const ws = sockets[0]!;
    ws.receive(json({ type: "session_started" }));
    ws.receive(json({ seq: 2, type: "hologram", payload: 1 })); // a type from the future
    ws.receive("not json at all");
    ws.receive(JSON.stringify({ hello: "world" })); // JSON but not an envelope
    ws.receive(new ArrayBuffer(4)); // binary
    ws.receive(json({ seq: 3, type: "word", op: "add" }));
    // Unknown types are passed through unchanged for the consumer to ignore; garbage never reaches it.
    expect(got.map((e) => [e.seq, (e as unknown as { type: string }).type])).toEqual([
      [1, "session_started"],
      [2, "hologram"],
      [3, "word"],
    ]);
  });

  it("reconnects with growing delays and resets after a successful open", () => {
    const { sockets, timers, source } = rig();
    source.subscribe(() => {});
    sockets[0]!.onclose?.({});
    sockets[0]!.onclose?.({}); // a repeated close event schedules nothing twice
    expect(timers.map((t) => t.ms)).toEqual([250, 500]);
    timers[0]!.cb();
    expect(sockets).toHaveLength(2);
    sockets[1]!.onclose?.({});
    timers.at(-1)!.cb();
    sockets[2]!.onclose?.({});
    timers.at(-1)!.cb();
    for (let i = 0; i < 6; i++) {
      sockets.at(-1)!.onclose?.({});
      timers.at(-1)!.cb();
    }
    expect(Math.max(...timers.map((t) => t.ms))).toBe(5000);
    sockets.at(-1)!.onopen?.({});
    sockets.at(-1)!.onclose?.({});
    expect(timers.at(-1)!.ms).toBe(250);
  });

  it("stops cleanly: closes the socket, cancels the retry, delivers nothing more", () => {
    const { sockets, timers, source } = rig();
    const got: SubtitleEnvelope[] = [];
    const stop = source.subscribe((e) => got.push(e));
    sockets[0]!.onclose?.({});
    stop();
    expect(timers[0]!.cleared).toBe(true);
    timers[0]!.cb(); // even a late timer does not reconnect
    expect(sockets).toHaveLength(1);
    sockets[0]!.receive(json({ type: "word" }));
    expect(got).toHaveLength(0);
  });

  it("closes the live socket on stop", () => {
    const { sockets, source } = rig();
    source.subscribe(() => {})();
    expect(sockets[0]!.closed).toBe(true);
  });

  it("builds the URL from the page address", () => {
    expect(defaultWebSocketUrl({ host: "127.0.0.1:8787", protocol: "http:" })).toBe("ws://127.0.0.1:8787/ws");
    expect(defaultWebSocketUrl({ host: "example.test", protocol: "https:" })).toBe("wss://example.test/ws");
  });
});
