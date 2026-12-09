import { motion, useReducedMotion } from "motion/react";
import type { CSSProperties } from "react";
import type { RenderConfig } from "@/types/subtitle-event";
import { CAPTION_FONT_WEIGHT } from "../engine/font";
import type { RenderFrame, RenderWord } from "../engine/types";
import "./caption.css";

const SPRING = { type: "spring", duration: 0.4, bounce: 0 } as const;
const INSTANT = { duration: 0 } as const;

type Vars = CSSProperties & Record<`--${string}`, string | number>;

function Word({ word, still, active }: { word: RenderWord; still: boolean; active: boolean }) {
  const t = still ? INSTANT : SPRING;
  const cf = word.crossfadeFrom;
  const style: Vars = {
    "--ok-opacity": word.opacity,
    "--ok-scale": word.scale,
    "--ok-old-opacity": cf ? word.opacity * (1 - cf.progress) : 0,
  };
  const newStyle: Vars = cf ? { ...style, "--ok-opacity": word.opacity * cf.progress } : style;
  return (
    <motion.span
      className="ok-word"
      data-id={word.id}
      data-phase={word.phase}
      data-active={active || undefined}
      data-x={word.x}
      data-y={word.y}
      initial={{ x: word.x, y: word.y }}
      animate={{ x: word.x, y: word.y }}
      transition={t}
    >
      <span className="ok-glyphs" style={newStyle}>
        {word.text}
      </span>
      {cf && (
        <span className="ok-glyphs ok-old" style={style} aria-hidden="true">
          {cf.text}
        </span>
      )}
    </motion.span>
  );
}

/** The word being spoken: the last one that is not settled yet. It gets the highlight pill. */
export function activeWordId(words: RenderWord[]): string | null {
  for (let i = words.length - 1; i >= 0; i--) {
    const w = words[i]!;
    if (w.phase === "entering" || w.phase === "tentative") return w.id;
  }
  return null;
}

/**
 * Draws one frame on a dark rounded card (DESIGN.md, caption template). Positions spring towards the
 * engine's layout; opacity and scale come straight from the frame. The card fades out when no word is left.
 */
export function CaptionView({ frame, config }: { frame: RenderFrame; config: RenderConfig }) {
  const reduce = useReducedMotion() ?? false;
  const active = activeWordId(frame.words);
  const stage: CSSProperties = {
    width: config.max_width_px,
    height: config.max_height_px,
    fontSize: config.font_size_px,
    lineHeight: config.line_height,
    fontWeight: CAPTION_FONT_WEIGHT,
    fontFamily: `${config.font_family}, var(--caption-font)`,
  };
  return (
    <div className="ok-card" data-empty={frame.words.length === 0}>
      <div className="ok-stage" data-testid="caption-stage" style={stage} aria-live="off">
        <motion.div className="ok-scroll" initial={{ y: -frame.scrollY }} animate={{ y: -frame.scrollY }} transition={reduce ? INSTANT : SPRING}>
          {frame.words.map((w) => (
            <Word key={w.id} word={w} still={reduce} active={w.id === active} />
          ))}
        </motion.div>
      </div>
    </div>
  );
}
