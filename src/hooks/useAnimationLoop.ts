import { useCallback, useEffect, useRef, useState } from "react";
import { AnimationDriver, browserScheduler } from "@/renderer/driver";
import type { AnimationEngine } from "@/renderer/engine/engine";
import type { RenderFrame } from "@/renderer/engine/types";

/**
 * Ticks `engine` while it animates and returns the latest frame. Call `wake` after feeding the engine an event.
 * The loop sleeps when nothing moves, so an idle caption costs no frames.
 */
export function useAnimationLoop(engine: AnimationEngine): { frame: RenderFrame; wake: () => void } {
  const [frame, setFrame] = useState<RenderFrame>(() => engine.tick().frame);
  const driver = useRef<AnimationDriver | null>(null);

  useEffect(() => {
    const d = new AnimationDriver(engine, setFrame, browserScheduler);
    driver.current = d;
    d.wake();
    return () => {
      d.stop();
      driver.current = null;
    };
  }, [engine]);

  const wake = useCallback(() => driver.current?.wake(), []);
  return { frame, wake };
}
