import { invoke } from "@tauri-apps/api/core";
import { TauriChannelSource } from "@/renderer/sources/TauriChannelSource";
import type { SubtitleSource } from "@/renderer/sources/types";
import type { ErrorPayload } from "@/types/subtitle-event";

export interface StartOptions {
  source: "mic" | "system";
  engine: "whisper" | "sherpa";
}

export interface AppInfo {
  port: number;
  overlay: boolean;
  source: "mic" | "system";
  engine: "whisper" | "sherpa";
}

/** Everything the control panel needs from the backend. Faked in tests. */
export interface SessionApi {
  start(options: StartOptions): Promise<string>;
  stop(): Promise<void>;
  appInfo(): Promise<AppInfo>;
  events: SubtitleSource;
}

export const tauriSessionApi: SessionApi = {
  start: (options) => invoke<string>("start_session", { options }),
  stop: () => invoke<void>("stop_session"),
  appInfo: () => invoke<AppInfo>("app_info"),
  events: new TauriChannelSource(),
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
