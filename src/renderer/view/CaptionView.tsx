import { motion, useReducedMotion } from "motion/react";
import type { CSSProperties } from "react";
import type { RenderConfig } from "@/types/subtitle-event";
import { captionFontWeight } from "../engine/font";
import type { RenderFrame, RenderWord } from "../engine/types";
import "./caption.css";

const SPRING = { type: "spring", duration: 0.4, bounce: 0 } as const;
const INSTANT = { duration: 0 } as const;
/** Pop lines re-centre quickly when a word joins, like the reference. */
const FAST = { type: "spring", duration: 0.2, bounce: 0 } as const;

type Vars = CSSProperties & Record<`--${string}`, string | number>;

function Word({ word, still, active, fast }: { word: RenderWord; still: boolean; active: boolean; fast: boolean }) {
  const t = still ? INSTANT : fast ? FAST : SPRING;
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

/**
 * The word that gets the highlight pill. Card: the last word that is not settled yet. Pop: the newest word on
 * the page, settled or not, until the page leaves.
 */
export function activeWordId(words: RenderWord[], style = "card"): string | null {
  for (let i = words.length - 1; i >= 0; i--) {
    const w = words[i]!;
    if (style === "pop") return w.phase === "exiting" ? null : w.id;
    if (w.phase === "entering" || w.phase === "tentative") return w.id;
  }
  return null;
}

/**
 * Draws one frame. Style "card": a dark rounded card (DESIGN.md, caption template). Style "pop": no card,
 * pages of centred white words with the newest on an orange pill. Positions spring towards the
 * engine's layout; opacity and scale come straight from the frame. The card fades out when no word is left.
 */
export function CaptionView({ frame, config }: { frame: RenderFrame; config: RenderConfig }) {
  const reduce = useReducedMotion() ?? false;
  const active = activeWordId(frame.words, config.style);
  const stage: CSSProperties = {
    width: config.max_width_px,
    height: config.max_height_px,
    fontSize: config.font_size_px,
    lineHeight: config.line_height,
    fontWeight: captionFontWeight(config.style),
    fontFamily: `${config.font_family}, var(--caption-font)`,
  };
  return (
    <div className="ok-card" data-style={config.style} data-empty={frame.words.length === 0}>
      <div className="ok-stage" data-testid="caption-stage" style={stage} aria-live="off">
        <motion.div className="ok-scroll" initial={{ y: -frame.scrollY }} animate={{ y: -frame.scrollY }} transition={reduce ? INSTANT : SPRING}>
          {frame.words.map((w) => (
            <Word key={w.id} word={w} still={reduce} active={w.id === active} fast={config.style === "pop"} />
          ))}
        </motion.div>
      </div>
    </div>
  );
}
