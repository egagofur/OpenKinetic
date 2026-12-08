import type { ErrorPayload, SubtitleEnvelope } from "@/types/subtitle-event";

export type SessionStatus = "idle" | "starting" | "running" | "stopping" | "failed";

export interface SessionState {
  status: SessionStatus;
  sessionId: string | null;
  /** The error that ended, or prevented, the session (fatal). */
  error: ErrorPayload | null;
  /** Non-fatal problems seen while running. Newest last, at most `MAX_NOTICES`. */
  notices: ErrorPayload[];
}

export type SessionAction =
  | { type: "startRequested" }
  | { type: "started"; sessionId: string }
  | { type: "startFailed"; error: ErrorPayload }
  | { type: "stopRequested" }
  | { type: "stopped" }
  | { type: "envelope"; envelope: SubtitleEnvelope };

const MAX_NOTICES = 5;

export const initialSession: SessionState = { status: "idle", sessionId: null, error: null, notices: [] };

export function reduce(state: SessionState, action: SessionAction): SessionState {
  switch (action.type) {
    case "startRequested":
      // Requirement 14.3: a new session begins with no trace of the previous one.
      return state.status === "idle" || state.status === "failed" ? { ...initialSession, status: "starting" } : state;
    case "started":
      return state.status === "starting" || state.status === "running" ? { ...state, status: "running", sessionId: action.sessionId } : state;
    case "startFailed":
      return { ...initialSession, status: "failed", error: action.error };
    case "stopRequested":
      return state.status === "running" || state.status === "starting" ? { ...state, status: "stopping" } : state;
    case "stopped":
      // Stopping on purpose clears everything. A failed session keeps its error so the user can read it.
      return state.status === "failed" ? state : initialSession;
    case "envelope": {
      const env = action.envelope;
      switch (env.type) {
        case "session_started":
          return state.status === "stopping" ? state : { ...initialSession, status: "running", sessionId: env.session_id };
        case "error":
          if (env.fatal) return { ...state, status: "failed", error: pickError(env) };
          return { ...state, notices: [...state.notices, pickError(env)].slice(-MAX_NOTICES) };
        case "session_stopped":
          return env.reason === "error" || state.status === "failed" ? state : initialSession;
        default:
          return state;
      }
    }
  }
}

function pickError(e: ErrorPayload): ErrorPayload {
  return { component: e.component, code: e.code, message: e.message, hint: e.hint, fatal: e.fatal };
}

export interface SessionStore {
  getState(): SessionState;
  subscribe(listener: () => void): () => void;
  dispatch(action: SessionAction): void;
}

export function createSessionStore(): SessionStore {
  let state = initialSession;
  const listeners = new Set<() => void>();
  return {
    getState: () => state,
    subscribe(l) {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    dispatch(action) {
      const next = reduce(state, action);
      if (next === state) return;
      state = next;
      listeners.forEach((l) => l());
    },
  };
}
