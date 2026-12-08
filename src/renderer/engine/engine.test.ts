import { readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import preset from "../../../presets/default.json";
import type { RenderConfig, WordPayload } from "@/types/subtitle-event";
import { ManualClock } from "./clock";
import { AnimationEngine } from "./engine";
import { layoutWords } from "./layout";
import type { TextMeasurer } from "./types";

const config = preset as RenderConfig;
/** 10 px per character, whatever the font. */
const measurer: TextMeasurer = { width: (text) => text.length * 10 };

function make(overrides: Partial<RenderConfig> = {}, reducedMotion = false) {
  const clock = new ManualClock(1000);
  const warnings: string[] = [];
  const engine = new AnimationEngine({
    clock,
    measurer,
    config: { ...config, max_width_px: 400, ...overrides },
    warn: (m) => warnings.push(m),
    reducedMotion,
  });
  return { clock, engine, warnings };
}

function word(op: WordPayload["op"], segment_id: number, index: number, text?: string): WordPayload {
  return { op, segment_id, index, text, start_ms: 0, end_ms: 10, revision: 1, timestamp_quality: "word" };
}

const find = (engine: AnimationEngine, id: string) => engine.tick().frame.words.find((w) => w.id === id);

describe("AnimationEngine", () => {
  it("add_enters_over_150ms", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    let w = find(engine, "1:0")!;
    expect(w.phase).toBe("entering");
    expect(w.opacity).toBe(0);
    expect(w.scale).toBeCloseTo(0.9, 5);
    clock.advance(75);
    w = find(engine, "1:0")!;
    expect(w.opacity).toBeGreaterThan(0);
    expect(w.opacity).toBeLessThan(0.7);
    expect(w.scale).toBeGreaterThan(0.9);
    clock.advance(75);
    w = find(engine, "1:0")!;
    expect(w.phase).toBe("tentative");
    expect(w.opacity).toBeCloseTo(0.7, 5);
    expect(w.scale).toBeCloseTo(1, 5);
  });

  it("never starts from scale 0", () => {
    const { engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    expect(find(engine, "1:0")!.scale).toBeGreaterThanOrEqual(0.9);
  });

  it("replace_crossfades_over_100ms_without_moving_neighbours", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "deploy"));
    engine.apply(word("add", 1, 1, "ke"));
    engine.apply(word("add", 1, 2, "produksi"));
    clock.advance(500);
    const before = find(engine, "1:1")!;
    engine.apply(word("replace", 1, 2, "production")); // same length class, neighbours before it do not move
    const mid = engine.tick();
    const replaced = mid.frame.words.find((w) => w.id === "1:2")!;
    expect(replaced.text).toBe("production");
    expect(replaced.crossfadeFrom?.text).toBe("produksi");
    expect(replaced.crossfadeFrom!.progress).toBe(0);
    expect(mid.frame.words.find((w) => w.id === "1:1")!.x).toBe(before.x);
    clock.advance(50);
    const half = find(engine, "1:2")!;
    expect(half.crossfadeFrom!.progress).toBeGreaterThan(0);
    expect(half.crossfadeFrom!.progress).toBeLessThan(1);
    clock.advance(60);
    expect(find(engine, "1:2")!.crossfadeFrom).toBeUndefined();
  });

  it("a replace with unchanged text starts no crossfade", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    clock.advance(300);
    engine.apply(word("replace", 1, 0, "halo"));
    expect(find(engine, "1:0")!.crossfadeFrom).toBeUndefined();
  });

  it("commit_raises_opacity_from_0_7_to_1_0", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    clock.advance(300);
    expect(find(engine, "1:0")!.opacity).toBeCloseTo(0.7, 5);
    engine.apply(word("commit", 1, 0, "halo"));
    clock.advance(50);
    const mid = find(engine, "1:0")!.opacity;
    expect(mid).toBeGreaterThan(0.7);
    expect(mid).toBeLessThan(1);
    clock.advance(100);
    const w = find(engine, "1:0")!;
    expect(w.opacity).toBeCloseTo(1, 5);
    expect(w.phase).toBe("committed");
  });

  it("commit may only change case or punctuation, with a crossfade", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "deploy"));
    clock.advance(300);
    engine.apply(word("commit", 1, 0, "Deploy."));
    const w = find(engine, "1:0")!;
    expect(w.text).toBe("Deploy.");
    expect(w.crossfadeFrom?.text).toBe("deploy");
  });

  it("expired_words_removed_and_capped", () => {
    const { clock, engine } = make({ max_words: 3 });
    for (let i = 0; i < 5; i++) {
      engine.apply(word("add", 1, i, "w"));
      engine.apply(word("commit", 1, i, "w"));
    }
    let ids = engine.tick().frame.words.map((w) => w.id);
    expect(ids).toEqual(["1:2", "1:3", "1:4"]); // oldest committed words dropped
    clock.advance(config.display_ms - 1);
    expect(engine.tick().frame.words.every((w) => w.phase !== "exiting")).toBe(true);
    clock.advance(1);
    expect(engine.tick().frame.words.every((w) => w.phase === "exiting")).toBe(true);
    clock.advance(config.exit_ms / 2);
    const half = engine.tick().frame.words[0]!;
    expect(half.opacity).toBeGreaterThan(0);
    expect(half.opacity).toBeLessThan(1);
    clock.advance(config.exit_ms);
    ids = engine.tick().frame.words.map((w) => w.id);
    expect(ids).toEqual([]);
  });

  it("tentative words are never expired by the display timer", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    clock.advance(60_000);
    expect(engine.tick().frame.words).toHaveLength(1);
  });

  it("remove exits the word over exit_ms", () => {
    const { clock, engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    clock.advance(300);
    engine.apply(word("remove", 1, 0));
    expect(find(engine, "1:0")!.phase).toBe("exiting");
    clock.advance(config.exit_ms);
    expect(engine.tick().frame.words).toHaveLength(0);
  });

  it("layout_respects_width_and_order", () => {
    const { engine } = make({ max_width_px: 100 });
    // widths: 30, 30, 40, 20 with 10 px gaps
    ["aaa", "bbb", "cccc", "dd"].forEach((t, i) => engine.apply(word("add", 1, i, t)));
    const w = engine.tick().frame.words;
    expect(w.map((x) => [x.x, x.y])).toEqual([
      [0, 0],
      [40, 0],
      [0, 60],
      [50, 60],
    ]);
  });

  it("single_word_wider_than_area_gets_own_line", () => {
    const { engine } = make({ max_width_px: 50 });
    ["ab", "wideword12345", "cd"].forEach((t, i) => engine.apply(word("add", 1, i, t)));
    const ys = engine.tick().frame.words.map((x) => x.y);
    const lh = config.font_size_px * config.line_height;
    expect(ys).toEqual([0, lh, 2 * lh]);
  });

  it("scrolls older lines away when the text is taller than the area", () => {
    const lh = config.font_size_px * config.line_height;
    const { engine } = make({ max_width_px: 40, max_height_px: lh * 2 });
    for (let i = 0; i < 6; i++) engine.apply(word("add", 1, i, "abcd"));
    const { frame } = engine.tick();
    expect(frame.scrollY).toBe(lh * 4);
  });

  it("orders words by segment then index, not by arrival", () => {
    const { engine } = make({ max_width_px: 1000 });
    engine.apply(word("add", 4, 0, "empat"));
    engine.apply(word("add", 3, 1, "dua"));
    engine.apply(word("add", 3, 0, "satu"));
    expect(engine.tick().frame.words.map((w) => w.id)).toEqual(["3:0", "3:1", "4:0"]);
  });

  it("unknown_word_id_is_ignored_with_warning", () => {
    const { engine, warnings } = make();
    engine.apply(word("replace", 9, 9, "secret speech"));
    engine.apply(word("commit", 9, 9, "secret speech"));
    engine.apply(word("remove", 9, 9));
    expect(engine.tick().frame.words).toHaveLength(0);
    expect(warnings).toHaveLength(3);
    expect(warnings.join(" ")).not.toContain("secret");
  });

  it("nextWakeMs is a frame while animating, then the next expiry, then null", () => {
    const { clock, engine } = make();
    expect(engine.tick().nextWakeMs).toBeNull();
    engine.apply(word("add", 1, 0, "halo"));
    expect(engine.tick().nextWakeMs).toBe(16);
    clock.advance(300);
    expect(engine.tick().nextWakeMs).toBeNull(); // tentative and still: nothing to do
    engine.apply(word("commit", 1, 0, "halo"));
    clock.advance(200);
    const t = engine.tick().nextWakeMs;
    expect(t).toBe(config.display_ms - 200);
    clock.advance(config.display_ms - 200);
    expect(engine.tick().nextWakeMs).toBe(16);
  });

  it("applySnapshot_restores_remaining_lifetime", () => {
    const { clock, engine } = make();
    engine.applySnapshot([
      { segment_id: 3, index: 0, text: "lama", state: "committed", age_ms: config.display_ms - 1000 },
      { segment_id: 3, index: 1, text: "habis", state: "committed", age_ms: config.display_ms + config.exit_ms + 5 },
      { segment_id: 3, index: 2, text: "keluar", state: "committed", age_ms: config.display_ms + 100 },
      { segment_id: 3, index: 3, text: "baru", state: "tentative", age_ms: 40 },
    ]);
    const frame = engine.tick().frame;
    expect(frame.words.map((w) => [w.id, w.phase])).toEqual([
      ["3:0", "committed"],
      ["3:2", "exiting"],
      ["3:3", "entering"],
    ]);
    expect(frame.words[0]!.opacity).toBe(1);
    clock.advance(1000);
    expect(engine.tick().frame.words.find((w) => w.id === "3:0")!.phase).toBe("exiting");
  });

  it("applySnapshot replaces earlier words", () => {
    const { engine } = make();
    engine.apply(word("add", 1, 0, "lama"));
    engine.applySnapshot([{ segment_id: 2, index: 0, text: "baru", state: "tentative", age_ms: 0 }]);
    expect(engine.tick().frame.words.map((w) => w.id)).toEqual(["2:0"]);
  });

  it("reset forgets everything", () => {
    const { engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    engine.reset();
    expect(engine.tick().frame.words).toHaveLength(0);
    expect(engine.tick().frame.scrollY).toBe(0);
  });

  it("configure switches the config and clears the words", () => {
    const { engine } = make();
    engine.apply(word("add", 1, 0, "halo"));
    engine.configure({ ...config, max_width_px: 40 });
    expect(engine.tick().frame.words).toHaveLength(0);
    ["ab", "cd"].forEach((t, i) => engine.apply(word("add", 1, i, t)));
    expect(engine.tick().frame.words.map((w) => w.y)).toEqual([0, config.font_size_px * config.line_height]);
  });

  it("reduced motion keeps the opacity change and drops the scale", () => {
    const { clock, engine } = make({}, true);
    engine.apply(word("add", 1, 0, "halo"));
    clock.advance(40);
    const w = find(engine, "1:0")!;
    expect(w.scale).toBe(1);
    expect(w.opacity).toBeGreaterThan(0);
    expect(w.opacity).toBeLessThan(0.7);
  });

  it("engine_never_reads_real_time", () => {
    const dir = path.resolve(import.meta.dirname);
    const files = readdirSync(dir).filter((f) => f.endsWith(".ts") && !f.includes(".test.") && f !== "clock.ts");
    expect(files.length).toBeGreaterThan(3);
    for (const f of files) {
      const text = readFileSync(path.join(dir, f), "utf8");
      expect(statSync(path.join(dir, f)).isFile()).toBe(true);
      expect(text, f).not.toMatch(/Date\.now|performance\.now|new Date\(|setTimeout|requestAnimationFrame/);
    }
  });
});

describe("layoutWords", () => {
  it("returns no lines for no words", () => {
    const r = layoutWords([], measurer, "10px x", 100, 20, 40);
    expect(r.lineCount).toBe(0);
    expect(r.scrollY).toBe(0);
  });

  it("a word exactly as wide as the area fits on its line", () => {
    const r = layoutWords([{ id: "a", text: "x".repeat(10) }], measurer, "f", 100, 20, 100);
    expect(r.positions.get("a")).toEqual({ x: 0, y: 0 });
    expect(r.lineCount).toBe(1);
  });
});
