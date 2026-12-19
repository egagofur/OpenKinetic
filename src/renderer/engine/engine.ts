import type { RenderConfig, SnapshotWord, WordPayload } from "@/types/subtitle-event";
import { clamp01, easeOut, lerp } from "./easing";
import { displayText, ROLE_STYLE, templateOf, wordRole, type CaptionTemplate } from "../templates";
import { captionFont, roleFont } from "./font";
import { layoutPages, layoutRolling, layoutWords, type PageBox } from "./layout";
import type { EngineOptions, RenderFrame, RenderWord, TextMeasurer, TickResult, WordPhase } from "./types";

/** One 60 fps frame, rounded up (Requirement 10.6). */
const FRAME_MS = 16;
/** Scale a word starts from. Never 0: nothing in the UI animates from scale(0). */
const ENTER_SCALE = 0.9;

interface WordState {
  segment: number;
  index: number;
  text: string;
  addedAt: number;
  committedAt?: number;
  /** Opacity at the moment of the commit, so the rise is continuous. */
  opacityAtCommit: number;
  /** Set when the text was replaced. */
  replacedAt?: number;
  previousText?: string;
  exitStart?: number;
  opacityAtExit: number;
}

const idOf = (segment: number, index: number): string => `${segment}:${index}`;

/**
 * Turns word events into renderable frames. It never reads real time: every answer is a function of the
 * injected clock and the events applied so far (Requirement 10.7).
 */
export class AnimationEngine {
  private o: EngineOptions;
  private config: RenderConfig;
  private words = new Map<string, WordState>();
  private layoutCache: Map<string, { x: number; y: number }> | null = null;
  private scrollY = 0;
  private box: PageBox | null = null;
  /** Where each word of the page on screen was last placed, so a page that leaves can fade out where it stood. */
  private lastPositions = new Map<string, { x: number; y: number }>();
  /** Words of a page that just left, fading out for `pageExitMs` (templates that set it). */
  private leaving = new Map<string, { text: string; x: number; y: number; start: number }>();

  constructor(o: EngineOptions) {
    this.o = o;
    this.config = o.config;
  }

  private warn(message: string): void {
    this.o.warn?.(message);
  }

  private font(): string {
    return captionFont(this.config.style, this.config.font_size_px, this.config.font_family);
  }

  private get template(): CaptionTemplate {
    return templateOf(this.config.style);
  }

  /** Every template but the dark card shows pages (or a rolling stack) of the newest words instead of a scrolling block. */
  private get paged(): boolean {
    return this.template.layout !== "scroll";
  }

  /** Measures what is drawn: upper case and letter spacing included, so wrap and centring match the screen. */
  private measurer(): TextMeasurer {
    const t = this.template;
    const size = this.config.font_size_px;
    const tracking = (t.trackingEm ?? 0) * size;
    const base = this.o.measurer;
    if (t.wordRoles) {
      // Every role has its own size, weight and slant (kaca): measure each word as it is drawn.
      return {
        width: (text, font) => {
          const shown = displayText(t, text);
          if (text === " ") return base.width(shown, font);
          const role = wordRole(t, text);
          const r = ROLE_STYLE[role];
          const track = (r.trackingEm ?? t.trackingEm ?? 0) * size * r.scale;
          return base.width(shown, roleFont(this.config.style, role, size, this.config.font_family)) + track * [...shown].length;
        },
      };
    }
    return {
      width: (text, font) => {
        const shown = displayText(t, text);
        return base.width(shown, font) + tracking * [...shown].length;
      },
    };
  }

  private ordered(): WordState[] {
    return [...this.words.values()].sort((a, b) => a.segment - b.segment || a.index - b.index);
  }

  apply(ev: WordPayload): void {
    const now = this.o.clock.now();
    const id = idOf(ev.segment_id, ev.index);
    const existing = this.words.get(id);
    switch (ev.op) {
      case "add": {
        this.words.set(id, {
          segment: ev.segment_id,
          index: ev.index,
          text: ev.text ?? "",
          addedAt: now,
          opacityAtCommit: 0,
          opacityAtExit: 0,
        });
        this.layoutCache = null;
        this.capWords();
        return;
      }
      case "replace": {
        if (!existing || existing.exitStart !== undefined) return this.unknown("replace", id);
        if (ev.text !== undefined && ev.text !== existing.text) {
          existing.previousText = existing.text;
          existing.text = ev.text;
          existing.replacedAt = now;
          this.layoutCache = null;
        }
        return;
      }
      case "commit": {
        if (!existing || existing.exitStart !== undefined) return this.unknown("commit", id);
        if (existing.committedAt !== undefined) return;
        existing.opacityAtCommit = this.opacityOf(existing, now);
        existing.committedAt = now;
        if (ev.text !== undefined && ev.text !== existing.text) {
          existing.previousText = existing.text;
          existing.text = ev.text;
          existing.replacedAt = now;
          this.layoutCache = null;
        }
        return;
      }
      case "remove": {
        if (!existing) return this.unknown("remove", id);
        if (this.paged) {
          // Pop pages cut, they do not fade: a word the recognizer took back simply goes.
          this.words.delete(id);
          this.layoutCache = null;
          return;
        }
        if (existing.exitStart === undefined) {
          existing.opacityAtExit = this.opacityOf(existing, now);
          existing.exitStart = now;
        }
        return;
      }
    }
  }

