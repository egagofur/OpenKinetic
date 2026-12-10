// @vitest-environment node
// Validates: Requirements 1.1, 1.2, 1.3
import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const tauriDir = path.resolve(import.meta.dirname, "../src-tauri");
const read = (name: string) => readFileSync(path.join(tauriDir, name), "utf8");

/** Split Cargo.toml into `header -> body` by `[section]` header lines. */
function sections(toml: string): Map<string, string> {
  const out = new Map<string, string>();
  let current = "";
  for (const line of toml.split(/\r?\n/)) {
    const m = /^\s*\[(.+)\]\s*(?:#.*)?$/.exec(line);
    if (m?.[1]) {
      current = m[1].trim();
      out.set(current, out.get(current) ?? "");
    } else {
      out.set(current, (out.get(current) ?? "") + line + "\n");
    }
  }
  return out;
}

const MACOS = `target.'cfg(target_os = "macos")'.dependencies`;
const cargo = sections(read("Cargo.toml"));
const entry = (body: string | undefined, name: string) =>
  (body ?? "").split("\n").find((l) => new RegExp(`^${name}\\s*=`).test(l.trim())) ?? "";

describe("cross-platform build configuration", () => {
  it("uses the metal feature only in the macOS target dependencies", () => {
    for (const [header, body] of cargo) {
      if (header === MACOS) continue;
      expect(body, `section [${header}]`).not.toMatch(/metal/);
    }
    expect(cargo.get(MACOS)).toMatch(/metal/);
  });

  it("base whisper-rs dependency has no metal feature", () => {
    const line = entry(cargo.get("dependencies"), "whisper-rs");
    expect(line).not.toBe("");
    expect(line).not.toMatch(/metal/);
  });

  it("pairs macOSPrivateApi with the tauri macos-private-api feature", () => {
    const conf = JSON.parse(read("tauri.conf.json"));
    const hasFeature = /macos-private-api/.test(entry(cargo.get("dependencies"), "tauri"));
    expect(conf.app?.macOSPrivateApi === true).toBe(hasFeature);
  });

  it("platform configs parse as JSON", () => {
    expect(() => JSON.parse(read("tauri.windows.conf.json"))).not.toThrow();
    expect(() => JSON.parse(read("tauri.linux.conf.json"))).not.toThrow();
  });

  it("windows config embeds the WebView2 bootstrapper", () => {
    const win = JSON.parse(read("tauri.windows.conf.json"));
    expect(win.bundle.windows.webviewInstallMode.type).toBe("embedBootstrapper");
  });
});
