import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import { ControlPanel } from "./ControlPanel";
import type { SessionApi } from "./sessionApi";

function fakeApi(over: Partial<SessionApi> = {}) {
  let on: ((e: SubtitleEnvelope) => void) | null = null;
  let onLevel: ((db: number) => void) | null = null;
  const api: SessionApi = {
    start: vi.fn().mockResolvedValue("s1"),
    stop: vi.fn().mockResolvedValue(undefined),
    setStyle: vi.fn().mockResolvedValue(true),
    setOverlay: vi.fn().mockResolvedValue(undefined),
    appInfo: vi.fn().mockResolvedValue({ port: 8787, overlay: true, source: "mic", engine: "whisper", mic: null, config_error: null }),
    listMics: vi.fn().mockResolvedValue([
      { name: "Wireless microphone", is_default: true },
      { name: "MacBook Pro Microphone", is_default: false },
    ]),
    webspeechUrl: vi.fn().mockResolvedValue("http://127.0.0.1:8787/speech.html?token=abc&lang=id-ID"),
    openWebspeech: vi.fn().mockResolvedValue(undefined),
    levels: {
      subscribe(cb) {
        onLevel = cb;
        return () => {
          onLevel = null;
        };
      },
    },
    events: {
      subscribe(cb) {
        on = cb;
        return () => {
          on = null;
        };
      },
    },
    ...over,
  };
  const push = (o: object) => act(() => on?.({ v: 1, seq: 1, session_id: "s1", t_ms: 0, ...o } as SubtitleEnvelope));
  const level = (db: number) => act(() => onLevel?.(db));
  return { api, push, level };
}

