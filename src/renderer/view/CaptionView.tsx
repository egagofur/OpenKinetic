import { motion, useReducedMotion } from "motion/react";
import { useEffect, useState, type CSSProperties } from "react";
import type { RenderConfig } from "@/types/subtitle-event";
import { captionFontWeight } from "../engine/font";
import { displayText, templateOf, wordRole, type CaptionTemplate } from "../templates";
import { JellyPlate, useJellyShape } from "./JellyPlate";
import type { RenderFrame, RenderWord } from "../engine/types";
import "./caption.css";

const SPRING = { type: "spring", duration: 0.4, bounce: 0 } as const;
const INSTANT = { duration: 0 } as const;
/** Paged lines re-centre quickly when a word joins, like the pop reference. */
const FAST = { type: "spring", duration: 0.2, bounce: 0 } as const;

type Vars = CSSProperties & Record<`--${string}`, string | number>;

/** hh:mm:ss since `since` (a performance.now() time), ticking once a second. */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(Math.floor(total / 3600))}:${two(Math.floor(total / 60) % 60)}:${two(total % 60)}`;
}

function LiveClock({ since }: { since: number }) {
  const [now, setNow] = useState(() => performance.now());
  useEffect(() => {
    const id = setInterval(() => setNow(performance.now()), 1000);
    return () => clearInterval(id);
  }, []);
  return <span className="ok-chrome-time">{formatElapsed(now - since)}</span>;
}

/**
 * Labels that ride with the page. AEL: fixed English labels, as on ael.egagofur.studio; the timer runs from the
 * start of the session and is absent outside one. Berita: the red LANGSUNG tag. Terminal: the window's title bar.
 */
function Chrome({ kind, liveSince }: { kind: NonNullable<CaptionTemplate["chrome"]>; liveSince: number | null }) {
  if (kind === "news") {
    return (
      <div className="ok-chrome-bar">
        <span className="ok-chrome-tag">
          <span className="ok-chrome-dot" /> LANGSUNG
        </span>
      </div>
    );
  }
  if (kind === "terminal") {
    return (
      <div className="ok-chrome-bar">
        <span>● ● ●</span>
        <span>live — zsh</span>
      </div>
    );
  }
  if (kind === "headline") {
    return (
      <div className="ok-chrome-bar">
        <span>
          <span className="ok-chrome-slash">/</span> LIVE
        </span>
      </div>
    );
  }
  return (
    <div className="ok-chrome-bar">
      <span>
        <span className="ok-chrome-dot" /> LIVE <span className="ok-chrome-sep">·</span> {kind === "run" ? "01 / CAPTION" : "CAPTION"}
      </span>
      {liveSince !== null && <LiveClock since={liveSince} />}
    </div>
  );
}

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

type LineEdge = "start" | "end" | "both";

function Word({ word, still, active, fast, template, edge, waitMs = 0 }: { word: RenderWord; still: boolean; active: boolean; fast: boolean; template: CaptionTemplate; edge?: LineEdge; waitMs?: number }) {
  const t = still ? INSTANT : fast ? FAST : SPRING;
  // How long the word stays hidden before its entry plays (kaca: until the plate has reached its new size). Kept
  // from the first render: the entry starts once, and a later, shorter wait must not move it.
  const [wait] = useState(() => Math.round(waitMs));
  const cf = word.crossfadeFrom;
  const style: Vars = {
    "--ok-opacity": word.opacity,
    "--ok-scale": word.scale,
    "--ok-old-opacity": cf ? word.opacity * (1 - cf.progress) : 0,
    // Crossfade progress, so a template can blur the old text out and the new text in on the same clock.
    "--ok-cf": cf ? cf.progress : 1,
  };
  const newStyle: Vars = cf ? { ...style, "--ok-opacity": word.opacity * cf.progress } : style;
  const shown = displayText(template, word.text);
  const glyphStyle: Vars = { ...newStyle, "--ok-n": [...shown].length, ...(wait > 0 ? { "--ok-wait": `${wait}ms` } : {}) };
  return (
    <motion.span
      className="ok-word"
      data-id={word.id}
      data-phase={word.phase}
      data-active={active || undefined}
      data-role={template.wordRoles ? wordRole(template, word.text) : undefined}
      data-swap={cf ? true : undefined}
      data-edge={edge}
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
 * Which words open and close their line, for templates that draw a ribbon behind each line (bersih). Lines are the
 * words that share a y; leaving words are left out so the ribbon follows the words that stay.
 */
export function lineEdges(words: RenderWord[]): Map<string, LineEdge> {
  const lines = new Map<number, RenderWord[]>();
  for (const w of words) {
    if (w.phase === "exiting") continue;
    const y = Math.round(w.y);
    lines.set(y, [...(lines.get(y) ?? []), w]);
  }
  const edges = new Map<string, LineEdge>();
  for (const line of lines.values()) {
    const sorted = [...line].sort((a, b) => a.x - b.x);
    const first = sorted[0]!;
    const last = sorted[sorted.length - 1]!;
    edges.set(first.id, first === last ? "both" : "start");
    if (first !== last) edges.set(last.id, "end");
  }
  return edges;
}

/**
 * Draws one frame. Style "card": a dark rounded card (DESIGN.md, caption template). Every other style is a
 * template from src/renderer/templates.ts drawn by caption.css: pages of words, an optional plate behind them,
 * and the newest word highlighted when the template says so. Positions spring towards the
 * engine's layout; opacity and scale come straight from the frame. The card fades out when no word is left.
 */
export function CaptionView({ frame, config, liveSince = null }: { frame: RenderFrame; config: RenderConfig; liveSince?: number | null }) {
  const reduce = useReducedMotion() ?? false;
  const template = templateOf(config.style);
  const active = activeWordId(frame.words, config.style);
  const stage: Vars = {
    width: config.max_width_px,
    height: config.max_height_px,
    fontSize: config.font_size_px,
    lineHeight: config.line_height,
    fontWeight: captionFontWeight(config.style),
    fontStyle: template.italic ? "italic" : undefined,
    letterSpacing: template.trackingEm ? `${template.trackingEm}em` : undefined,
    fontFamily: `${config.font_family}, var(--caption-font)`,
    // One line in px, so words set at another size (kaca's fillers and key words) keep the same line box.
    "--ok-line": `${config.font_size_px * config.line_height}px`,
  };
  const box = template.plate ? frame.box : null;
  const plate: CSSProperties | undefined = box ? { left: box.x, top: box.y, width: box.width, height: box.height } : undefined;
  // The chrome only moves (layout="position"), so its labels never stretch while the plate resizes.
  const chrome: CSSProperties | undefined = box && template.chrome ? { left: box.x, top: box.y, width: box.width } : undefined;
  // A new page gets a new inner plate, so its entry animation plays once per page.
  const pageKey = frame.words[0]?.id ?? "";
  const edges = template.ribbon ? lineEdges(frame.words) : null;
  // The page on screen for the plate: its first word that is not leaving, so the plate knows of a new page as soon
  // as the old words start to blur out.
  const livePage = frame.words.find((w) => w.phase !== "exiting")?.id ?? "";
  const jelly = useJellyShape({ box: template.glass === "jelly" ? (box ?? null) : null, pageKey: livePage, em: config.font_size_px, reduce, pageExitMs: template.pageExitMs });
  // Words that appear now wait until the plate has reached its new size (kaca), so the width comes first, then the text.
  const waitMs = template.glass === "jelly" && jelly ? Math.max(0, jelly.revealAt - performance.now()) : 0;
  return (
    <div className="ok-card" data-style={config.style} data-empty={frame.words.length === 0}>
      <div className="ok-stage" data-testid="caption-stage" style={stage} aria-live="off">
        <motion.div className="ok-scroll" initial={{ y: -frame.scrollY }} animate={{ y: -frame.scrollY }} transition={reduce ? INSTANT : SPRING}>
          {template.glass === "jelly" && <JellyPlate shape={jelly} empty={!box} em={config.font_size_px} reduce={reduce} />}
          {plate && template.glass !== "jelly" && (
            <motion.div className="ok-plate" layout style={plate} transition={reduce ? INSTANT : FAST} aria-hidden="true">
              <div key={pageKey} className="ok-plate-in" />
            </motion.div>
          )}
          {chrome && template.chrome && (
            <motion.div className="ok-chrome" layout="position" style={chrome} transition={reduce ? INSTANT : FAST} aria-hidden="true">
              <Chrome kind={template.chrome} liveSince={liveSince} />
            </motion.div>
          )}
          {frame.words.map((w) => (
            <Word key={w.id} word={w} still={reduce} active={w.id === active} fast={template.layout !== "scroll"} template={template} edge={edges?.get(w.id)} waitMs={waitMs} />
          ))}
        </motion.div>
      </div>
    </div>
  );
}
