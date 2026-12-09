import { act, render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { parsePreset } from "@/features/presets/presetSchema";
import type { SubtitleSource } from "@/renderer/sources/types";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import pop from "../../../presets/pop.json";
import aelRun from "../../../presets/ael-run.json";
import neon from "../../../presets/neon.json";
import { CaptionStage } from "./CaptionStage";

/** A source the test drives by hand. */
function manualSource() {
  let listener: ((env: SubtitleEnvelope) => void) | null = null;
  const source: SubtitleSource = {
    subscribe(on) {
      listener = on;
      return () => {
        listener = null;
      };
    },
  };
  return { source, emit: (env: SubtitleEnvelope) => act(() => listener?.(env)) };
}

const started = (withObs: boolean): SubtitleEnvelope => ({
  v: 1,
  seq: 1,
  session_id: "s",
  t_ms: 0,
  type: "session_started",
  config: parsePreset(pop),
  ...(withObs ? { obs_config: parsePreset(aelRun) } : {}),
});

const styleOf = (container: HTMLElement) => container.querySelector(".ok-card")?.getAttribute("data-style");

describe("CaptionStage", () => {
  it("OBS draws the session's OBS look while the overlay keeps its own", () => {
    const obs = manualSource();
    const overlay = manualSource();
    const a = render(<CaptionStage source={obs.source} target="obs" />);
    const b = render(<CaptionStage source={overlay.source} />);
    obs.emit(started(true));
    overlay.emit(started(true));
    expect(styleOf(a.container)).toBe("ael-run");
    expect(styleOf(b.container)).toBe("pop");
  });

  it("OBS falls back to the overlay's look when the session has no OBS look", () => {
    const obs = manualSource();
    const { container } = render(<CaptionStage source={obs.source} target="obs" />);
    obs.emit(started(false));
    expect(styleOf(container)).toBe("pop");
  });

  it("a style change mid-session redraws the same words in the new look", () => {
    const overlay = manualSource();
    const { container } = render(<CaptionStage source={overlay.source} />);
    overlay.emit(started(false));
    overlay.emit({ v: 1, seq: 2, session_id: "s", t_ms: 10, type: "word", op: "add", segment_id: 1, index: 0, text: "halo", start_ms: 0, end_ms: 100, revision: 0, timestamp_quality: "word" });
    const before = container.textContent;
    expect(before).toContain("halo");
    overlay.emit({ v: 1, seq: 3, session_id: "s", t_ms: 20, type: "style_changed", config: parsePreset(neon) });
    expect(styleOf(container)).toBe("neon");
    expect(container.textContent).toContain("halo");
  });
});
