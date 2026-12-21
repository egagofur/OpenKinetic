import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { parsePreset } from "@/features/presets/presetSchema";
import type { RenderConfig, WordPayload } from "@/types/subtitle-event";
import { templateOf, wordRole } from "../templates";
import { arrivalS, ARRIVED, bounds, jellyOutline, OUTLINE_POINTS, ring, SETTLE_S, spring, WORD_PACE } from "../view/jelly";
import { ManualClock } from "./clock";
import { AnimationEngine } from "./engine";
import { roleFont } from "./font";
import type { TextMeasurer } from "./types";

const root = path.resolve(import.meta.dirname, "../../..");
const kaca = (): RenderConfig => parsePreset(JSON.parse(readFileSync(path.join(root, "presets/kaca.json"), "utf8")));
const measurer: TextMeasurer = { width: (text) => [...text].length * 10 };
const w = (index: number, text: string, op: WordPayload["op"] = "add"): WordPayload => ({
  op, segment_id: 1, index, text, start_ms: 0, end_ms: 10, revision: 1, timestamp_quality: "word",
});

describe("kaca word roles", () => {
  const t = templateOf("kaca");

  it("sets connecting words small, capitals as key words, the rest plain", () => {
    expect(["yang", "Juga", "di", "kalian", "ya."].map((x) => wordRole(t, x))).toEqual(["filler", "filler", "filler", "filler", "filler"]);
    expect(["AI", "ICON", "UI,", "IKON-IKONNYA"].map((x) => wordRole(t, x))).toEqual(["key", "key", "key", "key"]);
    expect(["Nih", "nih.", "mengurangi", "A", "2026"].map((x) => wordRole(t, x))).toEqual(["plain", "plain", "plain", "plain", "plain"]);
  });

  it("other templates have no roles", () => {
    expect(wordRole(templateOf("pop"), "yang")).toBe("plain");
    expect(wordRole(templateOf("pop"), "AI")).toBe("plain");
  });

  it("each role has its own font, and the engine measures each word with it", () => {
    expect(roleFont("kaca", "filler", 40, "Plus Jakarta Sans")).toBe("italic 500 32px Plus Jakarta Sans");
    expect(roleFont("kaca", "plain", 40, "Plus Jakarta Sans")).toBe("700 40px Plus Jakarta Sans");
    expect(roleFont("kaca", "key", 50, "Plus Jakarta Sans")).toBe(`700 ${50 * 1.12}px Plus Jakarta Sans`);
    const fonts = new Map<string, string>();
    const spy: TextMeasurer = { width: (text, font) => (fonts.set(text, font), measurer.width(text, font)) };
    const config = { ...kaca(), max_width_px: 1000, font_size_px: 10, line_height: 2, max_height_px: 40 };
    const engine = new AnimationEngine({ clock: new ManualClock(0), measurer: spy, config });
    ["yang", "AI", "keren"].forEach((x, i) => engine.apply(w(i, x)));
    engine.tick();
    expect(fonts.get("yang")).toBe(roleFont("kaca", "filler", 10, config.font_family));
    expect(fonts.get("AI")).toBe(roleFont("kaca", "key", 10, config.font_family));
    expect(fonts.get("keren")).toBe(roleFont("kaca", "plain", 10, config.font_family));
  });
});

