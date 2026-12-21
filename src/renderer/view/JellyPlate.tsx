import { useEffect, useId, useLayoutEffect, useRef } from "react";
import type { PageBox } from "../engine/layout";
import { arrivalS, bounds, jellyOutline, ring, RADIUS_EM, SETTLE_S, spring, toPath, WORD_PACE, type Size } from "./jelly";

/** Room around the page's lines, in em: the plate is about 2.5 em tall for one line, as in the reference video. */
export const JELLY_PAD_X_EM = 0.9;
export const JELLY_PAD_Y_EM = 0.45;
/** A word that only widens the page wobbles the plate this much of a page change. */
const WORD_STRENGTH = 0.25;
/** One frame of the reference video (30 fps): the plate stands empty this long between two pages. */
const EMPTY_PLATE_MS = 1000 / 30;

export interface JellyShape {
  from: Size;
  to: Size;
  fromCenter: [number, number];
  toCenter: [number, number];
  /** performance.now() of the change. */
  at: number;
  strength: number;
  /** Time stretch the outline is drawn with: 1 for a new page, WORD_PACE for a word that only widens it. */
  pace: number;
  /**
   * performance.now() before which a word that appears now stays hidden: the plate reaches its new size first,
   * then the text sharpens in. Never earlier than the previous change's, so words keep their order.
   */
  revealAt: number;
  /** The shape drawn until `at`, when the change starts later than it was made (a new page waits for the old one). */
  before: JellyShape | null;
}

/**
 * Where the kaca plate goes, and when words may appear. Worked out while rendering, before the words, so a word
 * that mounts in the same frame as the change it caused already knows how long to wait (CaptionView passes the
 * wait to Word, which keeps the value it mounted with). Same inputs give the same shape, so extra renders are free.
 * `pageKey` names the page on screen (its first word that is not leaving); an empty key keeps the last one, so a
 * page that fades out as a whole is not taken for a new page.
 */
export function useJellyShape({ box, pageKey, em, reduce, pageExitMs = 0 }: { box: PageBox | null; pageKey: string; em: number; reduce: boolean; pageExitMs?: number }): JellyShape | null {
  const shape = useRef<JellyShape | null>(null);
  const lastPage = useRef(pageKey);
  const wasEmpty = useRef(true);
  const lastKey = useRef("");
  const key = box ? `${box.x}|${box.y}|${box.width}|${box.height}|${pageKey}|${em}|${reduce}` : "";
  if (key === lastKey.current) return shape.current;
  lastKey.current = key;
  if (!box) {
    wasEmpty.current = true;
    return shape.current;
  }
  const to: Size = { width: box.width + 2 * JELLY_PAD_X_EM * em, height: box.height + 2 * JELLY_PAD_Y_EM * em };
  const toCenter: [number, number] = [box.x + box.width / 2, box.y + box.height / 2];
  const now = performance.now();
  const prev = shape.current;
  const newPage = pageKey !== "" && pageKey !== lastPage.current;
  if (pageKey !== "") lastPage.current = pageKey;
  if (prev && Math.abs(prev.to.width - to.width) < 0.5 && Math.abs(prev.to.height - to.height) < 0.5 && !newPage) return prev;
  if (!prev || wasEmpty.current) {
    // The first page after an empty stage appears in place at its full width; the plate fades in with it.
    wasEmpty.current = false;
    shape.current = { from: to, to, fromCenter: toCenter, toCenter, at: now - SETTLE_S * 1000, strength: 0, pace: 1, revealAt: now, before: null };
    return shape.current;
  }
  const strength = newPage ? 1 : WORD_STRENGTH;
  const pace = newPage ? 1 : WORD_PACE;
  // A new page holds the plate still while the old words blur out, then moves it, as in the reference video.
  const at = newPage && !reduce ? now + pageExitMs : now;
  // Start from where the plate will be then, so a change in the middle of a wobble does not jump.
  const t = ((at - prev.at) / 1000) * prev.pace;
  const sw = spring(t - 1 / 60, 0.52, 16);
  const sh = spring(t - 1 / 60, 0.3, 15);
  const from: Size = { width: prev.to.width + (prev.from.width - prev.to.width) * sw, height: prev.to.height + (prev.from.height - prev.to.height) * sh };
  const fromCenter: [number, number] = [prev.toCenter[0] + (prev.fromCenter[0] - prev.toCenter[0]) * sw, prev.toCenter[1] + (prev.fromCenter[1] - prev.toCenter[1]) * sw];
  // Words wait until the plate has reached its new size; a new page's words also leave the plate empty for a frame.
  const wait = reduce ? 0 : Math.max(newPage ? EMPTY_PLATE_MS : 0, arrivalS(from, to, em, strength, pace) * 1000);
  const before = at > now ? { ...prev, before: null } : null;
  shape.current = { from, to, fromCenter, toCenter, at, strength, pace, revealAt: Math.max(prev.revealAt, at + wait), before };
  return shape.current;
}

