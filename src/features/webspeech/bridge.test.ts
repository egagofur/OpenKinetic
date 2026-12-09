import { describe, expect, it } from "vitest";
import { WebSpeechBridge, type BridgeState, type RecognitionLike, type ResultEventLike, type SocketLike } from "./bridge";

class FakeRec implements RecognitionLike {
  lang = "";
  continuous = false;
  interimResults = false;
  maxAlternatives = 0;
  onresult: ((e: ResultEventLike) => void) | null = null;
  onerror: ((e: { error: string }) => void) | null = null;
  onend: (() => void) | null = null;
  onstart: (() => void) | null = null;
  started = 0;
  aborted = false;
  start() {
    this.started++;
    this.onstart?.();
  }
  stop() {}
  abort() {
    this.aborted = true;
  }
  /** Emits Chrome's cumulative results array; `changedFrom` is `resultIndex`. */
  emit(changedFrom: number, results: Array<[string, boolean]>) {
    const list = Object.assign(
      results.map(([t, f]) => Object.assign({ isFinal: f }, { 0: { transcript: t } })),
      { length: results.length },
    );
    this.onresult?.({ resultIndex: changedFrom, results: list as unknown as ResultEventLike["results"] });
  }
}

class FakeSocket implements SocketLike {
  readyState = 0;
  sent: Array<Record<string, unknown>> = [];
  closed = false;
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  send(d: string) {
    this.sent.push(JSON.parse(d));
  }
  close() {
    this.closed = true;
  }
  open() {
    this.readyState = 1;
    this.onopen?.();
  }
}

function rig() {
  const recs: FakeRec[] = [];
  const socket = new FakeSocket();
  const states: BridgeState[] = [];
  const timers: Array<{ cb: () => void; ms: number }> = [];
  let t = 1000;
  const bridge = new WebSpeechBridge({
    createRecognition: () => {
      const r = new FakeRec();
      recs.push(r);
      return r;
    },
    createSocket: () => socket,
    lang: "id-ID",
    now: () => t,
    setTimer: (cb, ms) => timers.push({ cb, ms }),
    clearTimer: () => {},
    onState: (s) => states.push(s),
  });
  return { bridge, recs, socket, states, timers, advance: (ms: number) => (t += ms) };
}

const hyps = (s: FakeSocket) => s.sent.filter((m) => m.t === "hyp");

