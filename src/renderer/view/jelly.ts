/**
 * Outline of the kaca plate: a rounded slab that moves from its old size to a new one like jelly. Pure geometry, no
 * DOM, so it can be tested and drawn by JellyPlate on any frame.
 *
 * Fitted to the reference video (30 fps, plate edges traced frame by frame):
 * - every point of the outline springs from the old outline to the new one on its own; the width uses the spring
 *   measured on the plate's left edge (damping 0.52, 16 rad/s), the height the spring measured when the plate grew
 *   from one line to two (damping 0.3, 15 rad/s, about 35 % overshoot);
 * - the left end moves first and the middle lags a little, so the slab bulges unevenly instead of rippling;
 * - while it moves the corners round out like a droplet, then return to 0.75 em;
 * - a wide bulge (about 16 em long) runs from left to right and the top and bottom edges breathe in and out; both
 *   settle within a few hundred milliseconds.
 * Everything is slowed down by SLOW, which the owner picked by eye, and the bulge is 1.5x the measured one so it reads.
 */

export interface Size {
  width: number;
  height: number;
}

/** Time stretch picked by eye against the reference video. */
export const SLOW = 1.6;
/** Corner radius at rest, in em. */
export const RADIUS_EM = 0.75;
/** After this many seconds since the last change the outline is back at rest. */
export const SETTLE_S = 1.4;

/** Points per side: top, top-right corner, right, bottom-right, bottom, bottom-left, left, top-left. */
const COUNTS = [50, 13, 14, 13, 50, 13, 14, 13] as const;
export const OUTLINE_POINTS = COUNTS.reduce((a, b) => a + b, 0);

/** Under-damped spring from 1 (start) to 0 (rest). */
export function spring(t: number, damping: number, omega: number): number {
  if (t <= 0) return 1;
  const w = omega / SLOW;
  const wd = w * Math.sqrt(1 - damping * damping);
  return Math.exp(-damping * w * t) * (Math.cos(wd * t) + ((damping * w) / wd) * Math.sin(wd * t));
}

/** A rounded rectangle centred on 0,0 with a fixed number of points on each side, so two of them pair up point by point. */
export function ring(size: Size, radius: number): Array<[number, number]> {
  const { width: w, height: h } = size;
  const r = Math.max(0, Math.min(radius, w / 2, h / 2));
  const out: Array<[number, number]> = [];
  COUNTS.forEach((count, side) => {
    for (let j = 0; j < count; j++) {
      const f = j / count;
      const arc = (start: number): [number, number] => [Math.cos(start + (f * Math.PI) / 2) * r, Math.sin(start + (f * Math.PI) / 2) * r];
      let x: number;
      let y: number;
      switch (side) {
        case 0: [x, y] = [r + f * (w - 2 * r), 0]; break;
        case 1: { const [c, s] = arc(-Math.PI / 2); [x, y] = [w - r + c, r + s]; break; }
        case 2: [x, y] = [w, r + f * (h - 2 * r)]; break;
        case 3: { const [c, s] = arc(0); [x, y] = [w - r + c, h - r + s]; break; }
        case 4: [x, y] = [w - r - f * (w - 2 * r), h]; break;
        case 5: { const [c, s] = arc(Math.PI / 2); [x, y] = [r + c, h - r + s]; break; }
        case 6: [x, y] = [0, h - r - f * (h - 2 * r)]; break;
        default: { const [c, s] = arc(Math.PI); [x, y] = [r + c, r + s]; break; }
      }
      out.push([x - w / 2, y - h / 2]);
    }
  });
  return out;
}

export interface JellyInput {
  from: Size;
  to: Size;
  /** Seconds since the change. */
  t: number;
  /** Font size in px; every length above is in em. */
  em: number;
  /** 1 for a new page, smaller for a word that only widens the page. */
  strength: number;
}

