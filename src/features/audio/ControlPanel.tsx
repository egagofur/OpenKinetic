import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/select";
import { StatusPill, type PillTone } from "@/components/ui/status-pill";
import type { SessionStatus } from "@/stores/sessionStore";
import { tauriSessionApi, type AppInfo, type SessionApi, type StartOptions } from "./sessionApi";
import { useSession } from "./useSession";

const SOURCES = [
  { value: "mic", label: "Mikrofon" },
  { value: "system", label: "Audio sistem" },
];
const ENGINES = [
  { value: "whisper", label: "Whisper.cpp" },
  { value: "sherpa", label: "Sherpa-ONNX" },
];

const STATUS: Record<SessionStatus, { label: string; tone: PillTone }> = {
  idle: { label: "Siap", tone: "neutral" },
  starting: { label: "Memulai", tone: "neutral" },
  running: { label: "Berjalan", tone: "active" },
  stopping: { label: "Berhenti", tone: "neutral" },
  failed: { label: "Gagal", tone: "danger" },
};

export function ControlPanel({ api = tauriSessionApi }: { api?: SessionApi }) {
  const { state, start, stop } = useSession(api);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [source, setSource] = useState<StartOptions["source"]>("mic");
  const [engine, setEngine] = useState<StartOptions["engine"]>("whisper");

  useEffect(() => {
    let live = true;
    api
      .appInfo()
      .then((i) => {
        if (!live) return;
        setInfo(i);
        setSource(i.source);
        setEngine(i.engine);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [api]);

  const busy = state.status === "starting" || state.status === "stopping";
  const running = state.status === "running";
  const pill = STATUS[state.status];
  const obsUrl = info ? `http://127.0.0.1:${info.port}/` : null;

  return (
    <main className="flex flex-col gap-4 p-4">
      <header className="flex items-center justify-between">
        <h1 className="text-lg font-semibold">OpenKinetic</h1>
        <StatusPill tone={pill.tone}>{pill.label}</StatusPill>
      </header>

      <Select label="Sumber suara" value={source} options={SOURCES} disabled={running || busy} onChange={(e) => setSource(e.target.value as StartOptions["source"])} />
      <Select label="Mesin pengenal ucapan" value={engine} options={ENGINES} disabled={running || busy} onChange={(e) => setEngine(e.target.value as StartOptions["engine"])} />

      {running ? (
        <Button variant="secondary" onClick={() => void stop()} disabled={busy}>
          Berhenti
        </Button>
      ) : (
        <Button variant="primary" onClick={() => void start({ source, engine })} disabled={busy}>
          Mulai
        </Button>
      )}

      {state.error && (
        <section role="alert" className="flex flex-col gap-1 rounded-md border border-destructive p-3 text-sm">
          <p className="font-medium">
            {state.error.component}: {state.error.message}
          </p>
          <p className="text-muted-foreground">{state.error.hint}</p>
        </section>
      )}

      {state.notices.length > 0 && (
        <ul className="flex flex-col gap-1 text-sm text-muted-foreground" aria-label="Catatan">
          {state.notices.map((n, i) => (
            <li key={`${n.code}-${i}`}>
              {n.component}: {n.message} {n.hint}
            </li>
          ))}
        </ul>
      )}

      {obsUrl && (
        <p className="text-sm text-muted-foreground">
          Untuk OBS, tambahkan Browser Source dengan alamat <code className="font-mono text-foreground">{obsUrl}</code>
        </p>
      )}
    </main>
  );
}
