/**
 * Caption font weight per style. The engine measures with it and CaptionView draws with it, so word wrap
 * matches what is shown.
 */
export function captionFontWeight(style: string): number {
  return style === "pop" ? 700 : 600;
}

/** Space between words in the pop style, in em. Wider than a space so the pill never touches a neighbour. */
export const POP_GAP_EM = 0.86;