/** The outline at time `t`, centred on 0,0. With `t` past SETTLE_S it is the plain rounded rectangle of `to`. */
export function jellyOutline({ from, to, t, em, strength }: JellyInput): Array<[number, number]> {
  const frame = 1 / 30;
  // The springs start half a frame after the change, as in the video.
  const ts = t - 0.5 * frame;
  // Corners swell while the slab moves.
  const swell = ts <= 0 ? 0 : Math.min(1, ts / (0.03 * SLOW)) * Math.exp(-ts / (0.12 * SLOW));
  const radius = RADIUS_EM * em * (1 + 0.8 * swell * strength);
  const a = ring(to, Math.min(radius, from.height / 2));
  const b = ring(from, Math.min(radius, to.height / 2));
  // The running bulge and the breathing edges.
  const dw = Math.max(0, t + 0.4 * frame);
  const env = Math.exp(-dw / (0.36 * SLOW)) * strength;
  const bulge = 0.1 * em * env;
  const breath = 0.13 * em * env * Math.sin((11.7 / SLOW) * dw + 5.26);
  const k = (2 * Math.PI) / (15.8 * em);
  const om = k * (43.2 / SLOW) * em;
  const n = a.length;
  const out: Array<[number, number]> = [];
  for (let i = 0; i < n; i++) {
    const [xn, yn] = a[i]!;
    const [xo, yo] = b[i]!;
    const u = (xn + to.width / 2) / Math.max(1, to.width);
    const delay = (1.5 * u + Math.sin(Math.PI * u)) * frame * SLOW;
    const tt = Math.max(0, ts - delay);
    let x = xn + (xo - xn) * spring(tt - 0.5 * frame, 0.52, 16);
    let y = yn + (yo - yn) * spring(tt, 0.3, 15);
    // Outward normal of the resting outline at this point.
    const [px, py] = a[(i + n - 1) % n]!;
    const [qx, qy] = a[(i + 1) % n]!;
    let nx = qy - py;
    let ny = px - qx;
    const len = Math.hypot(nx, ny) || 1;
    nx /= len;
    ny /= len;
    const d = Math.abs(ny) * (bulge * Math.sin(k * (xn + to.width / 2) - om * dw + 3.03) + breath) + 0.35 * Math.abs(nx) * breath;
    x += nx * d;
    y += ny * d;
    out.push([x, y]);
  }
  return out;
}

/** An SVG/CSS path from outline points, shifted by `dx`, `dy`. */
export function toPath(points: Array<[number, number]>, dx = 0, dy = 0): string {
  return `M${points.map(([x, y]) => `${(x + dx).toFixed(1)} ${(y + dy).toFixed(1)}`).join("L")}Z`;
}

/** The smallest box holding the outline. */
export function bounds(points: Array<[number, number]>): { x: number; y: number; width: number; height: number } {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const [x, y] of points) {
    x0 = Math.min(x0, x);
    y0 = Math.min(y0, y);
    x1 = Math.max(x1, x);
    y1 = Math.max(y1, y);
  }
  return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
}

/**
 * How much faster than a page change the plate moves when a word only widens the page. The reference video has no
 * such change (its plate was sized to the whole page after recording), so this is free to pick: fast enough that a
 * new word waits only about 150 ms for the plate, slow enough to still read as jelly.
 */
export const WORD_PACE = 2;
/** The plate has "reached" its new size once it has come this far towards it. The rest is overshoot and wobble. */
export const ARRIVED = 0.9;

/**
 * Seconds, in real time, until the outline has come ARRIVED of the way from `from` to `to` in every direction that
 * changes by a pixel or more; 0 when the size does not change. New words wait this long before they appear, so the
 * plate reaches its width first and the text follows (`pace` is the time stretch the plate is drawn with).
 */
export function arrivalS(from: Size, to: Size, em: number, strength: number, pace = 1): number {
  const dw = to.width - from.width;
  const dh = to.height - from.height;
  const moves = (d: number) => Math.abs(d) >= 1;
  if (!moves(dw) && !moves(dh)) return 0;
  const reached = (have: number, start: number, d: number) => !moves(d) || (have - start) / d >= ARRIVED;
  const end = SETTLE_S / pace;
  for (let t = 0; t < end; t += 1 / 120) {
    const b = bounds(jellyOutline({ from, to, t: t * pace, em, strength }));
    if (reached(b.width, from.width, dw) && reached(b.height, from.height, dh)) return t;
  }
  return end;
}
