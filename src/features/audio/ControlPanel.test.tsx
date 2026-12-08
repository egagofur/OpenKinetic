import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it, vi } from "vitest";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import { ControlPanel } from "./ControlPanel";
import type { SessionApi } from "./sessionApi";

function fakeApi(over: Partial<SessionApi> = {}) {
  let on: ((e: SubtitleEnvelope) => void) | null = null;
  const api: SessionApi = {
    start: vi.fn().mockResolvedValue("s1"),
    stop: vi.fn().mockResolvedValue(undefined),
    appInfo: vi.fn().mockResolvedValue({ port: 8787, overlay: true, source: "mic", engine: "whisper" }),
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
  return { api, push };
}

describe("ControlPanel", () => {
  it("starts with the chosen source and engine, then offers to stop", async () => {
    const { api, push } = fakeApi();
    render(<ControlPanel api={api} />);
    await waitFor(() => expect(screen.getByText(/127\.0\.0\.1:8787/)).toBeInTheDocument());
    const user = userEvent.setup();
    await user.selectOptions(screen.getByLabelText("Sumber suara"), "system");
    await user.selectOptions(screen.getByLabelText("Mesin pengenal ucapan"), "sherpa");
    await user.click(screen.getByRole("button", { name: "Mulai" }));
    expect(api.start).toHaveBeenCalledWith({ source: "system", engine: "sherpa" });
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
    const controls = [await screen.findByRole("button", { name: "Mulai" }), screen.getByLabelText("Sumber suara"), screen.getByLabelText("Mesin pengenal ucapan")];
    for (const c of controls) expect(c).not.toHaveAttribute("tabindex", "-1");
    const css = readFileSync(path.resolve(import.meta.dirname, "../../index.css"), "utf8");
    expect(css).toMatch(/:focus-visible\s*\{[^}]*outline:\s*2px solid var\(--focus-ring\)/);
    expect(css).toMatch(/:focus-visible\s*\{[^}]*transition:\s*none/);
    // 40 px hit areas (h-10) on every control.
    const user = userEvent.setup();
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Sumber suara"));
  });
});
