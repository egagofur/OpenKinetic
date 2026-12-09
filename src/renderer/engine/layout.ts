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

export interface PageResult {
  /** Positions of the words on the current page only. Words of earlier pages are not on screen. */
  positions: Map<string, { x: number; y: number }>;
  /** Index into `words` of the first word on the current page. */
  pageStart: number;
}

/**
 * Pages of at most `maxLines` centred lines (the "pop" style). Words fill a page; the word that would open
 * line `maxLines + 1` starts a new page, and the old page leaves the screen at once. `gap` is the space between
 * words, wider than a normal space so the highlight pill never touches its neighbours.
 */
export function layoutPages(
  words: LayoutInput[],
  measurer: TextMeasurer,
  font: string,
  maxWidth: number,
  lineHeightPx: number,
  maxLines: number,
  gap: number,
): PageResult {
  const widths = words.map((w) => measurer.width(w.text, font));
  const lines = Math.max(1, maxLines);
  let pageStart = 0;
  let line = 0;
  let x = 0;
  let lineHasWord = false;
  for (let i = 0; i < words.length; i++) {
    const width = widths[i]!;
    if (lineHasWord && x + gap + width > maxWidth) {
      line += 1;
      x = 0;
      lineHasWord = false;
    }
    if (line >= lines) {
      pageStart = i;
      line = 0;
    }
    x += (lineHasWord ? gap : 0) + width;
    lineHasWord = true;
  }

  // Lay the current page out again, line by line, and centre each line.
  const positions = new Map<string, { x: number; y: number }>();
  const rows: Array<{ ids: string[]; xs: number[]; width: number }> = [];
  let row = { ids: [] as string[], xs: [] as number[], width: 0 };
  for (let i = pageStart; i < words.length; i++) {
    const width = widths[i]!;
    if (row.ids.length > 0 && row.width + gap + width > maxWidth) {
      rows.push(row);
      row = { ids: [], xs: [], width: 0 };
    }
    const at = row.ids.length > 0 ? row.width + gap : 0;
    row.ids.push(words[i]!.id);
    row.xs.push(at);
    row.width = at + width;
  }
  if (row.ids.length > 0) rows.push(row);
  rows.forEach((r, li) => {
    const offset = Math.max(0, (maxWidth - r.width) / 2);
    r.ids.forEach((id, k) => positions.set(id, { x: offset + r.xs[k]!, y: li * lineHeightPx }));
  });
  return { positions, pageStart };
}
