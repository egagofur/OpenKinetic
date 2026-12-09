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

/** The area the current page covers, for a plate drawn behind it. */
export interface PageBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PageResult {
  /** Positions of the words on the current page only. Words of earlier pages are not on screen. */
  positions: Map<string, { x: number; y: number }>;
  /** Index into `words` of the first word on the current page. */
  pageStart: number;
  /** Bounds of the current page's lines, or null when it is empty. */
  box: PageBox | null;
}

export interface PageOptions {
  /** "center" (default) centres each line; "left" starts every line at 0. */
  align?: "center" | "left";
  /** A page ends after this many words even when its last line has room. */
  maxWordsPerPage?: number;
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
  opts: PageOptions = {},
): PageResult {
  const widths = words.map((w) => measurer.width(w.text, font));
  const lines = Math.max(1, maxLines);
  const perPage = Math.max(1, opts.maxWordsPerPage ?? Infinity);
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
    if (line >= lines || i - pageStart >= perPage) {
      pageStart = i;
      line = 0;
      x = 0;
      lineHasWord = false;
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
  let left = Infinity;
  let right = -Infinity;
  rows.forEach((r, li) => {
    const offset = opts.align === "left" ? 0 : Math.max(0, (maxWidth - r.width) / 2);
    left = Math.min(left, offset);
    right = Math.max(right, offset + r.width);
    r.ids.forEach((id, k) => positions.set(id, { x: offset + r.xs[k]!, y: li * lineHeightPx }));
  });
  const box = rows.length === 0 ? null : { x: left, y: 0, width: right - left, height: rows.length * lineHeightPx };
  return { positions, pageStart, box };
}

/**
 * The newest `maxLines` words, one centred word per line, newest at the bottom ("tumpuk 3D"). When a word
 * arrives the others move up a line and the oldest leaves.
 */
export function layoutRolling(
  words: LayoutInput[],
  measurer: TextMeasurer,
  font: string,
  maxWidth: number,
  lineHeightPx: number,
  maxLines: number,
): PageResult {
  const lines = Math.max(1, maxLines);
  const pageStart = Math.max(0, words.length - lines);
  const shown = words.slice(pageStart);
  const positions = new Map<string, { x: number; y: number }>();
  // Bottom-anchored: with fewer words than lines, they sit on the lowest lines.
  const top = lines - shown.length;
  let left = Infinity;
  let right = -Infinity;
  shown.forEach((w, k) => {
    const width = measurer.width(w.text, font);
    const x = Math.max(0, (maxWidth - width) / 2);
    left = Math.min(left, x);
    right = Math.max(right, x + width);
    positions.set(w.id, { x, y: (top + k) * lineHeightPx });
  });
  const box = shown.length === 0 ? null : { x: left, y: top * lineHeightPx, width: right - left, height: shown.length * lineHeightPx };
  return { positions, pageStart, box };
}
