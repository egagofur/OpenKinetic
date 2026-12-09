/**
 * Runs Chrome's Web Speech API and forwards every interim and final result to OpenKinetic (Requirement 18).
 * Pure logic: the recognizer, socket and timers are injected so tests drive it without a browser.
 */

export interface ResultLike {
  readonly isFinal: boolean;
  readonly 0: { readonly transcript: string } | undefined;
}

export interface ResultEventLike {
  readonly resultIndex: number;
  readonly results: { readonly length: number; readonly [i: number]: ResultLike };
}

export interface RecognitionLike {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  maxAlternatives: number;
  onresult: ((e: ResultEventLike) => void) | null;
  onerror: ((e: { error: string }) => void) | null;
  onend: (() => void) | null;
  onstart: (() => void) | null;
  start(): void;
  stop(): void;
  abort(): void;
}

export interface SocketLike {
  readonly readyState: number;
  send(data: string): void;
  close(): void;
  onopen: (() => void) | null;
  onclose: (() => void) | null;
}

export type BridgeState = "connecting" | "listening" | "restarting" | "blocked" | "ended" | "unsupported";

export interface BridgeOptions {
  createRecognition: (() => RecognitionLike) | null;
  createSocket: () => SocketLike;
  lang: string;
  now: () => number;
  setTimer: (cb: () => void, ms: number) => unknown;
  clearTimer: (h: unknown) => void;
  onState: (s: BridgeState) => void;
  /** Latest text, for the page's own preview. Never sent anywhere else. */
  onText?: (text: string) => void;
}

/** Errors after which restarting cannot help: the user must act first. */
const BLOCKING = new Set(["not-allowed", "service-not-allowed", "language-not-supported"]);
const OPEN = 1;

export class WebSpeechBridge {
  private rec: RecognitionLike | null = null;
  private socket: SocketLike | null = null;
  private running = false;
  private blocked = false;
  /** Results of earlier recognizer runs; Chrome restarts its index at 0 after every restart. */
  private base = 0;
  private lastLength = 0;
  private revs = new Map<number, number>();
  private firstSeen = new Map<number, number>();
  /** Interim results of the current run that have no final yet, with their latest text. */
  private open = new Map<number, string>();
  private restartTimer: unknown = null;
  private restartDelay = 250;
  private startedAt = 0;

  constructor(private readonly o: BridgeOptions) {}

  private send(msg: object): void {
    if (this.socket && this.socket.readyState === OPEN) this.socket.send(JSON.stringify(msg));
  }

  start(): void {
    if (!this.o.createRecognition) {
      this.o.onState("unsupported");
      return;
    }
    this.running = true;
    this.blocked = false;
    this.o.onState("connecting");
    const socket = this.o.createSocket();
    this.socket = socket;
    socket.onopen = () => this.listen();
    socket.onclose = () => {
      // The session ended (or the app quit). Stop listening: there is nobody to send results to.
      this.stop();
      this.o.onState("ended");
    };
  }

  private listen(): void {
    if (!this.running || !this.o.createRecognition) return;
    const rec = this.o.createRecognition();
    this.rec = rec;
    rec.lang = this.o.lang;
    rec.continuous = true;
    rec.interimResults = true;
    rec.maxAlternatives = 1;
    rec.onstart = () => {
      this.startedAt = this.o.now();
      this.o.onState("listening");
      this.send({ t: "listening" });
    };
    rec.onresult = (e) => this.onResult(e);
    rec.onerror = (e) => {
      this.send({ t: "error", code: e.error });
      if (BLOCKING.has(e.error)) {
        this.blocked = true;
        this.o.onState("blocked");
      }
    };
    rec.onend = () => {
      // Chrome sometimes ends a run without finalising its last interim result. That text was spoken, so commit it.
      for (const [seg, text] of [...this.open]) this.sendHyp(seg, true, text);
      this.base += this.lastLength;
      this.lastLength = 0;
      if (!this.running || this.blocked) return;
      // Chrome ends recognition after silence or about a minute; start it again so captions keep flowing.
      // A run that lasted a while was healthy, so the retry delay resets; quick failures back off.
      if (this.o.now() - this.startedAt > 5000) this.restartDelay = 250;
      this.o.onState("restarting");
      this.restartTimer = this.o.setTimer(() => {
        this.restartTimer = null;
        this.listen();
      }, this.restartDelay);
      this.restartDelay = Math.min(this.restartDelay * 2, 4000);
    };
    try {
      rec.start();
    } catch {
      rec.onend?.();
    }
  }

  private onResult(e: ResultEventLike): void {
    this.lastLength = Math.max(this.lastLength, e.results.length);
    for (let i = e.resultIndex; i < e.results.length; i++) {
      const r = e.results[i];
      const alt = r?.[0];
      if (!r || !alt) continue;
      const text = alt.transcript.trim();
      if (!r.isFinal && text === "") continue;
      this.sendHyp(this.base + i, r.isFinal, text);
    }
    // Chrome merges interim results: "Hello" + "guys" at 1 and 2 can come back as "Hello guys" at 1 alone.
    // Result 2 then never gets a final, and its words would stay on screen next to the merged copy.
    // An empty final removes them.
    for (const seg of [...this.open.keys()]) {
      if (seg - this.base >= e.results.length) this.sendHyp(seg, true, "");
    }
  }

  private sendHyp(seg: number, final: boolean, text: string): void {
    const rev = (this.revs.get(seg) ?? 0) + 1;
    this.revs.set(seg, rev);
    const first = this.firstSeen.get(seg) ?? this.o.now();
    this.firstSeen.set(seg, first);
    this.send({ t: "hyp", seg, rev, final, text, dur_ms: Math.max(0, Math.round(this.o.now() - first)) });
    if (text) this.o.onText?.(text);
    if (final) {
      this.revs.delete(seg);
      this.firstSeen.delete(seg);
      this.open.delete(seg);
    } else {
      this.open.set(seg, text);
    }
  }

  /** Lets the user retry after fixing a permission. */
  retry(): void {
    this.blocked = false;
    if (this.running) this.listen();
  }

  stop(): void {
    this.running = false;
    if (this.restartTimer !== null) this.o.clearTimer(this.restartTimer);
    this.restartTimer = null;
    const rec = this.rec;
    this.rec = null;
    rec?.abort();
    const s = this.socket;
    this.socket = null;
    if (s) {
      s.onclose = null;
      s.close();
    }
  }
}

/** Chrome exposes the API with a prefix. Brave and Firefox either lack it or block the Google service. */
export function recognitionFactory(w: Window): (() => RecognitionLike) | null {
  const Ctor = (w as unknown as { SpeechRecognition?: new () => RecognitionLike; webkitSpeechRecognition?: new () => RecognitionLike }).SpeechRecognition ??
    (w as unknown as { webkitSpeechRecognition?: new () => RecognitionLike }).webkitSpeechRecognition;
  return Ctor ? () => new Ctor() : null;
}
