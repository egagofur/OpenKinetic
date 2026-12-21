import { act, render, screen } from "@testing-library/react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it, vi } from "vitest";
import preset from "../../../presets/default.json";
import { CaptionStage } from "@/features/caption/CaptionStage";
import type { RenderConfig, SubtitleEnvelope } from "@/types/subtitle-event";
import { AnimationDriver, type Scheduler } from "../driver";
import { ManualClock } from "../engine/clock";
import { captionFont, captionFontWeight } from "../engine/font";
import { TEMPLATES } from "../templates";
import { AnimationEngine } from "../engine/engine";
import type { RenderFrame } from "../engine/types";
import type { SubtitleSource } from "../sources/types";
import { CaptionView, formatElapsed, lineEdges } from "./CaptionView";

const config = preset as RenderConfig;

const frame = (over: Partial<RenderFrame> = {}): RenderFrame => ({
  t: 0,
  scrollY: 0,
  words: [
    { id: "1:0", text: "Deploy", x: 0, y: 0, opacity: 1, scale: 1, phase: "committed" },
    { id: "1:1", text: "ke", x: 150, y: 0, opacity: 0.7, scale: 0.95, phase: "entering" },
    { id: "1:2", text: "production", x: 0, y: 60, opacity: 0.7, scale: 1, phase: "tentative", crossfadeFrom: { text: "produksi", progress: 0.25 } },
  ],
  ...over,
});

