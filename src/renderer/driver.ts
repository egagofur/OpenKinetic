import type { AnimationEngine } from "./engine/engine";
import type { RenderFrame } from "./engine/types";

export interface Scheduler {
  requestFrame(cb: () => void): number;
  cancelFrame(handle: number): void;
  setTimer(cb: () => void, ms: number): number;
  clearTimer(handle: number): void;
}

export const browserScheduler: Scheduler = {
  requestFrame: (cb) => requestAnimationFrame(() => cb()),
  cancelFrame: (h) => cancelAnimationFrame(h),
  setTimer: (cb, ms) => window.setTimeout(cb, ms),
  clearTimer: (h) => window.clearTimeout(h),
};

/**
 * Ticks the engine only while something moves (Requirement 10.6). When the engine reports
 * `nextWakeMs === null` the driver stops and costs nothing until `wake()` is called by the next event.
 */
export class AnimationDriver {
  private handle: { kind: "frame" | "timer"; id: number } | null = null;
  private stopped = false;

  constructor(
    private readonly engine: AnimationEngine,
    private readonly onFrame: (frame: RenderFrame) => void,
    private readonly scheduler: Scheduler,
  ) {}

  /** Runs a tick now and schedules the next one if needed. Call after every event. */
  wake(): void {
    if (this.stopped) return;
    this.cancel();
    const { frame, nextWakeMs } = this.engine.tick();
    this.onFrame(frame);
    if (nextWakeMs === null) return;
    // 16 ms or less means "a frame is due": let the display pace it.
    this.handle =
      nextWakeMs <= 16
        ? { kind: "frame", id: this.scheduler.requestFrame(() => this.wake()) }
        : { kind: "timer", id: this.scheduler.setTimer(() => this.wake(), nextWakeMs) };
  }

  get idle(): boolean {
    return this.handle === null;
  }

  private cancel(): void {
    if (!this.handle) return;
    if (this.handle.kind === "frame") this.scheduler.cancelFrame(this.handle.id);
    else this.scheduler.clearTimer(this.handle.id);
    this.handle = null;
  }

  stop(): void {
    this.stopped = true;
    this.cancel();
  }
}
