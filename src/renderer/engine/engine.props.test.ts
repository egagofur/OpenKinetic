import fc from "fast-check";
import { describe, expect, it } from "vitest";
import preset from "../../../presets/default.json";
import type { RenderConfig, WordPayload } from "@/types/subtitle-event";
import { ManualClock } from "./clock";
import { AnimationEngine } from "./engine";
import { layoutWords } from "./layout";
import type { RenderFrame, TextMeasurer } from "./types";

const base = preset as RenderConfig;
const measurer: TextMeasurer = { width: (t) => t.length * 10 };

type Step = { kind: "add" | "replace" | "commit" | "remove"; seg: number; idx: number; text: string } | { kind: "wait"; ms: number };

const arbStep: fc.Arbitrary<Step> = fc.oneof(
  fc.record({
    kind: fc.constantFrom("add", "replace", "commit", "remove") as fc.Arbitrary<"add" | "replace" | "commit" | "remove">,
    seg: fc.integer({ min: 1, max: 3 }),
    idx: fc.integer({ min: 0, max: 8 }),
    text: fc.stringMatching(/^[a-z]{1,12}$/),
  }),
  fc.record({ kind: fc.constant("wait" as const), ms: fc.integer({ min: 0, max: 9000 }) }),
);

function run(steps: Step[], cfg: RenderConfig): { frames: RenderFrame[]; engine: AnimationEngine } {
  const clock = new ManualClock(0);
  const engine = new AnimationEngine({ clock, measurer, config: cfg });
  const frames: RenderFrame[] = [];
  for (const s of steps) {
    if (s.kind === "wait") {
      clock.advance(s.ms);
    } else {
      const ev: WordPayload = {
        op: s.kind,
        segment_id: s.seg,
        index: s.idx,
        text: s.kind === "remove" ? undefined : s.text,
        start_ms: 0,
        end_ms: 1,
        revision: 1,
        timestamp_quality: "word",
      };
      engine.apply(ev);
    }
    frames.push(engine.tick().frame);
  }
  return { frames, engine };
}

describe("engine properties", () => {
  it("expired_words_removed_and_capped (P12): never more than max_words once committed words can be dropped", () => {
    fc.assert(
      fc.property(fc.array(arbStep, { maxLength: 80 }), fc.integer({ min: 3, max: 12 }), (steps, max) => {
        const { frames } = run(steps, { ...base, max_words: max, max_width_px: 300 });
        for (const f of frames) {
          const committed = f.words.filter((w) => w.phase === "committed" || w.phase === "exiting").length;
          // Tentative words cannot be dropped, so the cap only binds when committed words exist to remove.
          if (f.words.length > max) expect(committed, "cap left removable committed words").toBe(0);
          for (const w of f.words) {
            expect(w.opacity).toBeGreaterThanOrEqual(0);
            expect(w.opacity).toBeLessThanOrEqual(1);
            expect(w.scale).toBeGreaterThan(0);
          }
        }
      }),
      { numRuns: 150 },
    );
  });

  it("layout_respects_width_and_order (P13)", () => {
    fc.assert(
      fc.property(
        fc.array(fc.stringMatching(/^[a-z]{1,15}$/), { minLength: 0, maxLength: 40 }),
        fc.integer({ min: 30, max: 400 }),
        (texts, maxWidth) => {
          const words = texts.map((t, i) => ({ id: String(i), text: t }));
          const lh = 20;
          const r = layoutWords(words, measurer, "f", maxWidth, lh, 60);
          let lastLine = -1;
          let lastEnd = -1;
          for (const w of words) {
            const p = r.positions.get(w.id)!;
            const width = w.text.length * 10;
            const line = p.y / lh;
            expect(Number.isInteger(line)).toBe(true);
            expect(line).toBeGreaterThanOrEqual(lastLine);
            if (line === lastLine) expect(p.x).toBeGreaterThan(lastEnd - 1); // no overlap, order kept
            // A line may only exceed the width when it holds a single word that is itself too wide.
            if (p.x + width > maxWidth) expect(p.x).toBe(0);
            lastLine = line;
            lastEnd = p.x + width;
          }
          expect(r.scrollY).toBe(Math.max(0, r.lineCount * lh - 60));
        },
      ),
      { numRuns: 200 },
    );
  });

  it("engine_deterministic_with_fake_clock (P14)", () => {
    fc.assert(
      fc.property(fc.array(arbStep, { maxLength: 80 }), (steps) => {
        const a = run(steps, base).frames;
        const b = run(steps, base).frames;
        expect(a).toEqual(b);
      }),
      { numRuns: 100 },
    );
  });

  it("a snapshot taken from a frame sequence restores the same words", () => {
    fc.assert(
      fc.property(fc.array(fc.integer({ min: 0, max: 5 }), { minLength: 1, maxLength: 6 }), (indexes) => {
        const clock = new ManualClock(0);
        const e = new AnimationEngine({ clock, measurer, config: base });
        const unique = [...new Set(indexes)];
        e.applySnapshot(unique.map((i) => ({ segment_id: 1, index: i, text: "ab", state: "tentative", age_ms: 10 * i })));
        expect(e.tick().frame.words.map((w) => w.id)).toEqual(unique.sort((x, y) => x - y).map((i) => `1:${i}`));
      }),
    );
  });
});