describe("WebSpeechBridge", () => {
  it("configures Chrome for continuous Indonesian with interim results, after the socket opens", () => {
    const { bridge, recs, socket, states } = rig();
    bridge.start();
    expect(recs).toHaveLength(0);
    socket.open();
    expect(recs[0]).toMatchObject({ lang: "id-ID", continuous: true, interimResults: true, maxAlternatives: 1 });
    expect(states).toEqual(["connecting", "listening"]);
    expect(socket.sent[0]).toEqual({ t: "listening" });
  });

  it("sends each result with rising revisions, its final, and an elapsed duration", () => {
    const { bridge, recs, socket, advance } = rig();
    bridge.start();
    socket.open();
    const r = recs[0]!;
    r.emit(0, [["tolong", false]]);
    advance(400);
    r.emit(0, [["tolong deploy", false]]);
    advance(600);
    r.emit(0, [["tolong deploy ke production", true]]);
    advance(100);
    r.emit(1, [["tolong deploy ke production", true], ["sekarang", false]]);
    expect(hyps(socket)).toEqual([
      { t: "hyp", seg: 0, rev: 1, final: false, text: "tolong", dur_ms: 0 },
      { t: "hyp", seg: 0, rev: 2, final: false, text: "tolong deploy", dur_ms: 400 },
      { t: "hyp", seg: 0, rev: 3, final: true, text: "tolong deploy ke production", dur_ms: 1000 },
      { t: "hyp", seg: 1, rev: 1, final: false, text: "sekarang", dur_ms: 0 },
    ]);
  });

  it("keeps segment numbers unique across Chrome's automatic restarts", () => {
    const { bridge, recs, socket, timers, states } = rig();
    bridge.start();
    socket.open();
    recs[0]!.emit(0, [["satu", true], ["dua", true]]);
    recs[0]!.onend?.();
    expect(states.at(-1)).toBe("restarting");
    expect(timers[0]!.ms).toBe(250);
    timers[0]!.cb();
    expect(recs).toHaveLength(2);
    recs[1]!.emit(0, [["tiga", true]]);
    expect(hyps(socket).map((m) => m.seg)).toEqual([0, 1, 2]);
  });

  it("forwards errors, and stops retrying when the microphone is blocked until the user retries", () => {
    const { bridge, recs, socket, timers, states } = rig();
    bridge.start();
    socket.open();
    recs[0]!.onerror?.({ error: "not-allowed" });
    recs[0]!.onend?.();
    expect(socket.sent).toContainEqual({ t: "error", code: "not-allowed" });
    expect(states.at(-1)).toBe("blocked");
    expect(timers).toHaveLength(0);
    bridge.retry();
    expect(recs).toHaveLength(2);
  });

  it("backs off when restarts fail repeatedly", () => {
    const { bridge, recs, socket, timers } = rig();
    bridge.start();
    socket.open();
    for (let i = 0; i < 6; i++) {
      recs.at(-1)!.onend?.();
      timers.at(-1)!.cb();
    }
    expect(timers.map((t) => t.ms)).toEqual([250, 500, 1000, 2000, 4000, 4000]);
  });

  it("a healthy run resets the retry delay", () => {
    const { bridge, recs, socket, timers, advance } = rig();
    bridge.start();
    socket.open();
    recs.at(-1)!.onend?.();
    timers.at(-1)!.cb();
    recs.at(-1)!.onend?.();
    expect(timers.at(-1)!.ms).toBe(500);
    timers.at(-1)!.cb();
    advance(60_000); // Chrome listened for a minute, then ended normally
    recs.at(-1)!.onend?.();
    expect(timers.at(-1)!.ms).toBe(250);
  });

  it("stops listening when the session ends and the socket closes", () => {
    const { bridge, recs, socket, states } = rig();
    bridge.start();
    socket.open();
    socket.onclose?.();
    expect(recs[0]!.aborted).toBe(true);
    expect(states.at(-1)).toBe("ended");
    recs[0]!.onend?.();
    expect(recs).toHaveLength(1);
  });

  it("reports unsupported browsers", () => {
    const states: BridgeState[] = [];
    new WebSpeechBridge({
      createRecognition: null,
      createSocket: () => new FakeSocket(),
      lang: "id-ID",
      now: () => 0,
      setTimer: () => 0,
      clearTimer: () => {},
      onState: (s) => states.push(s),
    }).start();
    expect(states).toEqual(["unsupported"]);
  });

  it("skips empty interim results but keeps an empty final so stale words are removed", () => {
    const { bridge, recs, socket } = rig();
    bridge.start();
    socket.open();
    recs[0]!.emit(0, [[" ", false]]);
    recs[0]!.emit(0, [["", true]]);
    expect(hyps(socket)).toEqual([{ t: "hyp", seg: 0, rev: 1, final: true, text: "", dur_ms: 0 }]);
  });
  it("treats all interim entries as one segment, so Chrome splitting and merging them never shows a word twice", () => {
    const { bridge, recs, socket } = rig();
    bridge.start();
    socket.open();
    const rec = recs[0]!;
    rec.emit(0, [["halo", true]]);
    rec.emit(1, [["halo", true], ["Hello", false], ["guys", false]]);
    rec.emit(1, [["halo", true], ["Hello guys", false]]);
    rec.emit(1, [["halo", true], ["Hello guys", false], ["apa", false]]);
    rec.emit(1, [["halo", true], ["Hello guys", true], ["apa kabar", false]]);
    rec.emit(1, [["halo", true], ["Hello guys", true], ["apa kabar", false]]);
    expect(hyps(socket).map(({ seg, final, text }) => [seg, final, text])).toEqual([
      [0, true, "halo"],
      [1, false, "Hello guys"],
      [1, false, "Hello guys apa"],
      [1, true, "Hello guys"],
      [2, false, "apa kabar"],
    ]);
  });

  it("commits interim text left open when Chrome ends a run", () => {
    const { bridge, recs, socket } = rig();
    bridge.start();
    socket.open();
    recs[0]!.emit(0, [["tolong deploy", false]]);
    recs[0]!.onend?.();
    expect(hyps(socket).at(-1)).toEqual({ t: "hyp", seg: 0, rev: 2, final: true, text: "tolong deploy", dur_ms: 0 });
  });
});
