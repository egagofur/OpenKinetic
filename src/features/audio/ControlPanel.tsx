import { AppWindow, AudioLines, Globe, Info, MonitorPlay, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { IconTile } from "@/components/ui/icon-tile";
import { LevelMeter } from "@/components/ui/level-meter";
import { Logo } from "@/components/ui/logo";
import { PositionPicker } from "@/components/ui/position-picker";
import { StatusPill, type PillTone } from "@/components/ui/status-pill";
import { TokenPill } from "@/components/ui/token-pill";
import { GROUP_LABELS, TEMPLATES } from "@/renderer/templates";
import type { SessionStatus } from "@/stores/sessionStore";
import { tauriSessionApi, type AppInfo, type DeviceInfo, type SessionApi, type StartOptions } from "./sessionApi";
import { useLevel } from "./useLevel";
import { useSession } from "./useSession";

const SOURCES = [
  { value: "mic", label: "Mikrofon" },
  { value: "system", label: "Audio sistem" },
];
const ENGINES = [
  { value: "webspeech", label: "Chrome (online)" },
  { value: "whisper", label: "Whisper.cpp (offline)" },
];

/** Overlay styles: every template but the live-stream ones, which belong to OBS. */
const STYLES = TEMPLATES.filter((t) => t.group !== "live").map((t) => ({ value: t.id, label: t.label, group: GROUP_LABELS[t.group] }));
/** OBS Browser Sources show the overlay's own style. */
const OBS_STYLE = "same";
/** Whether the overlay window shows up in screen captures (OBS display capture, Zoom/Meet shares). */
const OVERLAY_CAPTURE = [
  { value: "hide", label: "tidak ikut terekam" },
  { value: "show", label: "ikut terekam" },
];

/** How high the overlay floats: above everything (full-screen apps and presentations too) or above normal windows. */
const OVERLAY_LEVEL = [
  { value: "top", label: "selalu paling atas" },
  { value: "normal", label: "di atas jendela biasa" },
];
/** Nine spots in reading order; the backend knows the same names. */
const POSITIONS = [
  { value: "top-left", label: "Kiri atas" },
  { value: "top", label: "Tengah atas" },
  { value: "top-right", label: "Kanan atas" },
  { value: "left", label: "Kiri tengah" },
  { value: "center", label: "Tengah layar" },
  { value: "right", label: "Kanan tengah" },
  { value: "bottom-left", label: "Kiri bawah" },
  { value: "bottom", label: "Tengah bawah" },
  { value: "bottom-right", label: "Kanan bawah" },
];

/** Panel choices kept between launches. Settings only: never speech. */
const PREFS_KEY = "openkinetic.panel";
interface Prefs {
  style: string;
  overlayCapture: string;
  overlayLevel: string;
  position: string;
}
const DEFAULT_PREFS: Prefs = { style: "pop", overlayCapture: "hide", overlayLevel: "top", position: "bottom" };

function loadPrefs(): Prefs {
  try {
    const raw = JSON.parse(globalThis.localStorage?.getItem(PREFS_KEY) ?? "{}") as Partial<Prefs>;
    const pick = (v: unknown, allowed: { value: string }[], fallback: string) => (typeof v === "string" && allowed.some((o) => o.value === v) ? v : fallback);
    return {
      style: pick(raw.style, STYLES, DEFAULT_PREFS.style),
      overlayCapture: pick(raw.overlayCapture, OVERLAY_CAPTURE, DEFAULT_PREFS.overlayCapture),
      overlayLevel: pick(raw.overlayLevel, OVERLAY_LEVEL, DEFAULT_PREFS.overlayLevel),
      position: pick(raw.position, POSITIONS, DEFAULT_PREFS.position),
    };
  } catch {
    return DEFAULT_PREFS;
  }
}

/** Speech sits around -40 dBFS on a healthy microphone; below this the signal is probably not reaching us. */
const QUIET_DBFS = -60;
const COPIED_MS = 1500;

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
  const [engine, setEngine] = useState<StartOptions["engine"]>("webspeech");
  const [mics, setMics] = useState<DeviceInfo[]>([]);
  const [mic, setMic] = useState("");
  const [prefs] = useState(loadPrefs);
  const [style, setStyle] = useState<string>(prefs.style);
  const [overlayCapture, setOverlayCapture] = useState<string>(prefs.overlayCapture);
  const [overlayLevel, setOverlayLevel] = useState<string>(prefs.overlayLevel);
  const [position, setPosition] = useState<string>(prefs.position);
  const [speechUrl, setSpeechUrl] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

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
      if (copyTimer.current) clearTimeout(copyTimer.current);
    };
  }, [api]);

  const busy = state.status === "starting" || state.status === "stopping";
  const running = state.status === "running";
  const locked = running || busy;
  const pill = STATUS[state.status];
  const level = useLevel(api.levels, running);
  const online = engine === "webspeech";
  const hideOverlayFromCapture = overlayCapture === "hide";

  useEffect(() => {
    if (!running || !online) {
      setSpeechUrl(null);
      return;
    }
    let live = true;
    api
      .webspeechUrl()
      .then((u) => live && setSpeechUrl(u))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [api, running, online]);

  // Overlay settings apply at once, to an open overlay too, and are kept for the next launch.
  useEffect(() => {
    void api.setOverlay({ position, topmost: overlayLevel === "top", hideFromCapture: overlayCapture === "hide" }).catch(() => {});
  }, [api, position, overlayLevel, overlayCapture]);
  useEffect(() => {
    try {
      globalThis.localStorage?.setItem(PREFS_KEY, JSON.stringify({ style, overlayCapture, overlayLevel, position } satisfies Prefs));
    } catch {
      // Private mode or a full disk: the choices just are not remembered.
    }
  }, [style, overlayCapture, overlayLevel, position]);

  // A running session changes style at once; before a session the choice is kept for Mulai.
  const pickStyle = (next: string) => {
    setStyle(next);
    if (running) void api.setStyle(next).catch(() => {});
  };

  const quiet = level !== null && level < QUIET_DBFS;
  const micOptions = [{ value: "", label: "Default sistem" }, ...mics.map((d) => ({ value: d.name, label: d.is_default ? `${d.name} (default)` : d.name }))];
  const obsUrl = info ? `http://127.0.0.1:${info.port}/` : null;

  const copyObs = () => {
    if (!obsUrl) return;
    void navigator.clipboard
      ?.writeText(obsUrl)
      .then(() => {
        setCopied(true);
        if (copyTimer.current) clearTimeout(copyTimer.current);
        copyTimer.current = setTimeout(() => setCopied(false), COPIED_MS);
      })
      .catch(() => {});
  };

  const styleToken = <TokenPill label="Gaya caption" value={style} options={STYLES} disabled={busy} onChange={pickStyle} />;
  const engineToken = <TokenPill label="Mesin pengenal ucapan" value={engine} options={ENGINES} disabled={locked} onChange={(v) => setEngine(v as StartOptions["engine"])} />;

  return (
    <main className="mx-auto flex max-w-xl flex-col gap-4 px-gutter pt-6 pb-gutter">
      <header className="ok-enter flex items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <Logo />
          <div className="flex min-w-0 flex-col">
            <h1 className="text-large">OpenKinetic</h1>
            <p className="text-small text-ink2">Subtitle animasi untuk overlay dan OBS</p>
          </div>
        </div>
        <StatusPill tone={pill.tone}>{pill.label}</StatusPill>
      </header>

      <Card enter={1} className="gap-4">
        <p className="text-action leading-9">
          {online ? (
            <>
              Kenali suara dengan {engineToken}, tampilkan sebagai {styleToken}.
            </>
          ) : (
            <>
              Dengarkan{" "}
              <TokenPill label="Sumber suara" value={source} options={SOURCES} disabled={locked} onChange={(v) => setSource(v as StartOptions["source"])} />
              {source === "mic" && (
                <>
                  {" "}
                  lewat <TokenPill label="Mikrofon" value={mic} options={micOptions} disabled={locked} onChange={setMic} />
                </>
              )}
              , kenali dengan {engineToken}, tampilkan sebagai {styleToken}.
            </>
          )}
        </p>
        {online && (
          <p className="text-small text-ink2">
            Mode online: Google Chrome yang mendengarkan dan mengirim suara ke layanan Google untuk dikenali. Butuh internet, dan mikrofon dipilih di Chrome. Whisper
            bekerja sepenuhnya di perangkat ini.
          </p>
        )}
        {running && <p className="text-small text-ink2">Gaya caption bisa diganti selama sesi berjalan; kata yang sedang tampil ikut berganti.</p>}
        {running ? (
          <Button variant="quiet" onClick={() => void stop()} disabled={busy}>
            Berhenti
          </Button>
        ) : (
          <Button variant="primary" onClick={() => void start(online ? { source: "mic", engine, mic: "", style, obsStyle: OBS_STYLE, hideOverlayFromCapture } : { source, engine, mic: source === "mic" ? mic : "", style, obsStyle: OBS_STYLE, hideOverlayFromCapture })} disabled={busy}>
            Mulai
          </Button>
        )}
      </Card>

      {state.error && (
        <Card enter={2} role="alert" className="flex-row items-start">
          <IconTile icon={TriangleAlert} tint="red" />
          <div className="flex min-w-0 flex-col gap-1">
            <p className="text-label">
              {state.error.component}: {state.error.message}
            </p>
            <p className="text-small text-ink2">{state.error.hint}</p>
          </div>
        </Card>
      )}

      {running && online && (
        <Card enter={2} className="flex-row items-start">
          <IconTile icon={Globe} tint="teal" />
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <p className="text-label">Tab Chrome sudah dibuka</p>
            <p className="text-small text-ink2">Izinkan mikrofon di Chrome jika diminta, lalu biarkan tab itu terbuka.</p>
            {speechUrl && <code className="font-mono text-small break-all text-ink2">{speechUrl}</code>}
            <div>
              <Button variant="quiet" size="sm" onClick={() => void api.openWebspeech().catch(() => {})}>
                Buka di Chrome
              </Button>
            </div>
          </div>
        </Card>
      )}

      {running && level !== null && (
        <Card enter={2} className="flex-row items-start">
          <IconTile icon={AudioLines} tint="pink" />
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <LevelMeter dbfs={level} label="Level suara masuk" />
            {quiet && <p className="text-small text-ink2">Sinyal sangat pelan. Periksa mikrofon yang dipilih, tombol mute, atau gain.</p>}
          </div>
        </Card>
      )}

      {state.notices.length > 0 && (
        <Card enter={2} className="flex-row items-start">
          <IconTile icon={Info} tint="orange" />
          <ul className="flex min-w-0 flex-col gap-1 text-small text-ink2" aria-label="Catatan">
            {state.notices.map((n, i) => (
              <li key={`${n.code}-${i}`}>
                {n.component}: {n.message} {n.hint}
              </li>
            ))}
          </ul>
        </Card>
      )}

      {info?.config_error && (
        <Card enter={2} role="note" className="flex-row items-start">
          <IconTile icon={Info} tint="orange" />
          <p className="min-w-0 text-small text-ink2">
            {info.config_error.message} {info.config_error.hint}
          </p>
        </Card>
      )}

      {info?.overlay !== false && (
        <Card enter={3} className="gap-3">
          <div className="flex items-center gap-3">
            <IconTile icon={AppWindow} tint="orange" />
            <p className="text-label">Overlay di layar</p>
          </div>
          <p className="text-action leading-9">
            Overlay <TokenPill label="Overlay di tangkapan layar" value={overlayCapture} options={OVERLAY_CAPTURE} onChange={setOverlayCapture} /> dan{" "}
            <TokenPill label="Lapisan overlay" value={overlayLevel} options={OVERLAY_LEVEL} onChange={setOverlayLevel} />.
          </p>
          <PositionPicker label="Posisi overlay" value={position} options={POSITIONS} onChange={setPosition} />
          <p className="text-small text-ink2">
            {POSITIONS.find((p) => p.value === position)?.label}. Pilih titik lain untuk memindahkan overlay; berlaku langsung, juga saat sesi berjalan.
          </p>
        </Card>
      )}

      {obsUrl && (
        <Card enter={4} className="gap-3">
          <div className="flex items-center gap-3">
            <IconTile icon={MonitorPlay} tint="purple" />
            <div className="flex min-w-0 flex-1 flex-col">
              <p id="obs-title" className="text-label">
                Browser Source OBS
              </p>
              <code id="obs-url" className="font-mono text-small break-all text-ink2">
                {obsUrl}
              </code>
            </div>
            <Button variant="quiet" size="sm" onClick={copyObs} aria-describedby="obs-title obs-url">
              {copied ? "Disalin" : "Salin"}
            </Button>
          </div>
        </Card>
      )}
      {/* Always mounted, so a screen reader announces what changes inside it. */}
      <div aria-live="polite" aria-atomic="true" className="sr-only">
        {copied ? "Alamat Browser Source OBS disalin ke clipboard." : ""}
        {state.notices.length > 0 ? `${state.notices[state.notices.length - 1]?.component}: ${state.notices[state.notices.length - 1]?.message}` : ""}
      </div>
    </main>
  );
}
