import { motion, useReducedMotion } from "motion/react";
import type { CSSProperties } from "react";
import type { RenderConfig } from "@/types/subtitle-event";
import type { RenderFrame, RenderWord } from "../engine/types";
import "./caption.css";

const SPRING = { type: "spring", duration: 0.4, bounce: 0 } as const;
const INSTANT = { duration: 0 } as const;

type Vars = CSSProperties & Record<`--${string}`, string | number>;

function Word({ word, still }: { word: RenderWord; still: boolean }) {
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

/** Draws one frame. Positions spring towards the engine's layout; opacity and scale come straight from the frame. */
export function CaptionView({ frame, config }: { frame: RenderFrame; config: RenderConfig }) {
  const reduce = useReducedMotion() ?? false;
  const stage: CSSProperties = {
    width: config.max_width_px,
    height: config.max_height_px,
    fontSize: config.font_size_px,
    lineHeight: config.line_height,
    fontFamily: `${config.font_family}, var(--caption-font)`,
  };
  return (
    <div className="ok-stage" data-testid="caption-stage" style={stage} aria-live="off">
      <motion.div className="ok-scroll" initial={{ y: -frame.scrollY }} animate={{ y: -frame.scrollY }} transition={reduce ? INSTANT : SPRING}>
        {frame.words.map((w) => (
          <Word key={w.id} word={w} still={reduce} />
        ))}
      </motion.div>
    </div>
  );
}
