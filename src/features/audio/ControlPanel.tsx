import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { LevelMeter } from "@/components/ui/level-meter";
import { Select } from "@/components/ui/select";
import { StatusPill, type PillTone } from "@/components/ui/status-pill";
import type { SessionStatus } from "@/stores/sessionStore";
import { tauriSessionApi, type AppInfo, type DeviceInfo, type SessionApi, type StartOptions } from "./sessionApi";
import { useLevel } from "./useLevel";
import { useSession } from "./useSession";

const SOURCES = [
  { value: "mic", label: "Mikrofon" },
  { value: "system", label: "Audio sistem" },
];
const ENGINES = [
  { value: "whisper", label: "Whisper.cpp" },
  { value: "sherpa", label: "Sherpa-ONNX" },
];

/** Speech sits around -40 dBFS on a healthy microphone; below this the signal is probably not reaching us. */
const QUIET_DBFS = -60;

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
  const [mics, setMics] = useState<DeviceInfo[]>([]);
  const [mic, setMic] = useState("");

  useEffect(() => {
    let live = true;
    api
      .appInfo()
      .then((i) => {
        if (!live) return;
        setInfo(i);
        setSource(i.source);
        setEngine(i.engine);
        setMic(i.mic ?? "");
      })
      .catch(() => {});
    api
      .listMics()
      .then((d) => live && setMics(d))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [api]);

  const busy = state.status === "starting" || state.status === "stopping";
  const running = state.status === "running";
  const pill = STATUS[state.status];
  const level = useLevel(api.levels, running);
  const quiet = level !== null && level < QUIET_DBFS;
  const micOptions = [{ value: "", label: "Default sistem" }, ...mics.map((d) => ({ value: d.name, label: d.is_default ? `${d.name} (default)` : d.name }))];
  const obsUrl = info ? `http://127.0.0.1:${info.port}/` : null;

  return (
    <main className="flex flex-col gap-4 p-4">
      <header className="flex items-center justify-between">
        <h1 className="text-lg font-semibold">OpenKinetic</h1>
        <StatusPill tone={pill.tone}>{pill.label}</StatusPill>
      </header>

      <Select label="Sumber suara" value={source} options={SOURCES} disabled={running || busy} onChange={(e) => setSource(e.target.value as StartOptions["source"])} />
      {source === "mic" && (
        <Select label="Mikrofon" value={mic} options={micOptions} disabled={running || busy} onChange={(e) => setMic(e.target.value)} />
      )}
      <Select label="Mesin pengenal ucapan" value={engine} options={ENGINES} disabled={running || busy} onChange={(e) => setEngine(e.target.value as StartOptions["engine"])} />

      {running ? (
        <Button variant="secondary" onClick={() => void stop()} disabled={busy}>
          Berhenti
        </Button>
      ) : (
        <Button variant="primary" onClick={() => void start({ source, engine, mic: source === "mic" ? mic : "" })} disabled={busy}>
          Mulai
        </Button>
      )}

      {running && level !== null && (
        <div className="flex flex-col gap-1">
          <LevelMeter dbfs={level} label="Level suara masuk" />
          {quiet && <p className="text-sm text-muted-foreground">Sinyal sangat pelan. Periksa mikrofon yang dipilih, tombol mute, atau gain.</p>}
        </div>
      )}

      {info?.config_error && (
        <p role="note" className="text-sm text-muted-foreground">
          {info.config_error.message} {info.config_error.hint}
        </p>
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
