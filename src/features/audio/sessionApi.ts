import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { TauriChannelSource } from "@/renderer/sources/TauriChannelSource";
import type { SubtitleSource } from "@/renderer/sources/types";
import type { ErrorPayload } from "@/types/subtitle-event";

export interface StartOptions {
  source: "mic" | "system";
  engine: "whisper" | "webspeech";
  /** Input device name. Empty or absent means the system default. */
  mic?: string;
  /** Caption template id from src/renderer/templates.ts. "pop" (orange pill on the newest word) is the default. */
  style?: string;
  /** Caption template for OBS Browser Sources: an AEL template ("ael-run" by default) or "same" for the overlay's. */
  obsStyle?: string;
  /** Keep the overlay window out of screen captures so OBS does not record it twice. Absent means true. */
  hideOverlayFromCapture?: boolean;
}

export interface DeviceInfo {
  name: string;
  is_default: boolean;
}

/** Input level in dBFS, about ten times a second while a session runs. Numbers only. */
export interface LevelSource {
  subscribe(on: (dbfs: number) => void): () => void;
}

export interface AppInfo {
  port: number;
  overlay: boolean;
  source: "mic" | "system";
  /** "webspeech" unless --engine or config.json chose Whisper. */
  engine: "whisper" | "webspeech";
  mic: string | null;
  config_error: ErrorPayload | null;
}

/** Everything the control panel needs from the backend. Faked in tests. */
/** Overlay window settings; each applies at once to an open overlay and to the next session. */
export interface OverlayOptions {
  /** One of nine spots, "top-left" through "bottom-right". */
  position?: string;
  /** Above every window, full-screen apps included. */
  topmost?: boolean;
  hideFromCapture?: boolean;
}

export interface SessionApi {
  start(options: StartOptions): Promise<string>;
  stop(): Promise<void>;
  /** Changes the caption style of the running session. Resolves false when no session runs. */
  setStyle(style: string): Promise<boolean>;
  setOverlay(options: OverlayOptions): Promise<void>;
  appInfo(): Promise<AppInfo>;
  listMics(): Promise<DeviceInfo[]>;
  /** Page Chrome must load during a Web Speech session. */
  webspeechUrl(): Promise<string | null>;
  openWebspeech(): Promise<void>;
  events: SubtitleSource;
  levels: LevelSource;
}

export const tauriSessionApi: SessionApi = {
  start: (options) => invoke<string>("start_session", { options }),
  stop: () => invoke<void>("stop_session"),
  setStyle: (style) => invoke<boolean>("set_style", { style }),
  setOverlay: (options) => invoke<void>("set_overlay_options", { options }),
  appInfo: () => invoke<AppInfo>("app_info"),
  listMics: () => invoke<DeviceInfo[]>("list_input_devices"),
  webspeechUrl: () => invoke<string | null>("webspeech_url"),
  openWebspeech: () => invoke<void>("open_webspeech_page"),
  events: new TauriChannelSource(),
  levels: {
    subscribe(on) {
      let live = true;
      let unlisten: (() => void) | null = null;
      listen<number>("audio-level", (e) => live && on(e.payload))
        .then((fn) => (live ? (unlisten = fn) : fn()))
        .catch(() => {});
      return () => {
        live = false;
        unlisten?.();
      };
    },
  },
};

/** The backend rejects with an `ErrorPayload`. Anything else becomes a generic, fixable error. */
export function toErrorPayload(e: unknown): ErrorPayload {
  if (typeof e === "object" && e !== null) {
    const o = e as Partial<ErrorPayload>;
    if (typeof o.component === "string" && typeof o.code === "string" && typeof o.message === "string") {
      return { component: o.component, code: o.code, message: o.message, hint: o.hint ?? "", fatal: o.fatal ?? true };
    }
  }
  return {
    component: "app",
    code: "Unknown",
    message: typeof e === "string" ? e : "Terjadi kesalahan yang tidak dikenal.",
    hint: "Coba mulai lagi. Jika berulang, jalankan aplikasi dari terminal dan baca keluarannya.",
    fatal: true,
  };
}
