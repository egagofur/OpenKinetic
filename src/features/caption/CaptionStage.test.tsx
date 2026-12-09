import { act, render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { parsePreset } from "@/features/presets/presetSchema";
import type { SubtitleSource } from "@/renderer/sources/types";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import pop from "../../../presets/pop.json";
import aelRun from "../../../presets/ael-run.json";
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
});
