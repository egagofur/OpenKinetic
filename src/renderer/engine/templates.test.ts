import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { parsePreset } from "@/features/presets/presetSchema";
import type { RenderConfig, WordPayload } from "@/types/subtitle-event";
import { activeWordId } from "../view/CaptionView";
import { displayText, GROUP_LABELS, TEMPLATES, templateOf } from "../templates";
import { ManualClock } from "./clock";
import { AnimationEngine } from "./engine";
import { layoutPages, layoutRolling } from "./layout";
import type { TextMeasurer } from "./types";

/** 10 px per character, whatever the font. */
const measurer: TextMeasurer = { width: (text) => [...text].length * 10 };
const root = path.resolve(import.meta.dirname, "../../..");
const presetOf = (id: string): RenderConfig =>
  parsePreset(JSON.parse(readFileSync(path.join(root, "presets", id === "card" ? "default.json" : `${id}.json`), "utf8")));

const w = (index: number, text: string, op: WordPayload["op"] = "add"): WordPayload => ({
  op, segment_id: 1, index, text, start_ms: 0, end_ms: 10, revision: 1, timestamp_quality: "word",
});

describe("caption templates", () => {
  it("every template has a preset that names it, fits its lines and keeps the shared timing", () => {
    const card = presetOf("card");
    for (const t of TEMPLATES) {
      const p = presetOf(t.id);
      expect(p.style, t.id).toBe(t.id);
      expect([p.enter_ms, p.crossfade_ms, p.exit_ms, p.display_ms], t.id).toEqual([card.enter_ms, card.crossfade_ms, card.exit_ms, card.display_ms]);
      if (t.layout !== "scroll") expect(Math.floor(p.max_height_px / (p.font_size_px * p.line_height)), t.id).toBe(t.maxLines);
    }
  });

  it("ids are unique and Rust knows every one of them", () => {
    const ids = TEMPLATES.map((t) => t.id);
    expect(new Set(ids).size).toBe(ids.length);
    const rust = readFileSync(path.join(root, "src-tauri/src/events/schema.rs"), "utf8");
    for (const id of ids.filter((i) => i !== "card")) expect(rust, id).toContain(`include_str!("../../../presets/${id}.json"))`);
  });

  it("the overlay picker offers 16 styles in five groups; glitch is gone and neon now reads aurora", () => {
    const overlay = TEMPLATES.filter((t) => t.group !== "live");
    expect(overlay).toHaveLength(16);
    expect(new Set(TEMPLATES.map((t) => GROUP_LABELS[t.group]))).toEqual(new Set(["Dasar", "Formal", "Kreator", "Ekspresif", "Live (AEL)"]));
    expect(templateOf("glitch").id, "an old saved glitch falls back like any unknown style").toBe("card");
    expect(templateOf("neon").label).toBe("aurora");
    expect(templateOf("streaming").label).toBe("bersih");
    for (const id of ["fokus", "kapsul"]) expect(templateOf(id).id).toBe(id);
  });

  it("kapsul is one short line of at most four words", () => {
    const k = templateOf("kapsul");
    expect([k.maxLines, k.maxWordsPerPage]).toEqual([1, 4]);
    const words = ["a", "b", "c", "d", "e"].map((text, i) => ({ id: String(i), text }));
    const r = layoutPages(words, measurer, "", 1000, 20, k.maxLines, 5, { maxWordsPerPage: k.maxWordsPerPage });
    expect([...r.positions.keys()]).toEqual(["4"]);
  });

  it("unknown styles fall back to the card", () => {
    expect(templateOf("disko").id).toBe("card");
  });

  it("upper case templates measure the upper case text", () => {
    expect(displayText(templateOf("creator"), "halo dunia")).toBe("HALO DUNIA");
    expect(displayText(templateOf("streaming"), "halo")).toBe("halo");
  });

  it("a page can end after a fixed number of words (creator)", () => {
    const words = ["a", "b", "c", "d"].map((text, i) => ({ id: String(i), text }));
    const r = layoutPages(words, measurer, "", 1000, 20, 2, 5, { maxWordsPerPage: 3 });
    expect(r.pageStart).toBe(3);
    expect([...r.positions.keys()]).toEqual(["3"]);
  });

  it("left-aligned pages start every line at 0 and report the page box", () => {
    const words = ["abc", "de", "fghij"].map((text, i) => ({ id: String(i), text }));
    // 30 + 10 + 20 = 60 fits; "fghij" (50) would make 120 > 100, so it opens line 2.
    const r = layoutPages(words, measurer, "", 100, 20, 2, 10, { align: "left" });
    expect([...r.positions.entries()]).toEqual([["0", { x: 0, y: 0 }], ["1", { x: 40, y: 0 }], ["2", { x: 0, y: 20 }]]);
    expect(r.box).toEqual({ x: 0, y: 0, width: 60, height: 40 });
  });

  it("the rolling stack keeps the newest words, one per line, bottom-anchored", () => {
    const words = ["satu", "dua"].map((text, i) => ({ id: String(i), text }));
    const two = layoutRolling(words, measurer, "", 100, 20, 3);
    // Two words on three lines: they sit on lines 2 and 3, centred.
    expect([...two.positions.entries()]).toEqual([["0", { x: 30, y: 20 }], ["1", { x: 35, y: 40 }]]);
    const four = layoutRolling([...words, { id: "2", text: "tiga" }, { id: "3", text: "empat" }], measurer, "", 100, 20, 3);
    expect(four.pageStart).toBe(1);
    expect([...four.positions.keys()]).toEqual(["1", "2", "3"]);
  });

  it("the engine measures upper case and tracking, so wrap matches what is drawn", () => {
    const config: RenderConfig = { ...presetOf("creator"), max_width_px: 100, font_size_px: 10, line_height: 2, max_height_px: 40 };
    const seen: string[] = [];
    const spy: TextMeasurer = { width: (text, font) => (seen.push(text), measurer.width(text, font)) };
    const engine = new AnimationEngine({ clock: new ManualClock(0), measurer: spy, config });
    engine.apply(w(0, "halo"));
    engine.tick();
    expect(seen).toContain("HALO");
  });

  it("the engine follows a change of the reduced-motion setting", () => {
    const engine = new AnimationEngine({ clock: new ManualClock(0), measurer, config: presetOf("card") });
    engine.apply(w(0, "halo"));
    expect(engine.tick().frame.words[0]!.scale).toBeLessThan(1);
    engine.setReducedMotion(true);
    expect(engine.tick().frame.words[0]!.scale).toBe(1);
  });

  it("only templates that highlight get an active word", () => {
    const words = [
      { id: "1:0", text: "a", x: 0, y: 0, opacity: 1, scale: 1, phase: "committed" as const },
      { id: "1:1", text: "b", x: 0, y: 0, opacity: 1, scale: 1, phase: "committed" as const },
    ];
    for (const t of TEMPLATES.filter((x) => x.layout !== "scroll")) {
      expect(activeWordId(words, t.id), t.id).toBe(t.highlight === "newest" ? "1:1" : null);
    }
  });

  it("the rolling template drops committed words that left the stack and frames the page for a plate", () => {
    const config: RenderConfig = { ...presetOf("tumpuk"), max_width_px: 100, font_size_px: 10, line_height: 2, max_height_px: 60 };
    const engine = new AnimationEngine({ clock: new ManualClock(0), measurer, config });
    ["satu", "dua", "tiga", "empat"].forEach((t, i) => engine.apply(w(i, t)));
    engine.apply(w(0, "satu", "commit"));
    const frame = engine.tick().frame;
    expect(frame.words.map((x) => x.text)).toEqual(["dua", "tiga", "empat"]);
    expect(frame.box).not.toBeNull();
  });
});
