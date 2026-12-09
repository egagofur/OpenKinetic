import type { TextMeasurer } from "./engine/types";

/** Measures text with a canvas so word wrap uses the real font (design decision D1). */
export function canvasMeasurer(): TextMeasurer & { clear(): void } {
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  const cache = new Map<string, number>();
  return {
    width(text, font) {
      const key = `${font}|${text}`;
      const hit = cache.get(key);
      if (hit !== undefined) return hit;
      let w: number;
      if (ctx) {
        ctx.font = font;
        w = ctx.measureText(text).width;
      } else {
        w = text.length * 10;
      }
      if (cache.size > 5000) cache.clear();
      cache.set(key, w);
      return w;
    },
    /** Forget every width, e.g. after a web font finished loading and the fallback widths are stale. */
    clear() {
      cache.clear();
    },
  };
}
