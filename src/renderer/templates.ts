/**
 * Caption templates: one place that says how each style lays out, measures and highlights words. The engine
 * reads it to measure and place words, CaptionView reads it to draw them, the panel reads it to list them.
 * Every id needs a preset in `presets/<id>.json` and an entry in `RenderConfig::preset` (Rust).
 */

export type TemplateGroup = "dasar" | "formal" | "kreator" | "ekspresif" | "live";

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
   * Labels drawn with the page in a layer that only moves, so they never stretch while the plate resizes. The AEL
   * templates (after ael.egagofur.studio): "run" a dark panel with a LIVE header and a timer, "receipt" a paper card
   * with the same header, "headline" a "/ LIVE" mark. "news" the red LANGSUNG tag of berita, "terminal" the title
   * bar of the terminal window.
   */
  chrome?: "run" | "receipt" | "headline" | "news" | "terminal";
  /** Draw a ribbon behind each line (bersih): words learn whether they open or close their line (`data-edge`). */
  ribbon?: boolean;
  /**
   * "jelly": the plate is a dark glass slab whose outline springs like jelly when the page changes size (kaca).
   * Drawn by JellyPlate instead of the plain `.ok-plate`.
   */
  glass?: "jelly";
  /**
   * Words get a role that changes how they are set (kaca): small italic fillers ("yang", "di"), plain bold words, and
   * key words the recognizer wrote in capitals ("AI", "UI"), larger and yellow. The engine measures each role with its
   * own font, see `wordRole` and `roleFont`.
   */
  wordRoles?: boolean;
  /**
   * Pages only: when a new page starts, the old page's words blur out over this many milliseconds instead of
   * vanishing at once (kaca: 70 ms, two frames of the reference video).
   */
  pageExitMs?: number;
}

const BASE = { align: "center", maxLines: 2, gapEm: 0.3, weight: 600, highlight: "none" } as const;

export const TEMPLATES: readonly CaptionTemplate[] = [
  { ...BASE, id: "pop", label: "sorotan oranye", group: "dasar", layout: "pages", weight: 700, gapEm: 0.86, highlight: "newest" },
  { ...BASE, id: "kaca", label: "kaca cair", group: "dasar", layout: "pages", weight: 700, trackingEm: -0.02, gapEm: 0.3, plate: true, glass: "jelly", wordRoles: true, pageExitMs: 70 },
  { ...BASE, id: "card", label: "kartu gelap", group: "dasar", layout: "scroll", align: "left", gapEm: 0.26 },
  { ...BASE, id: "fokus", label: "fokus", group: "dasar", layout: "pages", weight: 600, trackingEm: -0.015, gapEm: 0.28, highlight: "newest" },
  { ...BASE, id: "streaming", label: "bersih", group: "formal", layout: "pages", weight: 600, trackingEm: -0.005, gapEm: 0.26, ribbon: true },
  { ...BASE, id: "berita", label: "berita", group: "formal", layout: "pages", align: "left", weight: 600, gapEm: 0.26, plate: true, chrome: "news" },
  { ...BASE, id: "kelas", label: "kelas", group: "formal", layout: "pages", weight: 500, gapEm: 0.3, highlight: "newest", plate: true },
  { ...BASE, id: "dokumenter", label: "dokumenter", group: "formal", layout: "pages", weight: 400, gapEm: 0.28 },
  { ...BASE, id: "creator", label: "creator", group: "kreator", layout: "pages", weight: 400, uppercase: true, gapEm: 0.24, maxWordsPerPage: 3, highlight: "newest" },
  { ...BASE, id: "kapsul", label: "kapsul", group: "kreator", layout: "pages", maxLines: 1, weight: 700, gapEm: 0.42, maxWordsPerPage: 4, highlight: "newest", plate: true },
  { ...BASE, id: "karaoke", label: "karaoke", group: "kreator", layout: "pages", weight: 800, gapEm: 0.3 },
  { ...BASE, id: "komik", label: "komik", group: "kreator", layout: "pages", weight: 800, gapEm: 0.26, plate: true },
  { ...BASE, id: "terminal", label: "terminal", group: "kreator", layout: "pages", align: "left", maxLines: 3, weight: 500, gapEm: 0.55, highlight: "newest", plate: true, perChar: true, chrome: "terminal" },
  { ...BASE, id: "neon", label: "aurora", group: "ekspresif", layout: "pages", weight: 700, gapEm: 0.3, highlight: "newest" },
  { ...BASE, id: "tumpuk", label: "tumpuk 3D", group: "ekspresif", layout: "rolling", maxLines: 3, weight: 400, uppercase: true, gapEm: 0, highlight: "newest" },
  { ...BASE, id: "stabilo", label: "stabilo", group: "ekspresif", layout: "pages", weight: 700, gapEm: 0.36, highlight: "newest" },
  { ...BASE, id: "ael-run", label: "AEL live run", group: "live", layout: "pages", align: "left", weight: 400, trackingEm: -0.02, gapEm: 0.5, highlight: "newest", plate: true, chrome: "run" },
  { ...BASE, id: "ael-receipt", label: "AEL receipt", group: "live", layout: "pages", align: "left", weight: 400, trackingEm: -0.02, gapEm: 0.5, highlight: "newest", plate: true, chrome: "receipt" },
  { ...BASE, id: "ael-headline", label: "AEL headline", group: "live", layout: "pages", weight: 400, trackingEm: -0.05, gapEm: 0.42, highlight: "newest", plate: true, chrome: "headline" },
];

