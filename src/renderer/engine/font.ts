import { ROLE_STYLE, templateOf, type WordRole } from "../templates";

/**
 * Caption font weight per style. The engine measures with it and CaptionView draws with it, so word wrap
 * matches what is shown.
 */
export function captionFontWeight(style: string): number {
  return templateOf(style).weight;
}

/** CSS font shorthand the engine measures with: style, weight, size and family as CaptionView draws them. */
export function captionFont(style: string, sizePx: number, family: string): string {
  const t = templateOf(style);
  return `${t.italic ? "italic " : ""}${t.weight} ${sizePx}px ${family}`;
}

/** Space between words in the pop style, in em. Wider than a space so the pill never touches a neighbour. */
export const POP_GAP_EM = templateOf("pop").gapEm;

/** The font a word of `role` is measured and drawn with, in templates with word roles (kaca). */
export function roleFont(style: string, role: WordRole, sizePx: number, family: string): string {
  const t = templateOf(style);
  const r = ROLE_STYLE[role];
  const italic = r.italic ?? t.italic;
  return `${italic ? "italic " : ""}${r.weight ?? t.weight} ${sizePx * r.scale}px ${family}`;
}
