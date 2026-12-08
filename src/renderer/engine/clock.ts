import type { Clock } from "./types";

/** The only place the engine's timeline touches real time; views create it, the engine never does. */
export function performanceClock(): Clock {
  return { now: () => performance.now() };
}

/** A clock the caller moves by hand. */
export class ManualClock implements Clock {
  private t: number;
  constructor(start = 0) {
    this.t = start;
  }
  now(): number {
    return this.t;
  }
  advance(ms: number): void {
    this.t += ms;
  }
  set(ms: number): void {
    this.t = ms;
  }
}