describe("ControlPanel", () => {
  beforeEach(() => localStorage.clear());

  it("changes the caption style while a session runs", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    const user = userEvent.setup();
    await user.selectOptions(screen.getByLabelText("Gaya caption"), "neon");
    expect(api.setStyle).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    await screen.findByRole("button", { name: "Berhenti" });
    expect(api.start).toHaveBeenCalledWith(expect.objectContaining({ style: "neon" }));
    const picker = screen.getByLabelText("Gaya caption");
    expect(picker).toBeEnabled();
    await user.selectOptions(picker, "card");
    expect(api.setStyle).toHaveBeenCalledWith("card");
    expect(screen.getByText(/bisa diganti selama sesi berjalan/)).toBeInTheDocument();
  });

  it("moves the overlay and changes its layer at once, and remembers the choice", async () => {
    const { api } = fakeApi();
    const first = render(<ControlPanel api={api} />);
    await waitFor(() => expect(api.setOverlay).toHaveBeenCalledWith({ position: "bottom", topmost: true, hideFromCapture: true }));
    const user = userEvent.setup();
    expect(screen.getByRole("radio", { name: "Tengah bawah" })).toBeChecked();
    await user.click(screen.getByRole("radio", { name: "Kanan atas" }));
    expect(api.setOverlay).toHaveBeenLastCalledWith({ position: "top-right", topmost: true, hideFromCapture: true });
    expect(screen.getByText(/^Kanan atas\./)).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Lapisan overlay"), "normal");
    expect(api.setOverlay).toHaveBeenLastCalledWith({ position: "top-right", topmost: false, hideFromCapture: true });
    // Still adjustable while a session runs.
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    await screen.findByRole("button", { name: "Berhenti" });
    expect(screen.getByLabelText("Overlay di tangkapan layar")).toBeEnabled();
    await user.click(screen.getByRole("radio", { name: "Tengah layar" }));
    expect(api.setOverlay).toHaveBeenLastCalledWith({ position: "center", topmost: false, hideFromCapture: true });
    first.unmount();
    // The next launch starts where the user left off.
    render(<ControlPanel api={fakeApi().api} />);
    expect(screen.getByRole("radio", { name: "Tengah layar" })).toBeChecked();
    expect(screen.getByLabelText("Lapisan overlay")).toHaveValue("normal");
  });

  it("starts with the chosen source and engine, then offers to stop", async () => {
    const { api, push } = fakeApi();
    render(<ControlPanel api={api} />);
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    const user = userEvent.setup();
    await user.selectOptions(screen.getByLabelText("Sumber suara"), "system");
    await user.selectOptions(screen.getByLabelText("Mesin pengenal ucapan"), "whisper");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "system", engine: "whisper", mic: "", style: "pop", obsStyle: "same", hideOverlayFromCapture: true });
    await screen.findByRole("button", { name: "Berhenti" });
    expect(screen.getByRole("status")).toHaveTextContent("Berjalan");
    expect(screen.getByLabelText("Sumber suara")).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Berhenti" }));
    expect(api.stop).toHaveBeenCalled();
    await screen.findByRole("button", { name: "Mulai" });
    expect(screen.getByRole("status")).toHaveTextContent("Siap");
    push({ type: "word" });
  });

  it("start_failure_shows_component_and_hint", async () => {
    const reject = { component: "audio", code: "PermissionDenied", message: "Izin Microphone belum diberikan.", hint: "Buka System Settings > Privacy & Security > Microphone.", fatal: true };
    const { api } = fakeApi({ start: vi.fn().mockRejectedValue(reject) });
    render(<ControlPanel api={api} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Mulai" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("audio");
    expect(alert).toHaveTextContent("Izin Microphone belum diberikan.");
    expect(alert).toHaveTextContent("Privacy & Security");
    expect(screen.getByRole("status")).toHaveTextContent("Gagal");
  });

  it("restart_after_failure_begins_clean", async () => {
    const start = vi.fn().mockRejectedValueOnce({ component: "server", code: "PortInUse", message: "Port 8787 sudah dipakai.", hint: "Ubah --port.", fatal: true }).mockResolvedValue("s2");
    const { api } = fakeApi({ start });
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Mulai" }));
    await screen.findByRole("alert");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    await screen.findByRole("button", { name: "Berhenti" });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("notices a device that disappears while running", async () => {
    const { api, push } = fakeApi();
    render(<ControlPanel api={api} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Mulai" }));
    await screen.findByRole("button", { name: "Berhenti" });
    push({ type: "error", component: "audio", code: "DeviceLost", message: "Perangkat input terputus.", hint: "Sambungkan kembali perangkat.", fatal: true });
    expect(await screen.findByRole("alert")).toHaveTextContent("Sambungkan kembali perangkat.");
    push({ type: "session_stopped", reason: "error" });
    expect(screen.getByRole("button", { name: "Mulai" })).toBeEnabled();
  });

  it("shows non-fatal notices without leaving the running state", async () => {
    const { api, push } = fakeApi();
    render(<ControlPanel api={api} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Mulai" }));
    await screen.findByRole("button", { name: "Berhenti" });
    push({ type: "error", component: "speech", code: "InferenceFailed", message: "Inferensi gagal pada segmen 3.", hint: "Sesi berlanjut.", fatal: false });
    expect(await screen.findByLabelText("Catatan")).toHaveTextContent("Inferensi gagal pada segmen 3.");
    expect(screen.getByRole("status")).toHaveTextContent("Berjalan");
  });

  it("lists the input devices and starts with the chosen one", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    const select = await screen.findByLabelText("Mikrofon");
    await waitFor(() => expect(screen.getByRole("option", { name: "Wireless microphone (default)" })).toBeInTheDocument());
    expect([...select.querySelectorAll("option")].map((o) => o.textContent)).toEqual(["Default sistem", "Wireless microphone (default)", "MacBook Pro Microphone"]);
    await user.selectOptions(select, "MacBook Pro Microphone");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "mic", engine: "whisper", mic: "MacBook Pro Microphone", style: "pop", obsStyle: "same", hideOverlayFromCapture: true });
  });

  it("hides the microphone picker for system audio", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await user.selectOptions(await screen.findByLabelText("Sumber suara"), "system");
    expect(screen.queryByLabelText("Mikrofon")).toBeNull();
  });

  it("shows the input level while running, and a hint when it is very quiet", async () => {
    const { api, level } = fakeApi();
    render(<ControlPanel api={api} />);
    expect(screen.queryByRole("meter")).toBeNull();
    await userEvent.setup().click(await screen.findByRole("button", { name: "Mulai" }));
    await screen.findByRole("button", { name: "Berhenti" });
    level(-38.4);
    const meter = await screen.findByRole("meter", { name: "Level suara masuk" });
    expect(meter).toHaveAttribute("aria-valuenow", "-38");
    expect(screen.getByText("-38 dBFS")).toBeInTheDocument();
    expect(screen.queryByText(/Sinyal sangat pelan/)).toBeNull();
    level(-72);
    expect(await screen.findByText(/Sinyal sangat pelan/)).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Berhenti" }));
    await waitFor(() => expect(screen.queryByRole("meter")).toBeNull());
  });

  it("tells the user when config.json was invalid", async () => {
    const { api } = fakeApi({
      appInfo: vi.fn().mockResolvedValue({
        port: 8787, overlay: true, source: "mic", engine: "whisper", mic: null,
        config_error: { component: "app", code: "ConfigInvalid", message: "config.json tidak valid (/x/config.json): kunci 'port' harus bilangan 1 sampai 65535.", hint: "Perbaiki berkas itu.", fatal: false },
      }),
    });
    render(<ControlPanel api={api} />);
    expect(await screen.findByRole("note")).toHaveTextContent("kunci 'port'");
  });

  it("the online Chrome engine warns about privacy, hides local audio choices, and offers to reopen Chrome", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    await user.selectOptions(await screen.findByLabelText("Mesin pengenal ucapan"), "webspeech");
    expect(screen.getByText(/mengirim suara ke layanan Google/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Sumber suara")).toBeNull();
    expect(screen.queryByLabelText("Mikrofon")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "mic", engine: "webspeech", mic: "", style: "pop", obsStyle: "same", hideOverlayFromCapture: true });
    expect(await screen.findByText(/speech\.html\?token=abc/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Buka di Chrome" }));
    expect(api.openWebspeech).toHaveBeenCalled();
  });

  it("reads as one sentence, and each choice shows its current value", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    await waitFor(() => expect(screen.getByRole("option", { name: "Wireless microphone (default)" })).toBeInTheDocument());
    const sentence = screen.getByLabelText("Sumber suara").closest("p")!;
    expect(sentence.textContent).toMatch(/^Dengarkan Mikrofon.* lewat Default sistem.*, kenali dengan Whisper\.cpp \(offline\).*, tampilkan sebagai sorotan oranye.*\.$/);
  });

  it("starts with the chosen caption style", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    await user.selectOptions(await screen.findByLabelText("Gaya caption"), "card");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "mic", engine: "whisper", mic: "", style: "card", obsStyle: "same", hideOverlayFromCapture: true });
  });

  it("shows OBS the overlay's own style, with no separate OBS picker", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    expect(screen.queryByLabelText("Gaya caption OBS")).not.toBeInTheDocument();
    const overlayValues = [...(screen.getByLabelText("Gaya caption") as HTMLSelectElement).options].map((o) => o.value);
    expect(overlayValues.some((v) => v.startsWith("ael-"))).toBe(false);
    await user.selectOptions(screen.getByLabelText("Gaya caption"), "card");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "mic", engine: "whisper", mic: "", style: "card", obsStyle: "same", hideOverlayFromCapture: true });
  });

  it("keeps the overlay out of screen captures unless asked, so OBS does not show the caption twice", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    const capture = screen.getByLabelText("Overlay di tangkapan layar");
    expect(capture).toHaveValue("hide");
    await user.selectOptions(capture, "show");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "mic", engine: "whisper", mic: "", style: "pop", obsStyle: "same", hideOverlayFromCapture: false });
  });

  it("defaults to Chrome and the orange highlight when nothing chose an engine", async () => {
    const { api } = fakeApi({
      appInfo: vi.fn().mockResolvedValue({ port: 8787, overlay: true, source: "mic", engine: "webspeech", mic: null, config_error: null }),
    });
    render(<ControlPanel api={api} />);
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    expect(screen.getByLabelText("Mesin pengenal ucapan")).toHaveValue("webspeech");
    expect(screen.getByLabelText("Gaya caption")).toHaveValue("pop");
    expect([...screen.getByLabelText("Mesin pengenal ucapan").querySelectorAll("option")].map((o) => o.value)).toEqual(["webspeech", "whisper"]);
    await userEvent.setup().click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "mic", engine: "webspeech", mic: "", style: "pop", obsStyle: "same", hideOverlayFromCapture: true });
  });

  it("copies the OBS address", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Salin" }));
    expect(await screen.findByRole("button", { name: "Disalin" })).toBeInTheDocument();
    expect(await navigator.clipboard.readText()).toBe("http://127.0.0.1:8787/");
  });

  it("control_panel_has_one_primary_button", () => {
    const src = readFileSync(path.resolve(import.meta.dirname, "ControlPanel.tsx"), "utf8");
    const primaries = src.match(/variant="primary"/g) ?? [];
    expect(primaries.length).toBeLessThanOrEqual(1);
    const meta = JSON.parse(readFileSync(path.resolve(import.meta.dirname, "../../components/ui/button.meta.json"), "utf8"));
    expect(meta.limits.maxPrimaryPerView).toBe(1);
  });

  it("focus_ring_visible_on_all_controls", async () => {
    const { api } = fakeApi();
    render(<ControlPanel api={api} />);
    // The panel opens on the online sentence and switches to Whisper once appInfo answers; wait for that sentence,
    // not just for the button, which both sentences share.
    const controls = [await screen.findByRole("button", { name: "Mulai" }), await screen.findByLabelText("Sumber suara"), screen.getByLabelText("Mesin pengenal ucapan")];
    for (const c of controls) expect(c).not.toHaveAttribute("tabindex", "-1");
    const css = readFileSync(path.resolve(import.meta.dirname, "../../index.css"), "utf8");
    expect(css).toMatch(/:focus-visible\s*\{[^}]*outline:\s*2px solid var\(--focus-ring\)/);
    expect(css).toMatch(/:focus-visible\s*\{[^}]*transition:\s*none/);
    // The sentence reads left to right, and so does the keyboard.
    const user = userEvent.setup();
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Sumber suara"));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Mikrofon"));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Mesin pengenal ucapan"));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Gaya caption"));
    expect(css).toMatch(/\.ok-token:has\(select:focus-visible\)\s*\{[^}]*outline:\s*2px solid var\(--focus-ring\)/);
  });
});