describe("CaptionView", () => {
  it("renders_words_at_frame_positions", () => {
    render(<CaptionView frame={frame()} config={config} />);
    const els = document.querySelectorAll<HTMLElement>(".ok-word");
    expect([...els].map((e) => [e.dataset.id, e.dataset.x, e.dataset.y, e.dataset.phase])).toEqual([
      ["1:0", "0", "0", "committed"],
      ["1:1", "150", "0", "entering"],
      ["1:2", "0", "60", "tentative"],
    ]);
    expect(screen.getByText("Deploy")).toBeInTheDocument();
    // Opacity and scale reach the glyph layer as CSS variables.
    const ke = screen.getByText("ke");
    expect(ke.style.getPropertyValue("--ok-opacity")).toBe("0.7");
    expect(ke.style.getPropertyValue("--ok-scale")).toBe("0.95");
  });

  it("shows the outgoing text during a crossfade, weighted by progress", () => {
    render(<CaptionView frame={frame()} config={config} />);
    const incoming = screen.getByText("production");
    const outgoing = screen.getByText("produksi");
    expect(Number(incoming.style.getPropertyValue("--ok-opacity"))).toBeCloseTo(0.7 * 0.25, 5);
    expect(Number(outgoing.style.getPropertyValue("--ok-old-opacity"))).toBeCloseTo(0.7 * 0.75, 5);
    expect(outgoing).toHaveAttribute("aria-hidden", "true");
  });

  it("sizes the stage from the config", () => {
    render(<CaptionView frame={frame()} config={config} />);
    const stage = screen.getByTestId("caption-stage");
    expect(stage.style.width).toBe(`${config.max_width_px}px`);
    expect(stage.style.height).toBe(`${config.max_height_px}px`);
  });

  it("highlights only the word being spoken, and the card fades when empty", () => {
    const { rerender } = render(<CaptionView frame={frame()} config={config} />);
    const active = [...document.querySelectorAll<HTMLElement>(".ok-word[data-active]")].map((e) => e.dataset.id);
    expect(active).toEqual(["1:2"]);
    expect(document.querySelector(".ok-card")).toHaveAttribute("data-empty", "false");
    rerender(<CaptionView frame={frame({ words: [] })} config={config} />);
    expect(document.querySelector(".ok-card")).toHaveAttribute("data-empty", "true");
    const css = readFileSync(path.resolve(import.meta.dirname, "caption.css"), "utf8");
    expect(css).toMatch(/\.ok-card\[data-empty="true"\]::before\s*\{[^}]*opacity:\s*0/);
  });

  it("measures and draws with the same font weight", () => {
    render(<CaptionView frame={frame()} config={config} />);
    expect(screen.getByTestId("caption-stage").style.fontWeight).toBe(String(captionFontWeight(config.style)));
    const engine = readFileSync(path.resolve(import.meta.dirname, "../engine/engine.ts"), "utf8");
    expect(engine).toContain("captionFont(this.config.style, this.config.font_size_px, this.config.font_family)");
  });

  it("every template draws with the weight, slant and tracking the engine measures with", () => {
    for (const t of TEMPLATES) {
      const { unmount } = render(<CaptionView frame={frame()} config={{ ...config, style: t.id }} />);
      const stage = screen.getByTestId("caption-stage");
      const font = captionFont(t.id, config.font_size_px, config.font_family);
      expect(font.startsWith(`${t.italic ? "italic " : ""}${t.weight} `), t.id).toBe(true);
      expect(stage.style.fontWeight, t.id).toBe(String(t.weight));
      expect(stage.style.fontStyle, t.id).toBe(t.italic ? "italic" : "");
      expect(stage.style.letterSpacing, t.id).toBe(t.trackingEm ? `${t.trackingEm}em` : "");
      unmount();
    }
  });

  it("templates with chrome draw their labels (AEL: LIVE and the session timer), and nothing else does", () => {
    const words = [{ id: "1:0", text: "halo", x: 0, y: 0, opacity: 1, scale: 1, phase: "committed" as const }];
    const box = { x: 0, y: 0, width: 100, height: 40 };
    const label = { run: "LIVE", receipt: "LIVE", headline: "LIVE", news: "LANGSUNG", terminal: "live — zsh" } as const;
    for (const t of TEMPLATES) {
      const { container, unmount } = render(<CaptionView frame={{ t: 0, words, scrollY: 0, box }} config={{ ...config, style: t.id }} liveSince={performance.now() - 65_000} />);
      const chrome = container.querySelector(".ok-chrome");
      expect(chrome !== null, t.id).toBe(t.chrome !== undefined);
      if (t.chrome) expect(chrome?.textContent, t.id).toContain(label[t.chrome]);
      expect(container.querySelector(".ok-chrome-time")?.textContent, t.id).toBe(t.chrome === "run" || t.chrome === "receipt" ? "00:01:05" : undefined);
      unmount();
    }
    const { container } = render(<CaptionView frame={{ t: 0, words, scrollY: 0, box }} config={{ ...config, style: "ael-run" }} />);
    expect(container.querySelector(".ok-chrome-time"), "no timer outside a session").toBeNull();
  });

  it("formats the live timer as hh:mm:ss", () => {
    expect(formatElapsed(0)).toBe("00:00:00");
    expect(formatElapsed(3_723_999)).toBe("01:02:03");
    expect(formatElapsed(-5)).toBe("00:00:00");
  });

  it("templates draw upper case when they measure upper case, and a plate only when they have one", () => {
    const words = [{ id: "1:0", text: "halo", x: 0, y: 0, opacity: 1, scale: 1, phase: "committed" as const }];
    const box = { x: 0, y: 0, width: 100, height: 40 };
    for (const t of TEMPLATES) {
      const { container, unmount } = render(<CaptionView frame={{ t: 0, words, scrollY: 0, box }} config={{ ...config, style: t.id }} />);
      expect(container.querySelector(".ok-glyphs")?.getAttribute("data-text"), t.id).toBe(t.uppercase ? "HALO" : "halo");
      expect(container.querySelector(".ok-plate") !== null, t.id).toBe(t.plate === true && t.glass === undefined);
      expect(container.querySelector(".ok-jelly") !== null, t.id).toBe(t.glass === "jelly");
      expect(container.querySelectorAll(".ok-char").length, t.id).toBe(t.perChar ? 4 : 0);
      unmount();
    }
  });

  it("kaca draws a jelly plate and gives every word its role", () => {
    const words = ["yang", "AI", "keren"].map((text, i) => ({ id: `1:${i}`, text, x: i * 100, y: 0, opacity: 1, scale: 1, phase: "committed" as const }));
    const { container } = render(<CaptionView frame={{ t: 0, words, scrollY: 0, box: { x: 0, y: 0, width: 300, height: 60 } }} config={{ ...config, style: "kaca" }} />);
    expect([...container.querySelectorAll<HTMLElement>(".ok-word")].map((e) => e.dataset.role)).toEqual(["filler", "key", "plain"]);
    expect(container.querySelector(".ok-jelly")).toHaveAttribute("data-empty", "false");
    expect(container.querySelector(".ok-jelly-glass")).not.toBeNull();
    expect(screen.getByTestId("caption-stage").style.getPropertyValue("--ok-line")).toBe(`${config.font_size_px * config.line_height}px`);
  });

  it("kaca keeps a new word hidden until the plate has reached its new width", () => {
    const kaca = { ...config, style: "kaca" };
    const at = (id: string, text: string, x: number, phase: "committed" | "exiting" = "committed") => ({ id, text, x, y: 0, opacity: 1, scale: 1, phase });
    const wait = (container: HTMLElement, id: string) => container.querySelector<HTMLElement>(`.ok-word[data-id="${id}"] .ok-glyphs`)!.style.getPropertyValue("--ok-wait");
    const ms = (v: string) => Number(v.replace("ms", ""));
    const { container, rerender } = render(<CaptionView frame={{ t: 0, words: [at("1:0", "halo", 0)], scrollY: 0, box: { x: 0, y: 0, width: 100, height: 74 } }} config={kaca} />);
    // The first page appears with its plate at full width: nothing to wait for.
    expect(wait(container, "1:0")).toBe("");
    // A word widens the page: it waits for the plate, the word already shown does not.
    rerender(<CaptionView frame={{ t: 16, words: [at("1:0", "halo", 0), at("1:1", "semuanya", 110)], scrollY: 0, box: { x: 0, y: 0, width: 300, height: 74 } }} config={kaca} />);
    expect(ms(wait(container, "1:1"))).toBeGreaterThan(80);
    expect(wait(container, "1:0")).toBe("");
    // A new page: its words also wait for the old page to blur out (70 ms) and one empty frame.
    rerender(
      <CaptionView
        frame={{ t: 32, words: [at("1:0", "halo", 0, "exiting"), at("1:1", "semuanya", 110, "exiting"), at("1:2", "oke", 0)], scrollY: 0, box: { x: 0, y: 0, width: 60, height: 74 } }}
        config={kaca}
      />,
    );
    expect(ms(wait(container, "1:2"))).toBeGreaterThan(70 + 30);
  });

  it("a replaced word carries its crossfade progress, so the old text can blur out as the new one sharpens", () => {
    render(<CaptionView frame={frame()} config={{ ...config, style: "dokumenter" }} />);
    const word = document.querySelector<HTMLElement>('.ok-word[data-id="1:2"]')!;
    expect(word).toHaveAttribute("data-swap", "true");
    expect(screen.getByText("production").style.getPropertyValue("--ok-cf")).toBe("0.25");
    expect(document.querySelector('.ok-word[data-id="1:0"]')).not.toHaveAttribute("data-swap");
  });

  it("bersih marks where each line starts and ends, so the ribbon rounds only its ends", () => {
    const at = (id: string, x: number, y: number, phase: "committed" | "exiting" = "committed") => ({ id, text: id, x, y, opacity: 1, scale: 1, phase });
    const words = [at("a", 0, 0), at("b", 60, 0), at("c", 120, 0), at("d", 30, 50), at("e", 200, 50, "exiting")];
    expect([...lineEdges(words).entries()]).toEqual([["a", "start"], ["c", "end"], ["d", "both"]]);
    const { container } = render(<CaptionView frame={{ t: 0, words, scrollY: 0 }} config={{ ...config, style: "streaming" }} />);
    expect([...container.querySelectorAll<HTMLElement>(".ok-word")].map((e) => e.dataset.edge ?? "")).toEqual(["start", "", "end", "both", ""]);
    const { container: other } = render(<CaptionView frame={{ t: 0, words, scrollY: 0 }} config={{ ...config, style: "neon" }} />);
    expect(other.querySelector(".ok-word[data-edge]")).toBeNull();
  });

  it("body_background_is_transparent", () => {
    const css = readFileSync(path.resolve(import.meta.dirname, "caption.css"), "utf8");
    expect(css).toMatch(/html,\s*body,\s*#root\s*\{[^}]*background:\s*transparent/);
    // The caption stylesheet owns the background of the overlay and OBS pages; index.css must not be loaded there.
    const index = readFileSync(path.resolve(import.meta.dirname, "../../index.css"), "utf8");
    expect(index).toContain("background: var(--surface-primary)");
    expect(css).not.toContain("surface-primary");
  });

  it("caption_css_uses_tokens_only_and_animates_transform_opacity_blur_and_clip_only", () => {
    const css = readFileSync(path.resolve(import.meta.dirname, "caption.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css).not.toMatch(/#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(|oklch\(/);
    expect(css).not.toMatch(/transition\s*:\s*all|ease-in(?!-out)/);
    const props = [...css.matchAll(/transition(?:-property)?\s*:\s*([^;]+);/g)].map((m) => m[1]);
    // DESIGN.md §1 rule 3: transform and opacity, plus filter (blur) and clip-path for words entering or settling.
    for (const p of props) expect(p).toMatch(/^(none|(transform|opacity|filter|clip-path)(\s*,\s*(transform|opacity|filter|clip-path))*)\b/);
  });

  it("reduced_motion_removes_scale_and_translate_keeps_opacity", () => {
    const css = readFileSync(path.resolve(import.meta.dirname, "caption.css"), "utf8");
    const block = css.match(/@media \(prefers-reduced-motion: reduce\)\s*\{([\s\S]*?)\n\}/)?.[1] ?? "";
    expect(block).toMatch(/\.ok-glyphs\s*\{[^}]*transform:\s*none/);
    expect(block).not.toMatch(/opacity\s*:\s*0\s*;?\s*}/);
  });
});

describe("AnimationDriver", () => {
  function fake() {
    const frames: Array<() => void> = [];
    const timers: Array<{ cb: () => void; ms: number }> = [];
    const s: Scheduler = {
      requestFrame: (cb) => frames.push(cb),
      cancelFrame: () => {},
      setTimer: (cb, ms) => timers.push({ cb, ms }),
      clearTimer: () => {},
    };
    return { s, frames, timers };
  }

  it("loop_sleeps_when_next_wake_is_null", () => {
    const clock = new ManualClock(0);
    const engine = new AnimationEngine({ clock, measurer: { width: (t) => t.length * 10 }, config });
    const { s, frames, timers } = fake();
    const seen: RenderFrame[] = [];
    const driver = new AnimationDriver(engine, (f) => seen.push(f), s);

    driver.wake();
    expect(driver.idle).toBe(true);
    expect(frames).toHaveLength(0);
    expect(timers).toHaveLength(0);

    engine.apply({ op: "add", segment_id: 1, index: 0, text: "halo", start_ms: 0, end_ms: 1, revision: 1, timestamp_quality: "word" });
    driver.wake();
    expect(frames).toHaveLength(1); // animating: one frame scheduled
    clock.advance(400);
    frames.pop()!();
    expect(driver.idle).toBe(true); // tentative word at rest: the loop stopped by itself
    expect(seen.at(-1)!.words[0]!.opacity).toBeCloseTo(0.7, 5);

    engine.apply({ op: "commit", segment_id: 1, index: 0, text: "halo", start_ms: 0, end_ms: 1, revision: 1, timestamp_quality: "word" });
    clock.advance(config.crossfade_ms);
    driver.wake();
    expect(timers).toHaveLength(1);
    expect(timers[0]!.ms).toBe(config.display_ms - config.crossfade_ms);
    driver.stop();
    driver.wake();
    expect(seen.length).toBeLessThan(10);
  });
});

describe("CaptionStage", () => {
  function fakeSource() {
    let on: ((e: SubtitleEnvelope) => void) | null = null;
    const source: SubtitleSource = {
      subscribe(cb) {
        on = cb;
        return () => {
          on = null;
        };
      },
    };
    return { source, send: (e: Partial<SubtitleEnvelope> & Record<string, unknown>) => on?.({ v: 1, seq: 1, session_id: "s", t_ms: 0, ...e } as SubtitleEnvelope) };
  }

  it("shows words from the stream, applies snapshots, and clears on stop (11.4)", () => {
    const { source, send } = fakeSource();
    render(<CaptionStage source={source} />);
    act(() => send({ type: "session_started", config }));
    act(() => send({ type: "snapshot", words: [{ segment_id: 1, index: 0, text: "lama", state: "committed", age_ms: 100 }] }));
    expect(screen.getByText("lama")).toBeInTheDocument();
    act(() =>
      send({ type: "word", op: "add", segment_id: 1, index: 1, text: "baru", start_ms: 0, end_ms: 1, revision: 1, timestamp_quality: "word" }),
    );
    expect(screen.getByText("baru")).toBeInTheDocument();
    act(() => send({ type: "session_stopped", reason: "user" }));
    expect(screen.queryByText("lama")).toBeNull();
    expect(screen.queryByText("baru")).toBeNull();
  });

  it("reports a newer schema version and ignores unknown types", () => {
    const { source, send } = fakeSource();
    const onError = vi.fn();
    render(<CaptionStage source={source} onError={onError} />);
    act(() => send({ v: 2, type: "word", op: "add", segment_id: 1, index: 0, text: "x", start_ms: 0, end_ms: 1, revision: 1, timestamp_quality: "word" }));
    expect(onError).toHaveBeenCalledWith("versi skema tidak didukung");
    act(() => send({ type: "future_thing" } as never));
    expect(screen.queryByText("x")).toBeNull();
  });
});
