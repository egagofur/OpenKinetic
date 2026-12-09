import { motion, useReducedMotion } from "motion/react";
import type { CSSProperties } from "react";
import type { RenderConfig } from "@/types/subtitle-event";
import { captionFontWeight } from "../engine/font";
import { displayText, templateOf, type CaptionTemplate } from "../templates";
import type { RenderFrame, RenderWord } from "../engine/types";
import "./caption.css";

const SPRING = { type: "spring", duration: 0.4, bounce: 0 } as const;
const INSTANT = { duration: 0 } as const;
/** Paged lines re-centre quickly when a word joins, like the pop reference. */
const FAST = { type: "spring", duration: 0.2, bounce: 0 } as const;

type Vars = CSSProperties & Record<`--${string}`, string | number>;

/** Letters as spans with their index, so the terminal template can type them in one after another. */
function Letters({ text }: { text: string }) {
  return (
    <>
      {[...text].map((ch, i) => (
        <span key={i} className="ok-char" style={{ "--ok-i": i } as Vars}>
          {ch}
        </span>
      ))}
    </>
  );
}

function Word({ word, still, active, fast, template }: { word: RenderWord; still: boolean; active: boolean; fast: boolean; template: CaptionTemplate }) {
  const t = still ? INSTANT : fast ? FAST : SPRING;
  const cf = word.crossfadeFrom;
  const style: Vars = {
    "--ok-opacity": word.opacity,
    "--ok-scale": word.scale,
    "--ok-old-opacity": cf ? word.opacity * (1 - cf.progress) : 0,
  };
  const newStyle: Vars = cf ? { ...style, "--ok-opacity": word.opacity * cf.progress } : style;
  const shown = displayText(template, word.text);
  const glyphStyle: Vars = { ...newStyle, "--ok-n": [...shown].length };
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
      <span className="ok-glyphs" style={glyphStyle} data-text={shown}>
        {template.perChar ? <Letters text={shown} /> : shown}
      </span>
      {cf && (
        <span className="ok-glyphs ok-old" style={style} aria-hidden="true" data-text={displayText(template, cf.text)}>
          {displayText(template, cf.text)}
        </span>
      )}
    </motion.span>
  );
}

/**
 * The word that gets the highlight. Card: the last word that is not settled yet. Templates that highlight the
 * newest word (pop, kelas, creator, …): the newest word on the page, settled or not, until the page leaves.
 * Templates without a highlight: none.
 */
export function activeWordId(words: RenderWord[], style = "card"): string | null {
  const t = templateOf(style);
  if (t.layout !== "scroll" && t.highlight === "none") return null;
  for (let i = words.length - 1; i >= 0; i--) {
    const w = words[i]!;
    if (t.layout !== "scroll") return w.phase === "exiting" ? null : w.id;
    if (w.phase === "entering" || w.phase === "tentative") return w.id;
  }
  return null;
}

/**
 * Draws one frame. Style "card": a dark rounded card (DESIGN.md, caption template). Every other style is a
 * template from src/renderer/templates.ts drawn by caption.css: pages of words, an optional plate behind them,
 * and the newest word highlighted when the template says so. Positions spring towards the
 * engine's layout; opacity and scale come straight from the frame. The card fades out when no word is left.
 */
export function CaptionView({ frame, config }: { frame: RenderFrame; config: RenderConfig }) {
  const reduce = useReducedMotion() ?? false;
  const template = templateOf(config.style);
  const active = activeWordId(frame.words, config.style);
  const stage: CSSProperties = {
    width: config.max_width_px,
    height: config.max_height_px,
    fontSize: config.font_size_px,
    lineHeight: config.line_height,
    fontWeight: captionFontWeight(config.style),
    fontStyle: template.italic ? "italic" : undefined,
    letterSpacing: template.trackingEm ? `${template.trackingEm}em` : undefined,
    fontFamily: `${config.font_family}, var(--caption-font)`,
  };
  const box = template.plate ? frame.box : null;
  const plate: CSSProperties | undefined = box ? { left: box.x, top: box.y, width: box.width, height: box.height } : undefined;
  // A new page gets a new inner plate, so its entry animation plays once per page.
  const pageKey = frame.words[0]?.id ?? "";
  return (
    <div className="ok-card" data-style={config.style} data-empty={frame.words.length === 0}>
      <div className="ok-stage" data-testid="caption-stage" style={stage} aria-live="off">
        <motion.div className="ok-scroll" initial={{ y: -frame.scrollY }} animate={{ y: -frame.scrollY }} transition={reduce ? INSTANT : SPRING}>
          {plate && (
            <motion.div className="ok-plate" layout style={plate} transition={reduce ? INSTANT : FAST} aria-hidden="true">
              <div key={pageKey} className="ok-plate-in" />
            </motion.div>
          )}
          {frame.words.map((w) => (
            <Word key={w.id} word={w} still={reduce} active={w.id === active} fast={template.layout !== "scroll"} template={template} />
          ))}
        </motion.div>
      </div>
    </div>
  );
}
