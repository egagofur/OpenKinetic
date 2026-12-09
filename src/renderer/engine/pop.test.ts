import { describe, expect, it } from "vitest";
import pop from "../../../presets/pop.json";
import type { RenderConfig, WordPayload } from "@/types/subtitle-event";
import { ManualClock } from "./clock";
import { AnimationEngine } from "./engine";
import { layoutPages } from "./layout";
import type { TextMeasurer } from "./types";

/** 10 px per character, whatever the font. */
const measurer: TextMeasurer = { width: (text) => text.length * 10 };
const config = pop as RenderConfig;
// 100 px wide, two lines of 20 px, 10 px gaps.
const small: RenderConfig = { ...config, max_width_px: 100, font_size_px: 10, line_height: 2, max_height_px: 40 };

function make() {
  const clock = new ManualClock(1000);
  const engine = new AnimationEngine({ clock, measurer, config: small });
  return { clock, engine };
}

const w = (op: WordPayload["op"], index: number, text?: string): WordPayload => ({
  op, segment_id: 1, index, text, start_ms: 0, end_ms: 10, revision: 1, timestamp_quality: "word",
});

const shown = (engine: AnimationEngine) => engine.tick().frame.words.map((x) => [x.text, x.x, x.y]);

describe("pop style", () => {
  it("the preset fits two lines and keeps the card timing", () => {
    expect(Math.floor(config.max_height_px / (config.font_size_px * config.line_height))).toBe(2);
    expect([config.enter_ms, config.crossfade_ms, config.exit_ms, config.display_ms]).toEqual([150, 100, 300, 6000]);
    expect(config.style).toBe("pop");
  });

  it("centres every line", () => {
    const r = layoutPages([{ id: "a", text: "abc" }, { id: "b", text: "de" }], measurer, "", 100, 20, 2, 10);
    // 30 + 10 + 20 = 60 wide, so the line starts at 20.
    expect([...r.positions.entries()]).toEqual([["a", { x: 20, y: 0 }], ["b", { x: 60, y: 0 }]]);
  });

  it("starts a new page when a word would open a third line, and the old page leaves at once", () => {
    const { engine } = make();
    ["satu", "dua", "tiga", "empat"].forEach((t, i) => engine.apply(w("add", i, t)));
    // "satu dua" (80) fits line 1, "tiga" goes to line 2, "empat" joins it (40 + 10 + 50 = 100).
    expect(shown(engine).map((x) => x[0])).toEqual(["satu", "dua", "tiga", "empat"]);
    engine.apply(w("add", 4, "lima"));
    expect(shown(engine)).toEqual([["lima", 30, 0]]);
  });

  it("drops committed words of earlier pages but keeps tentative ones for later events", () => {
    const { engine } = make();
    ["satu", "dua", "tiga", "empat"].forEach((t, i) => engine.apply(w("add", i, t)));
    [0, 1, 2].forEach((i) => engine.apply(w("commit", i, ["satu", "dua", "tiga"][i])));
    engine.apply(w("add", 4, "lima"));
    engine.tick();
    // "empat" is still tentative: a commit for it must still land, it just is not on screen.
    engine.apply(w("commit", 3, "empat"));
    engine.apply(w("commit", 4, "lima"));
    expect(shown(engine).map((x) => x[0])).toEqual(["lima"]);
  });

  it("a word the recognizer takes back goes at once, and the line re-centres", () => {
    const { engine } = make();
    engine.apply(w("add", 0, "abc"));
    engine.apply(w("add", 1, "de"));
    engine.apply(w("remove", 1));
    expect(shown(engine)).toEqual([["abc", 35, 0]]);
  });

  it("the whole page fades together display_ms after its last word was committed", () => {
    const { clock, engine } = make();
    engine.apply(w("add", 0, "halo"));
    engine.apply(w("commit", 0, "halo"));
    clock.advance(3000);
    engine.apply(w("add", 1, "lagi"));
    engine.apply(w("commit", 1, "lagi"));
    clock.advance(5999);
    expect(engine.tick().frame.words.map((x) => x.phase)).toEqual(["committed", "committed"]);
    clock.advance(1);
    expect(engine.tick().frame.words.map((x) => x.phase)).toEqual(["exiting", "exiting"]);
    clock.advance(config.exit_ms);
    expect(engine.tick().frame.words).toEqual([]);
  });

  it("sleeps until the page expires", () => {
    const { clock, engine } = make();
    engine.apply(w("add", 0, "halo"));
    engine.apply(w("commit", 0, "halo"));
    clock.advance(500);
    expect(engine.tick().nextWakeMs).toBe(5500);
  });
});
