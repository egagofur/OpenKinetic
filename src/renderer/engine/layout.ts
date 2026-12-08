import type { TextMeasurer } from "./types";

export interface LayoutInput {
  id: string;
  text: string;
}

export interface LayoutResult {
  positions: Map<string, { x: number; y: number }>;
  lineCount: number;
  contentHeight: number;
  /** Pixels to scroll up so the newest lines fit inside `maxHeight`. */
  scrollY: number;
}

/**
 * Greedy word wrap. Words keep their order. A word wider than `maxWidth` gets a line of its own.
 * Positions are absolute inside the caption area; the view applies `scrollY`.
 */
export function layoutWords(
  words: LayoutInput[],
  measurer: TextMeasurer,
  font: string,
  maxWidth: number,
  lineHeightPx: number,
  maxHeight: number,
): LayoutResult {
  const positions = new Map<string, { x: number; y: number }>();
  const gap = measurer.width(" ", font);
  let x = 0;
  let line = 0;
  let lineHasWord = false;
  for (const w of words) {
    const width = measurer.width(w.text, font);
    if (lineHasWord && x + gap + width > maxWidth) {
      line += 1;
      x = 0;
      lineHasWord = false;
    }
    if (lineHasWord) x += gap;
    positions.set(w.id, { x, y: line * lineHeightPx });
    x += width;
    lineHasWord = true;
    if (width > maxWidth) {
      // Too wide to share a line: the next word starts a fresh one.
      line += 1;
      x = 0;
      lineHasWord = false;
    }
  }
  const lineCount = words.length === 0 ? 0 : lineHasWord ? line + 1 : line;
  const contentHeight = lineCount * lineHeightPx;
  return { positions, lineCount, contentHeight, scrollY: Math.max(0, contentHeight - maxHeight) };
}
