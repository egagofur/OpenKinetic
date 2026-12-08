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

const prefersReducedMotion = (): boolean =>
  typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Connects a source to one AnimationEngine and draws it. Shared by the overlay window and the OBS page. */
export function CaptionStage({ source, onError }: { source: SubtitleSource; onError?: (message: string) => void }) {
  const [config, setConfig] = useState<RenderConfig>(() => parsePreset(preset));
  const engine = useMemo(
    () => new AnimationEngine({ clock: performanceClock(), measurer: canvasMeasurer(), config, reducedMotion: prefersReducedMotion() }),
    // One engine for the lifetime of the stage; a new session reconfigures it instead of replacing it.
    [],
  );
  const { frame, wake } = useAnimationLoop(engine);

  useEffect(() => {
    const stop = source.subscribe((env) => {
      if (!isSupportedEnvelope(env)) {
        onError?.("versi skema tidak didukung");
        return;
      }
      switch (env.type) {
        case "session_started":
          engine.configure(env.config);
          setConfig(env.config);
          break;
        case "snapshot":
          engine.applySnapshot(env.words);
          break;
        case "word":
          engine.apply(env);
          break;
        case "session_stopped":
          // Requirement 11.4: the text disappears with the session.
          engine.reset();
          break;
        default:
          return; // errors and unknown types are not for the caption (protocol rule 3)
      }
      wake();
    });
    return stop;
  }, [source, engine, wake, onError]);

  return <CaptionView frame={frame} config={config} />;
}
