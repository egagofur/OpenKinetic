import { useEffect, useMemo, useState } from "react";
import preset from "../../../presets/default.json";
import { performanceClock } from "@/renderer/engine/clock";
import { AnimationEngine } from "@/renderer/engine/engine";
import { canvasMeasurer } from "@/renderer/measure";
import type { SubtitleSource } from "@/renderer/sources/types";
import { CaptionView } from "@/renderer/view/CaptionView";
import { useAnimationLoop } from "@/hooks/useAnimationLoop";
import { isSupportedEnvelope, type RenderConfig } from "@/types/subtitle-event";
import { parsePreset } from "@/features/presets/presetSchema";
import { captionFont, roleFont } from "@/renderer/engine/font";
import { templateOf } from "@/renderer/templates";

const prefersReducedMotion = (): boolean =>
  typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * Connects a source to one AnimationEngine and draws it. Shared by the overlay window and the OBS page.
 * `target` "obs" draws the session's OBS look (`obs_config`) when the panel chose one, else the overlay's.
 */
export function CaptionStage({ source, onError, target = "overlay" }: { source: SubtitleSource; onError?: (message: string) => void; target?: "overlay" | "obs" }) {
  const [config, setConfig] = useState<RenderConfig>(() => parsePreset(preset));
  /** performance.now() at which the session started, for the live timer; null between sessions. */
  const [liveSince, setLiveSince] = useState<number | null>(null);
  const measurer = useMemo(() => canvasMeasurer(), []);
  const engine = useMemo(
    () => new AnimationEngine({ clock: performanceClock(), measurer, config, reducedMotion: prefersReducedMotion() }),
    // One engine for the lifetime of the stage; a new session reconfigures it instead of replacing it.
    [],
  );
  const { frame, wake } = useAnimationLoop(engine);

  // A web font (DM Mono for the AEL templates, Plus Jakarta Sans for kaca) may still be loading when the first words are measured. Once it
  // is in, measure again so wraps match the drawn glyphs.
  useEffect(() => {
    const fonts = typeof document !== "undefined" ? document.fonts : undefined;
    if (!fonts?.load) return;
    let live = true;
    // The AEL header uses the 500 weight; load it too so the header does not wait blank on its first frame.
    const loads = [fonts.load(captionFont(config.style, config.font_size_px, config.font_family))];
    if (templateOf(config.style).chrome) loads.push(fonts.load(`500 ${config.font_size_px}px ${config.font_family}`));
    // Kaca sets its small connecting words in another weight and slant.
    if (templateOf(config.style).wordRoles) loads.push(fonts.load(roleFont(config.style, "filler", config.font_size_px, config.font_family)));
    Promise.all(loads)
      .then(() => {
        if (!live) return;
        measurer.clear();
        engine.remeasure();
        wake();
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [config, measurer, engine, wake]);

  // The reduced-motion setting can change while the overlay is open; the engine follows it (the CSS does by itself).
  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const query = window.matchMedia("(prefers-reduced-motion: reduce)");
    const follow = () => {
      engine.setReducedMotion(query.matches);
      wake();
    };
    query.addEventListener?.("change", follow);
    return () => query.removeEventListener?.("change", follow);
  }, [engine, wake]);

  useEffect(() => {
    const stop = source.subscribe((env) => {
      if (!isSupportedEnvelope(env)) {
        onError?.("versi skema tidak didukung");
        return;
      }
      switch (env.type) {
        case "session_started": {
          const look = target === "obs" && env.obs_config ? env.obs_config : env.config;
          engine.configure(look);
          setConfig(look);
          setLiveSince(performance.now() - env.t_ms);
          break;
        }
        case "style_changed": {
          // The panel picked another style mid-session: same words, new look.
          const look = target === "obs" && env.obs_config ? env.obs_config : env.config;
          engine.restyle(look);
          setConfig(look);
          break;
        }
        case "snapshot":
          engine.applySnapshot(env.words);
          // A client that joins mid-session gets the original session_started (t 0); the snapshot says how
          // long the session has really been running.
          setLiveSince(performance.now() - env.t_ms);
          break;
        case "word":
          engine.apply(env);
          break;
        case "session_stopped":
          // Requirement 11.4: the text disappears with the session.
          engine.reset();
          setLiveSince(null);
          break;
        default:
          return; // errors and unknown types are not for the caption (protocol rule 3)
      }
      wake();
    });
    return stop;
  }, [source, engine, wake, onError, target]);

  return <CaptionView frame={frame} config={config} liveSince={liveSince} />;
}