  private unknown(op: string, id: string): void {
    // Only the op and the id: speech text must never reach a log.
    this.warn(`ignored ${op} for unknown or exiting word ${id}`);
  }

  /** Requirement 10.9: never hold more than `max_words`; drop the oldest committed words first. */
  private capWords(): void {
    const max = this.config.max_words;
    if (this.words.size <= max) return;
    for (const w of this.ordered()) {
      if (this.words.size <= max) break;
      if (w.committedAt !== undefined) {
        this.words.delete(idOf(w.segment, w.index));
        this.layoutCache = null;
      }
    }
  }

  /** Replaces everything with the words a joining client is told about. */
  applySnapshot(snapshot: SnapshotWord[]): void {
    const now = this.o.clock.now();
    this.words.clear();
    this.layoutCache = null;
    const lifetime = this.config.display_ms + this.config.exit_ms;
    for (const s of snapshot) {
      const base = {
        segment: s.segment_id,
        index: s.index,
        text: s.text,
        opacityAtExit: 0,
      };
      if (s.state === "tentative") {
        this.words.set(idOf(s.segment_id, s.index), { ...base, addedAt: now - s.age_ms, opacityAtCommit: 0 });
        continue;
      }
      if (s.age_ms >= lifetime) continue; // already gone on the sender's side
      const committedAt = now - s.age_ms;
      const word: WordState = {
        ...base,
        addedAt: committedAt - this.config.enter_ms - this.config.crossfade_ms,
        committedAt,
        opacityAtCommit: this.config.tentative_opacity,
      };
      if (s.age_ms >= this.config.display_ms) {
        word.exitStart = committedAt + this.config.display_ms;
        word.opacityAtExit = this.config.committed_opacity;
      }
      this.words.set(idOf(s.segment_id, s.index), word);
    }
    this.capWords();
  }

  /** Switches to a new config (a new session) and forgets every word. */
  configure(config: RenderConfig): void {
    this.config = config;
    this.reset();
  }

  /** Switches to another look mid-session: keeps every word and its timing, lays them out again in the new style. */
  restyle(config: RenderConfig): void {
    this.config = config;
    this.leaving.clear();
    this.layoutCache = null;
    this.scrollY = 0;
  }

  /** Follows a change of the system's reduced-motion setting while the caption is on screen. */
  setReducedMotion(on: boolean): void {
    this.o = { ...this.o, reducedMotion: on };
    if (on) this.leaving.clear();
  }

  /** Lays the words out again with fresh measurements (after a font loads); keeps every word and its state. */
  remeasure(): void {
    this.layoutCache = null;
  }

  reset(): void {
    this.words.clear();
    this.leaving.clear();
    this.lastPositions.clear();
    this.layoutCache = null;
    this.scrollY = 0;
    this.box = null;
  }

  private enterProgress(w: WordState, now: number): number {
    return easeOut(clamp01((now - w.addedAt) / this.config.enter_ms));
  }

  private opacityOf(w: WordState, now: number): number {
    const c = this.config;
    let opacity = lerp(0, c.tentative_opacity, this.enterProgress(w, now));
    if (w.committedAt !== undefined) {
      const p = easeOut(clamp01((now - w.committedAt) / c.crossfade_ms));
      opacity = lerp(w.opacityAtCommit, c.committed_opacity, p);
    }
    if (w.exitStart !== undefined) {
      opacity = lerp(w.opacityAtExit, 0, easeOut(clamp01((now - w.exitStart) / c.exit_ms)));
    }
    return opacity;
  }

  /** Starts the exit of committed words whose display time is over, and removes finished exits. */
  private advanceLifecycle(now: number): void {
    const c = this.config;
    if (this.paged) this.expirePage(now);
    for (const [id, w] of this.words) {
      if (!this.paged && w.exitStart === undefined && w.committedAt !== undefined && now - w.committedAt >= c.display_ms) {
        w.exitStart = w.committedAt + c.display_ms;
        w.opacityAtExit = c.committed_opacity;
      }
      if (w.exitStart !== undefined && now - w.exitStart >= c.exit_ms) {
        this.words.delete(id);
        this.layoutCache = null;
      }
    }
  }

  /** Time the page has been complete, or null while a word is still tentative. */
  private pageDoneAt(): number | null {
    let latest = -Infinity;
    for (const w of this.words.values()) {
      if (w.exitStart !== undefined) continue;
      if (w.committedAt === undefined) return null;
      latest = Math.max(latest, w.committedAt);
    }
    return Number.isFinite(latest) ? latest : null;
  }

