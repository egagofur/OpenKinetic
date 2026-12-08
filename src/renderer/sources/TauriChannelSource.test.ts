import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SubtitleEnvelope } from "@/types/subtitle-event";

const state = vi.hoisted(() => ({ channels: [] as Array<{ onmessage: (e: unknown) => void }>, invoked: [] as Array<[string, unknown]> }));

vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {
    onmessage: (e: unknown) => void = () => {};
    constructor() {
      state.channels.push(this);
    }
  },
  invoke: (cmd: string, args: unknown) => {
    state.invoked.push([cmd, args]);
    return Promise.resolve();
  },
}));

import { TauriChannelSource } from "./TauriChannelSource";

const env = (seq: number, type: string): SubtitleEnvelope => ({ v: 1, seq, session_id: "s", t_ms: 0, type } as unknown as SubtitleEnvelope);

describe("TauriChannelSource", () => {
  beforeEach(() => {
    state.channels.length = 0;
    state.invoked.length = 0;
  });

  it("channel_source_delivers_snapshot_first", () => {
    const got: SubtitleEnvelope[] = [];
    new TauriChannelSource().subscribe((e) => got.push(e));
    expect(state.invoked).toHaveLength(1);
    expect(state.invoked[0]![0]).toBe("subscribe_events");
    expect((state.invoked[0]![1] as { onEvent: unknown }).onEvent).toBe(state.channels[0]);
    // The backend orders session_started, snapshot, then the stream; the source must not reorder or drop them.
    const ch = state.channels[0]!;
    [env(1, "session_started"), env(5, "snapshot"), env(6, "word")].forEach((e) => ch.onmessage(e));
    expect(got.map((e) => [e.seq, (e as unknown as { type: string }).type])).toEqual([
      [1, "session_started"],
      [5, "snapshot"],
      [6, "word"],
    ]);
  });

  it("stops delivering after the returned function is called", () => {
    const got: SubtitleEnvelope[] = [];
    const stop = new TauriChannelSource().subscribe((e) => got.push(e));
    state.channels[0]!.onmessage(env(1, "word"));
    stop();
    state.channels[0]!.onmessage(env(2, "word"));
    expect(got).toHaveLength(1);
  });
});
