import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";
import { createSessionStore, type SessionState } from "@/stores/sessionStore";
import { toErrorPayload, type SessionApi, type StartOptions } from "./sessionApi";

export interface UseSession {
  state: SessionState;
  start(options: StartOptions): Promise<void>;
  stop(): Promise<void>;
}

/** Session state for the panel. It follows the event stream too, so a device that disappears is noticed. */
export function useSession(api: SessionApi): UseSession {
  const store = useMemo(() => createSessionStore(), []);
  const state = useSyncExternalStore(store.subscribe, store.getState, store.getState);

  useEffect(() => api.events.subscribe((envelope) => store.dispatch({ type: "envelope", envelope })), [api, store]);

  const start = useCallback(
    async (options: StartOptions) => {
      store.dispatch({ type: "startRequested" });
      try {
        const sessionId = await api.start(options);
        store.dispatch({ type: "started", sessionId });
      } catch (e) {
        store.dispatch({ type: "startFailed", error: toErrorPayload(e) });
      }
    },
    [api, store],
  );

  const stop = useCallback(async () => {
    store.dispatch({ type: "stopRequested" });
    try {
      await api.stop();
    } finally {
      store.dispatch({ type: "stopped" });
    }
  }, [api, store]);

  return { state, start, stop };
}
