import { act, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { SocketLike } from "./bridge";
import { SpeechPage } from "./SpeechPage";

function fakeWin(withApi: boolean) {
  class Rec {
    lang = "";
    continuous = false;
    interimResults = false;
    maxAlternatives = 0;
    onresult = null;
    onerror: ((e: { error: string }) => void) | null = null;
    onend = null;
    onstart: (() => void) | null = null;
    start() {
      this.onstart?.();
    }
    stop() {}
    abort() {}
  }
  return Object.assign(Object.create(window), {
    location: { protocol: "http:", host: "127.0.0.1:8787" },
    performance: { now: () => 0 },
    setTimeout: (cb: () => void, ms: number) => window.setTimeout(cb, ms),
    clearTimeout: (h: number) => window.clearTimeout(h),
    ...(withApi ? { webkitSpeechRecognition: Rec } : {}),
  }) as Window;
}

describe("SpeechPage", () => {
  it("connects with the token from the URL and shows the listening state", () => {
    const urls: string[] = [];
    let sock: (SocketLike & { open(): void }) | null = null;
    render(
      <SpeechPage
        token="t0k en"
        lang="id-ID"
        win={fakeWin(true)}
        createSocket={(url) => {
          urls.push(url);
          const s = {
            readyState: 0,
            send() {},
            close() {},
            onopen: null as (() => void) | null,
            onclose: null as (() => void) | null,
            open() {
              this.readyState = 1;
              this.onopen?.();
            },
          };
          sock = s;
          return s;
        }}
      />,
    );
    expect(urls).toEqual(["ws://127.0.0.1:8787/ws/speech?token=t0k%20en"]);
    act(() => sock!.open());
    expect(screen.getByRole("status")).toHaveTextContent("Mendengarkan");
    expect(screen.getByText(/mengirim suara ke layanan Google/)).toBeInTheDocument();
  });

  it("tells non-Chrome browsers to switch", () => {
    render(<SpeechPage token="x" lang="id-ID" win={fakeWin(false)} createSocket={() => ({ readyState: 0, send() {}, close() {}, onopen: null, onclose: null })} />);
    expect(screen.getByRole("status")).toHaveTextContent("Tidak didukung");
    expect(screen.getByText(/Google Chrome/)).toBeInTheDocument();
  });
});