/**
 * The kaca plate: a dark glass slab behind the current page whose outline springs like jelly whenever the page
 * changes size (src/renderer/view/jelly.ts). The outline is drawn into a clip path for the glass and into an SVG
 * for the glossy rim, imperatively on animation frames, and only while it moves. Where it goes comes from
 * useJellyShape.
 */
export function JellyPlate({ shape: next, empty, em, reduce }: { shape: JellyShape | null; empty: boolean; em: number; reduce: boolean }) {
  const rootRef = useRef<HTMLDivElement>(null);
  const glassRef = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const shape = useRef<JellyShape | null>(null);
  const raf = useRef(0);
  const clipId = `ok-jelly-${useId().replace(/[^a-zA-Z0-9]/g, "")}`;

  const draw = (now: number): boolean => {
    const target = shape.current;
    const s = target && now < target.at && target.before ? target.before : target;
    const root = rootRef.current;
    const glass = glassRef.current;
    const svg = svgRef.current;
    if (!s || !root || !glass || !svg) return false;
    const t = Math.max(0, ((now - s.at) / 1000) * s.pace);
    const settled = reduce || t >= SETTLE_S;
    const points = settled ? ring(s.to, RADIUS_EM * em) : jellyOutline({ from: s.from, to: s.to, t, em, strength: s.strength });
    const c = settled ? 0 : spring(t - 1 / 60, 0.52, 16);
    const cx = s.toCenter[0] + (s.fromCenter[0] - s.toCenter[0]) * c;
    const cy = s.toCenter[1] + (s.fromCenter[1] - s.toCenter[1]) * c;
    const b = bounds(points);
    const m = Math.ceil(0.3 * em);
    const left = b.x - m;
    const top = b.y - m;
    const w = b.width + 2 * m;
    const h = b.height + 2 * m;
    const path = toPath(points, -left, -top);
    root.style.transform = `translate(${(cx + left).toFixed(1)}px, ${(cy + top).toFixed(1)}px)`;
    root.style.width = `${w.toFixed(1)}px`;
    root.style.height = `${h.toFixed(1)}px`;
    glass.style.clipPath = `path("${path}")`;
    svg.setAttribute("viewBox", `0 0 ${w.toFixed(1)} ${h.toFixed(1)}`);
    for (const p of svg.querySelectorAll("path")) p.setAttribute("d", path);
    return !settled || s !== target;
  };

  const run = () => {
    cancelAnimationFrame(raf.current);
    if (typeof requestAnimationFrame !== "function") {
      draw(performance.now() + SETTLE_S * 1000 * 2);
      return;
    }
    const step = (now: number) => {
      if (draw(now)) raf.current = requestAnimationFrame(step);
    };
    raf.current = requestAnimationFrame(step);
  };

  useLayoutEffect(() => {
    if (!next) return;
    shape.current = next;
    const now = performance.now();
    if (reduce || ((now - next.at) / 1000) * next.pace >= SETTLE_S) draw(now);
    else run();
  }, [next, reduce]);

  useEffect(() => () => cancelAnimationFrame(raf.current), []);

  return (
    <div ref={rootRef} className="ok-jelly" data-empty={empty} aria-hidden="true">
      <div ref={glassRef} className="ok-jelly-glass" />
      <svg ref={svgRef} className="ok-jelly-rim">
        <defs>
          <clipPath id={`${clipId}-in`}>
            <path />
          </clipPath>
          <linearGradient id={`${clipId}-rim`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" className="ok-jelly-stop" stopOpacity="0.96" />
            <stop offset="0.3" className="ok-jelly-stop" stopOpacity="0.45" />
            <stop offset="0.65" className="ok-jelly-stop" stopOpacity="0.42" />
            <stop offset="1" className="ok-jelly-stop" stopOpacity="0.7" />
          </linearGradient>
          <filter id={`${clipId}-soft`} x="-20%" y="-50%" width="140%" height="200%">
            <feGaussianBlur stdDeviation={0.13 * em} />
          </filter>
        </defs>
        <g clipPath={`url(#${clipId}-in)`}>
          {/* Inner light that fades about 0.32 em in from the rim, and a sharp bevel just inside it. */}
          <path fill="none" stroke={`url(#${clipId}-rim)`} strokeOpacity="0.3" strokeWidth={0.64 * em} filter={`url(#${clipId}-soft)`} />
          <path fill="none" stroke={`url(#${clipId}-rim)`} strokeOpacity="0.22" strokeWidth={0.14 * em} />
        </g>
        {/* The glossy rim: 2 px at 31 px type in the video, brightest along the top. */}
        <path fill="none" stroke={`url(#${clipId}-rim)`} strokeWidth={0.065 * em} />
      </svg>
    </div>
  );
}
