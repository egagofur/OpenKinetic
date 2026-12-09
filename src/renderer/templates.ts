/**
 * Caption templates: one place that says how each style lays out, measures and highlights words. The engine
 * reads it to measure and place words, CaptionView reads it to draw them, the panel reads it to list them.
 * Every id needs a preset in `presets/<id>.json` and an entry in `RenderConfig::preset` (Rust).
 */

export type TemplateGroup = "dasar" | "formal" | "gimmick" | "wow" | "live";

export interface CaptionTemplate {
  id: string;
  /** Shown in the panel sentence ("tampilkan sebagai …"). */
  label: string;
  group: TemplateGroup;
  /**
   * "scroll": a block that scrolls up as lines fill (the dark card).
   * "pages": pages of `maxLines` lines; the word that would open the next line starts a new page.
   * "rolling": the newest `maxLines` words, one per line; older words drop off the top.
   */
  layout: "scroll" | "pages" | "rolling";
  align: "center" | "left";
  maxLines: number;
  /** Pages only: a page ends after this many words even if the line has room. */
  maxWordsPerPage?: number;
  /** Space between words in em. */
  gapEm: number;
  weight: number;
  italic?: boolean;
  uppercase?: boolean;
  /** Extra space between letters in em, added to every measured character too. */
  trackingEm?: number;
  /**
   * Which word gets `data-active`: the newest word on screen, or none. Karaoke follows the commit state
   * instead and needs no active word.
   */
  highlight: "newest" | "none";
  /** Draw a plate behind the current page (kelas, komik, berita, terminal). */
  plate?: boolean;
  /** Reveal each word letter by letter (terminal). */
  perChar?: boolean;
  /**
   * Live-stream chrome drawn with the page (the AEL templates, after ael.egagofur.studio): "run" a dark panel
   * with a LIVE header and a timer, "receipt" a paper card with the same header, "headline" a "/ LIVE" mark.
   */
  chrome?: "run" | "receipt" | "headline";
}

const BASE = { align: "center", maxLines: 2, gapEm: 0.3, weight: 600, highlight: "none" } as const;

export const TEMPLATES: readonly CaptionTemplate[] = [
  { ...BASE, id: "pop", label: "sorotan oranye", group: "dasar", layout: "pages", weight: 700, gapEm: 0.86, highlight: "newest" },
  { ...BASE, id: "card", label: "kartu gelap", group: "dasar", layout: "scroll", align: "left", gapEm: 0.28 },
  { ...BASE, id: "streaming", label: "streaming", group: "formal", layout: "pages", weight: 500, gapEm: 0.26 },
  { ...BASE, id: "berita", label: "berita", group: "formal", layout: "pages", align: "left", weight: 600, gapEm: 0.26, plate: true },
  { ...BASE, id: "kelas", label: "kelas", group: "formal", layout: "pages", weight: 500, gapEm: 0.3, highlight: "newest", plate: true },
  { ...BASE, id: "dokumenter", label: "dokumenter", group: "formal", layout: "pages", weight: 400, italic: true, trackingEm: 0.05, gapEm: 0.34 },
  { ...BASE, id: "creator", label: "creator", group: "gimmick", layout: "pages", weight: 900, uppercase: true, trackingEm: -0.01, gapEm: 0.28, maxWordsPerPage: 3, highlight: "newest" },
  { ...BASE, id: "karaoke", label: "karaoke", group: "gimmick", layout: "pages", weight: 800, gapEm: 0.3 },
  { ...BASE, id: "komik", label: "komik", group: "gimmick", layout: "pages", weight: 700, gapEm: 0.28, plate: true },
  { ...BASE, id: "terminal", label: "terminal", group: "gimmick", layout: "pages", align: "left", maxLines: 3, weight: 500, gapEm: 0.6, highlight: "newest", plate: true, perChar: true },
  { ...BASE, id: "neon", label: "neon", group: "wow", layout: "pages", weight: 600, gapEm: 0.36, highlight: "newest" },
  { ...BASE, id: "tumpuk", label: "tumpuk 3D", group: "wow", layout: "rolling", maxLines: 3, weight: 900, uppercase: true, gapEm: 0, highlight: "newest" },
  { ...BASE, id: "glitch", label: "glitch", group: "wow", layout: "pages", weight: 900, uppercase: true, gapEm: 0.3, highlight: "newest" },
  { ...BASE, id: "stabilo", label: "stabilo", group: "wow", layout: "pages", weight: 700, gapEm: 0.42, highlight: "newest" },
  { ...BASE, id: "ael-run", label: "AEL live run", group: "live", layout: "pages", align: "left", weight: 400, trackingEm: -0.02, gapEm: 0.5, highlight: "newest", plate: true, chrome: "run" },
  { ...BASE, id: "ael-receipt", label: "AEL receipt", group: "live", layout: "pages", align: "left", weight: 400, trackingEm: -0.02, gapEm: 0.5, highlight: "newest", plate: true, chrome: "receipt" },
  { ...BASE, id: "ael-headline", label: "AEL headline", group: "live", layout: "pages", weight: 400, trackingEm: -0.05, gapEm: 0.42, highlight: "newest", plate: true, chrome: "headline" },
];

export const TEMPLATE_IDS: readonly string[] = TEMPLATES.map((t) => t.id);

export const GROUP_LABELS: Record<TemplateGroup, string> = { dasar: "Dasar", formal: "Formal", gimmick: "Gimmick", wow: "Wow", live: "Live (AEL)" };

/** The template for a style id. Unknown ids fall back to the dark card, the oldest style. */
export function templateOf(style: string): CaptionTemplate {
  return TEMPLATES.find((t) => t.id === style) ?? TEMPLATES.find((t) => t.id === "card")!;
}

/** The text as it is drawn (and so as it must be measured). */
export function displayText(t: CaptionTemplate, text: string): string {
  return t.uppercase ? text.toLocaleUpperCase("id-ID") : text;
}
