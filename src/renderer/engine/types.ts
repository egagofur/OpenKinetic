import type { RenderConfig } from "@/types/subtitle-event";

/** Milliseconds from any fixed origin. The view supplies the browser timer; tests inject a fake. */
export interface Clock {
  now(): number;
}

export interface TextMeasurer {
  /** Width in CSS pixels of `text` set in `font` (a CSS font shorthand such as "48px Geist"). */
  width(text: string, font: string): number;
}

export type WordPhase = "entering" | "tentative" | "committed" | "exiting";

export interface RenderWord {
  /** `${segment_id}:${index}` */
  id: string;
  text: string;
  /** Target layout position in px, relative to the caption area. The view springs towards it. */
  x: number;
  y: number;
  opacity: number;
  scale: number;
  phase: WordPhase;
  /** The text this word is fading away from after a Replace, with progress 0..1. */
  crossfadeFrom?: { text: string; progress: number };
}

export interface RenderFrame {
  /** Clock time this frame describes. */
  t: number;
  words: RenderWord[];
  /** Pixels the view scrolls up so older lines leave the area. */
  scrollY: number;
  /** Paged templates: the area the current page covers, for a plate behind it. Null for the card or no words. */
  box?: { x: number; y: number; width: number; height: number } | null;
}

export interface EngineOptions {
  clock: Clock;
  measurer: TextMeasurer;
  config: RenderConfig;
  /** Receives a message that never contains speech content. */
  warn?: (message: string) => void;
  /** When true the engine drops scale motion and keeps only opacity changes (Requirement 16.5). */
  reducedMotion?: boolean;
}

export interface TickResult {
  frame: RenderFrame;
  /** Milliseconds until the next tick is needed. `null` means nothing is moving and nothing is about to expire. */
  nextWakeMs: number | null;
}