describe("kaca pages", () => {
  // 10 px a letter, 3 px gap: two five-letter words do not share a 100 px line, so every two words make a page.
  const config = (): RenderConfig => ({ ...kaca(), max_width_px: 100, font_size_px: 10, line_height: 2, max_height_px: 40 });
  const fill = (engine: AnimationEngine) => {
    ["satu1", "dua22", "tiga3", "empat"].forEach((x, i) => {
      engine.apply(w(i, x));
      engine.apply(w(i, x, "commit"));
    });
    engine.tick();
  };

  it("an old page blurs out for 70 ms where it stood when the next page starts", () => {
    const clock = new ManualClock(0);
    const engine = new AnimationEngine({ clock, measurer, config: config() });
    fill(engine);
    const before = new Map(engine.tick().frame.words.map((x) => [x.id, x]));
    expect([...before.values()].map((x) => x.text)).toEqual(["tiga3", "empat"]);
    engine.apply(w(4, "lima5"));
    engine.tick();
    clock.advance(35);
    const mid = engine.tick();
    const leaving = mid.frame.words.filter((x) => x.phase === "exiting");
    expect(leaving.map((x) => x.text)).toEqual(["tiga3", "empat"]);
    for (const l of leaving) {
      expect([l.x, l.y]).toEqual([before.get(l.id)!.x, before.get(l.id)!.y]);
      expect(l.opacity).toBeCloseTo(0.5, 5);
    }
    expect(mid.nextWakeMs).toBe(16);
    clock.advance(40);
    expect(engine.tick().frame.words.map((x) => x.text)).toEqual(["lima5"]);
  });

  it("with reduced motion the old page goes at once", () => {
    const engine = new AnimationEngine({ clock: new ManualClock(0), measurer, config: config(), reducedMotion: true });
    fill(engine);
    engine.apply(w(4, "lima5"));
    expect(engine.tick().frame.words.map((x) => x.text)).toEqual(["lima5"]);
  });
});

describe("kaca jelly plate", () => {
  const em = 40;
  const small = { width: 300, height: 100 };
  const big = { width: 300, height: 160 };

  it("the outline has the same points on every size, so two outlines pair up", () => {
    expect(ring(small, 30)).toHaveLength(OUTLINE_POINTS);
    expect(ring(big, 30)).toHaveLength(OUTLINE_POINTS);
    const b = bounds(ring(small, 30));
    expect([b.x, b.y, b.width, b.height].map((v) => Math.round(v))).toEqual([-150, -50, 300, 100]);
  });

  it("starts at the old size, overshoots the new height, and rests at the new size", () => {
    const at = (t: number) => bounds(jellyOutline({ from: small, to: big, t, em, strength: 1 }));
    // At the change the edges first draw in a little (as in the video), so the start is near the old size, not on it.
    expect(Math.abs(at(0).height - small.height)).toBeLessThan(0.3 * em);
    const peak = Math.max(...Array.from({ length: 40 }, (_, i) => at(i * 0.02).height));
    expect(peak).toBeGreaterThan(big.height + 0.1 * (big.height - small.height));
    const rest = at(SETTLE_S + 1);
    expect(Math.abs(rest.height - big.height)).toBeLessThan(0.5);
    expect(Math.abs(rest.width - big.width)).toBeLessThan(0.5);
  });

  it("a page of the same size still breathes, then settles", () => {
    const wobble = Array.from({ length: 30 }, (_, i) => bounds(jellyOutline({ from: small, to: small, t: i * 0.03, em, strength: 1 })).height);
    expect(Math.max(...wobble) - Math.min(...wobble)).toBeGreaterThan(0.1 * em);
    expect(Math.abs(bounds(jellyOutline({ from: small, to: small, t: SETTLE_S + 1, em, strength: 1 })).height - small.height)).toBeLessThan(0.5);
  });

  it("the springs start at 1 and come to rest", () => {
    expect(spring(0, 0.3, 15)).toBe(1);
    expect(Math.abs(spring(SETTLE_S, 0.3, 15))).toBeLessThan(0.05);
    expect(Math.abs(spring(SETTLE_S, 0.52, 16))).toBeLessThan(0.05);
  });

  it("knows when the outline has reached its new size, so words can wait for it", () => {
    const narrow = { width: 400, height: 110 };
    const wide = { width: 520, height: 110 };
    expect(arrivalS(narrow, narrow, em, 1)).toBe(0);
    const page = arrivalS(narrow, wide, em, 1);
    // Not there yet a moment before, there at the moment.
    const width = (t: number) => bounds(jellyOutline({ from: narrow, to: wide, t, em, strength: 1 })).width;
    expect(width(page)).toBeGreaterThanOrEqual(narrow.width + ARRIVED * (wide.width - narrow.width));
    expect(width(page - 0.02)).toBeLessThan(narrow.width + ARRIVED * (wide.width - narrow.width));
    expect(page).toBeGreaterThan(0.1);
    expect(page).toBeLessThan(SETTLE_S);
    // A word that only widens the page moves the plate faster, so it waits less.
    expect(arrivalS(narrow, wide, em, 0.25, WORD_PACE)).toBeLessThan(page * 0.7);
  });
});
