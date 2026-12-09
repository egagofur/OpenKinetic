import { useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { StatusPill, type PillTone } from "@/components/ui/status-pill";
import { recognitionFactory, WebSpeechBridge, type BridgeState, type SocketLike } from "./bridge";

const STATES: Record<BridgeState, { label: string; tone: PillTone; help: string }> = {
  connecting: { label: "Menghubungkan", tone: "neutral", help: "Menghubungkan ke OpenKinetic." },
  listening: { label: "Mendengarkan", tone: "active", help: "Bicara seperti biasa. Caption muncul di overlay dan OBS." },
  restarting: { label: "Menyambung ulang", tone: "neutral", help: "Chrome memulai ulang pengenal suara. Ini normal setelah hening." },
  blocked: {
    label: "Mikrofon diblokir",
    tone: "danger",
    help: "Klik ikon di kiri alamat, izinkan Microphone untuk situs ini, lalu klik Coba lagi.",
  },
  ended: { label: "Sesi berhenti", tone: "neutral", help: "Sesi di OpenKinetic sudah berhenti. Tab ini boleh ditutup." },
  unsupported: {
    label: "Tidak didukung",
    tone: "danger",
    help: "Browser ini tidak punya pengenal suara. Buka alamat ini di Google Chrome.",
  },
};

export interface SpeechPageProps {
  token: string;
  lang: string;
  /** Test seams. */
  createSocket?: (url: string) => SocketLike;
  win?: Window;
}

/** The page Chrome opens for Web Speech sessions. It shows only status; the captions appear in the overlay. */
export function SpeechPage({ token, lang, createSocket, win = window }: SpeechPageProps) {
  const [state, setState] = useState<BridgeState>("connecting");
  const [text, setText] = useState("");
  const bridge = useMemo(
    () =>
      new WebSpeechBridge({
        createRecognition: recognitionFactory(win),
        createSocket: () => {
          const url = `${win.location.protocol === "https:" ? "wss" : "ws"}://${win.location.host}/ws/speech?token=${encodeURIComponent(token)}`;
          return createSocket ? createSocket(url) : (new WebSocket(url) as unknown as SocketLike);
        },
        lang,
        now: () => win.performance.now(),
        setTimer: (cb, ms) => win.setTimeout(cb, ms),
        clearTimer: (h) => win.clearTimeout(h as number),
        onState: setState,
        onText: setText,
      }),
    [token, lang, createSocket, win],
  );

  useEffect(() => {
    bridge.start();
    return () => bridge.stop();
  }, [bridge]);

  const s = STATES[state];
  return (
    <main className="mx-auto flex max-w-xl flex-col gap-4 p-6">
      <header className="flex items-center justify-between">
        <h1 className="text-lg font-semibold">OpenKinetic: pengenal suara Chrome</h1>
        <StatusPill tone={s.tone}>{s.label}</StatusPill>
      </header>
      <p className="text-sm">{s.help}</p>
      {state === "blocked" && (
        <div>
          <Button variant="primary" onClick={() => bridge.retry()}>
            Coba lagi
          </Button>
        </div>
      )}
      <p className="text-sm text-muted-foreground">
        Biarkan tab ini terbuka selama sesi. Chrome mengirim suara ke layanan Google untuk dikenali, jadi mode ini butuh internet. Bahasa: {lang}.
      </p>
      {text && (
        <p className="rounded-md border border-border p-3 text-sm" aria-label="Teks terakhir">
          {text}
        </p>
      )}
    </main>
  );
}