export const TEMPLATE_IDS: readonly string[] = TEMPLATES.map((t) => t.id);

export const GROUP_LABELS: Record<TemplateGroup, string> = { dasar: "Dasar", formal: "Formal", kreator: "Kreator", ekspresif: "Ekspresif", live: "Live (AEL)" };

/** The template for a style id. Unknown ids fall back to the dark card, the oldest style. */
export function templateOf(style: string): CaptionTemplate {
  return TEMPLATES.find((t) => t.id === style) ?? TEMPLATES.find((t) => t.id === "card")!;
}

/** The text as it is drawn (and so as it must be measured). */
export function displayText(t: CaptionTemplate, text: string): string {
  return t.uppercase ? text.toLocaleUpperCase("id-ID") : text;
}

export type WordRole = "filler" | "plain" | "key";

/**
 * Small connecting words that kaca sets small and italic, as in the reference video ("yang kayak gini", "di salah
 * satu halaman"). Indonesian, because the recognizer is set to Indonesian (speech/mod.rs).
 */
export const FILLER_WORDS: ReadonlySet<string> = new Set([
  "yang", "di", "ke", "dari", "untuk", "dan", "atau", "ini", "itu", "kalian", "ya", "adalah", "salah", "satu", "kalau",
  "dengan", "pada", "oleh", "akan", "juga", "saja", "aja", "sih", "kok", "dong", "deh", "pun", "para", "sebuah",
  "tersebut", "bagi", "agar", "supaya", "tapi", "tetapi", "karena", "jadi", "lalu", "maka",
]);

/**
 * How a word is set in a template with word roles. Fillers come from FILLER_WORDS; a word of two or more letters that
 * is all capitals ("AI", "ICON") is a key word. Punctuation around the word does not count.
 */
export function wordRole(t: CaptionTemplate, text: string): WordRole {
  if (!t.wordRoles) return "plain";
  const bare = text.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");
  if (FILLER_WORDS.has(bare.toLocaleLowerCase("id-ID"))) return "filler";
  const letters = bare.replace(/[^\p{L}]/gu, "");
  if (letters.length >= 2 && letters === letters.toLocaleUpperCase("id-ID") && letters !== letters.toLocaleLowerCase("id-ID")) return "key";
  return "plain";
}

/** Size, weight, slant and tracking of a role, relative to the template (kaca, measured from the reference video). */
export const ROLE_STYLE: Record<WordRole, { scale: number; weight?: number; italic?: boolean; trackingEm?: number }> = {
  filler: { scale: 0.8, weight: 500, italic: true, trackingEm: 0 },
  plain: { scale: 1 },
  key: { scale: 1.12 },
};
