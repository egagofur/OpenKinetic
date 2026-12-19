import { useEffect, useId, useLayoutEffect, useRef } from "react";
import type { PageBox } from "../engine/layout";
import { bounds, jellyOutline, ring, RADIUS_EM, SETTLE_S, spring, toPath, type Size } from "./jelly";

/** Room around the page's lines, in em: the plate is about 2.5 em tall for one line, as in the reference video. */
export const JELLY_PAD_X_EM = 0.9;
export const JELLY_PAD_Y_EM = 0.45;
/** A word that only widens the page wobbles the plate this much of a page change. */
const WORD_STRENGTH = 0.25;

interface Shape {
  from: Size;
  to: Size;
  fromCenter: [number, number];
  toCenter: [number, number];
  at: number;
  strength: number;
}

/**
 * The kaca plate: a dark glass slab behind the current page whose outline springs like jelly whenever the page
 * changes size (src/renderer/view/jelly.ts). The outline is drawn into a clip path for the glass and into an SVG
 * for the glossy rim, imperatively on animation frames, and only while it moves.
 */
export function JellyPlate({ box, pageKey, em, reduce }: { box: PageBox | null; pageKey: string; em: number; reduce: boolean }) {
  const rootRef = useRef<HTMLDivElement>(null);
  const glassRef = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const shape = useRef<Shape | null>(null);
  const lastPage = useRef(pageKey);
  const wasEmpty = useRef(true);
  const raf = useRef(0);
  const clipId = `ok-jelly-${useId().replace(/[^a-zA-Z0-9]/g, "")}`;

  const draw = (now: number): boolean => {
    const s = shape.current;
    const root = rootRef.current;
    const glass = glassRef.current;
    const svg = svgRef.current;
    if (!s || !root || !glass || !svg) return false;
    const t = (now - s.at) / 1000;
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
    return !settled;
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
    if (!box) {
      wasEmpty.current = true;
      return;
    }
    const to: Size = { width: box.width + 2 * JELLY_PAD_X_EM * em, height: box.height + 2 * JELLY_PAD_Y_EM * em };
    const toCenter: [number, number] = [box.x + box.width / 2, box.y + box.height / 2];
    const now = performance.now();
    const prev = shape.current;
    const newPage = pageKey !== lastPage.current;
    lastPage.current = pageKey;
    if (prev && Math.abs(prev.to.width - to.width) < 0.5 && Math.abs(prev.to.height - to.height) < 0.5 && !newPage) return;
    if (!prev || wasEmpty.current) {
      // The first page after an empty stage appears in place; the plate fades in with it.
      wasEmpty.current = false;
      shape.current = { from: to, to, fromCenter: toCenter, toCenter, at: now - SETTLE_S * 1000, strength: 0 };
      draw(now);
      return;
    }
    // Start from where the plate is now, so a change in the middle of a wobble does not jump.
    const t = (now - prev.at) / 1000;
    const sw = spring(t - 1 / 60, 0.52, 16);
    const sh = spring(t - 1 / 60, 0.3, 15);
    const from: Size = { width: prev.to.width + (prev.from.width - prev.to.width) * sw, height: prev.to.height + (prev.from.height - prev.to.height) * sh };
    const fromCenter: [number, number] = [prev.toCenter[0] + (prev.fromCenter[0] - prev.toCenter[0]) * sw, prev.toCenter[1] + (prev.fromCenter[1] - prev.toCenter[1]) * sw];
    shape.current = { from, to, fromCenter, toCenter, at: now, strength: newPage ? 1 : WORD_STRENGTH };
    if (reduce) draw(now);
    else run();
  }, [box?.x, box?.y, box?.width, box?.height, pageKey, em, reduce]);

  useEffect(() => () => cancelAnimationFrame(raf.current), []);

  return (
    <div ref={rootRef} className="ok-jelly" data-empty={box === null} aria-hidden="true">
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