  /** Pop: the whole page fades together `display_ms` after its last word was committed. */
  private expirePage(now: number): void {
    const done = this.pageDoneAt();
    if (done === null || now - done < this.config.display_ms) return;
    for (const w of this.words.values()) {
      if (w.exitStart !== undefined) continue;
      w.exitStart = done + this.config.display_ms;
      w.opacityAtExit = this.config.committed_opacity;
    }
  }

  private layout(): Map<string, { x: number; y: number }> {
    if (!this.layoutCache) {
      const c = this.config;
      const ordered = this.ordered();
      if (this.paged) {
        const t = this.template;
        const lineHeight = c.font_size_px * c.line_height;
        const items = ordered.map((w) => ({ id: idOf(w.segment, w.index), text: w.text }));
        const lines = Math.max(1, Math.min(t.maxLines, Math.floor(c.max_height_px / lineHeight)));
        const page =
          t.layout === "rolling"
            ? layoutRolling(items, this.measurer(), this.font(), c.max_width_px, lineHeight, lines)
            : layoutPages(items, this.measurer(), this.font(), c.max_width_px, lineHeight, lines, c.font_size_px * t.gapEm, {
                align: t.align,
                maxWordsPerPage: t.maxWordsPerPage,
              });
        // Committed words of earlier pages are done; tentative ones stay so later events still find them.
        const now = this.o.clock.now();
        for (const w of ordered.slice(0, page.pageStart)) {
          if (w.committedAt === undefined) continue;
          const id = idOf(w.segment, w.index);
          const at = this.lastPositions.get(id);
          if (t.pageExitMs && at && w.exitStart === undefined && !this.o.reducedMotion) this.leaving.set(id, { text: w.text, ...at, start: now });
          this.words.delete(id);
        }
        this.layoutCache = page.positions;
        this.lastPositions = new Map(page.positions);
        this.box = page.box;
        this.scrollY = 0;
        return this.layoutCache;
      }
      this.box = null;
      const result = layoutWords(
        ordered.map((w) => ({ id: idOf(w.segment, w.index), text: w.text })),
        this.measurer(),
        this.font(),
        c.max_width_px,
        c.font_size_px * c.line_height,
        c.max_height_px,
      );
      this.layoutCache = result.positions;
      this.scrollY = result.scrollY;
    }
    return this.layoutCache;
  }

  tick(): TickResult {
    const now = this.o.clock.now();
    this.advanceLifecycle(now);
    const c = this.config;
    const positions = this.layout();
    const reduced = this.o.reducedMotion === true;

    let animating = false;
    let nextExpiry = Infinity;
    const words: RenderWord[] = [];
    for (const w of this.ordered()) {
      const id = idOf(w.segment, w.index);
      const placed = positions.get(id);
      if (!placed && this.paged) continue; // on an earlier page
      const pos = placed ?? { x: 0, y: 0 };
      const entering = now - w.addedAt < c.enter_ms;
      const committing = w.committedAt !== undefined && now - w.committedAt < c.crossfade_ms;
      const crossfading = w.replacedAt !== undefined && now - w.replacedAt < c.crossfade_ms;
      const exiting = w.exitStart !== undefined;
      if (entering || committing || crossfading || exiting) animating = true;
      if (!this.paged && !exiting && w.committedAt !== undefined) nextExpiry = Math.min(nextExpiry, w.committedAt + c.display_ms - now);

      const phase: WordPhase = exiting ? "exiting" : entering ? "entering" : w.committedAt !== undefined ? "committed" : "tentative";
      const word: RenderWord = {
        id,
        text: w.text,
        x: pos.x,
        y: pos.y,
        opacity: this.opacityOf(w, now),
        scale: reduced ? 1 : lerp(ENTER_SCALE, 1, this.enterProgress(w, now)),
        phase,
      };
      if (crossfading && w.previousText !== undefined && w.replacedAt !== undefined) {
        word.crossfadeFrom = { text: w.previousText, progress: easeOut(clamp01((now - w.replacedAt) / c.crossfade_ms)) };
      }
      words.push(word);
    }

    const exitMs = this.template.pageExitMs ?? 0;
    const leaving: RenderWord[] = [];
    for (const [id, l] of this.leaving) {
      const p = exitMs > 0 ? (now - l.start) / exitMs : 1;
      if (p >= 1) {
        this.leaving.delete(id);
        continue;
      }
      animating = true;
      leaving.push({ id, text: l.text, x: l.x, y: l.y, opacity: 1 - p, scale: 1, phase: "exiting" });
    }
    words.unshift(...leaving);

    if (this.paged) {
      const done = this.pageDoneAt();
      if (done !== null) nextExpiry = Math.min(nextExpiry, done + c.display_ms - now);
    }
    const frame: RenderFrame = { t: now, words, scrollY: this.scrollY, box: words.length > 0 ? this.box : null };
    const nextWakeMs = animating ? FRAME_MS : Number.isFinite(nextExpiry) ? Math.max(1, Math.ceil(nextExpiry)) : null;
    return { frame, nextWakeMs };
  }
}
