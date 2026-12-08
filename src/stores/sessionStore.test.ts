import { describe, expect, it, vi } from "vitest";
import type { ErrorPayload, SubtitleEnvelope } from "@/types/subtitle-event";
import { createSessionStore, initialSession, reduce, type SessionState } from "./sessionStore";

const err = (over: Partial<ErrorPayload> = {}): ErrorPayload => ({
  component: "audio",
  code: "DeviceLost",
  message: "Perangkat terputus.",
  hint: "Sambungkan kembali.",
  fatal: true,
  ...over,
});
const env = (o: object): SubtitleEnvelope => ({ v: 1, seq: 1, session_id: "s1", t_ms: 0, ...o }) as SubtitleEnvelope;

describe("sessionStore", () => {
  it("walks through a normal session", () => {
    let s: SessionState = initialSession;
    s = reduce(s, { type: "startRequested" });
    expect(s.status).toBe("starting");
    s = reduce(s, { type: "started", sessionId: "s1" });
    expect(s).toMatchObject({ status: "running", sessionId: "s1" });
    s = reduce(s, { type: "stopRequested" });
    expect(s.status).toBe("stopping");
    s = reduce(s, { type: "stopped" });
    expect(s).toEqual(initialSession);
  });

  it("stop_clears_all_session_state", () => {
    let s: SessionState = { status: "running", sessionId: "s1", error: null, notices: [err({ fatal: false, code: "Overloaded" })] };
    s = reduce(s, { type: "stopRequested" });
    s = reduce(s, { type: "stopped" });
    expect(s).toEqual(initialSession);
    s = { status: "running", sessionId: "s1", error: null, notices: [err({ fatal: false })] };
    s = reduce(s, { type: "envelope", envelope: env({ type: "session_stopped", reason: "user" }) });
    expect(s).toEqual(initialSession);
  });

  it("start_failure_shows_component_and_hint", () => {
    const e = err({ component: "server", code: "PortInUse", message: "Port 8787 sudah dipakai.", hint: "Pakai --port <nomor>." });
    const s = reduce(reduce(initialSession, { type: "startRequested" }), { type: "startFailed", error: e });
    expect(s.status).toBe("failed");
    expect(s.error).toEqual(e);
    expect(s.error!.component && s.error!.hint).toBeTruthy();
  });

  it("restart_after_failure_begins_clean", () => {
    const failed: SessionState = { status: "failed", sessionId: "old", error: err(), notices: [err({ fatal: false })] };
    const s = reduce(failed, { type: "startRequested" });
    expect(s).toEqual({ status: "starting", sessionId: null, error: null, notices: [] });
  });

  it("a fatal error from the stream fails the session and survives the stop that follows", () => {
    let s: SessionState = { ...initialSession, status: "running", sessionId: "s1" };
    s = reduce(s, { type: "envelope", envelope: env({ type: "error", ...err() }) });
    expect(s.status).toBe("failed");
    s = reduce(s, { type: "envelope", envelope: env({ type: "session_stopped", reason: "error" }) });
    expect(s.status).toBe("failed");
    expect(s.error?.code).toBe("DeviceLost");
  });

  it("non-fatal errors become notices and the list is capped", () => {
    let s: SessionState = { ...initialSession, status: "running", sessionId: "s1" };
    for (let i = 0; i < 8; i++) s = reduce(s, { type: "envelope", envelope: env({ type: "error", ...err({ fatal: false, code: `N${i}` }) }) });
    expect(s.status).toBe("running");
    expect(s.notices.map((n) => n.code)).toEqual(["N3", "N4", "N5", "N6", "N7"]);
  });

  it("ignores word events and a stray stop while idle", () => {
    expect(reduce(initialSession, { type: "envelope", envelope: env({ type: "word", op: "add" }) })).toBe(initialSession);
    expect(reduce(initialSession, { type: "stopRequested" })).toBe(initialSession);
  });

  it("notifies subscribers only when the state changes", () => {
    const store = createSessionStore();
    const fn = vi.fn();
    const off = store.subscribe(fn);
    store.dispatch({ type: "stopRequested" }); // no change
    expect(fn).not.toHaveBeenCalled();
    store.dispatch({ type: "startRequested" });
    expect(fn).toHaveBeenCalledTimes(1);
    off();
    store.dispatch({ type: "started", sessionId: "x" });
    expect(fn).toHaveBeenCalledTimes(1);
  });
});
