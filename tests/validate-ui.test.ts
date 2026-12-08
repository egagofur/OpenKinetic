import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";

const root = path.resolve(import.meta.dirname, "..");
const run = (script: string, target: string) =>
  spawnSync(process.execPath, [path.join(root, "scripts", script), target], { encoding: "utf8" });

describe("validate:ui", () => {
  it("passes on the skeleton", () => {
    expect(run("validate-ui.mjs", root).status).toBe(0);
    expect(run("validate-ui-extra.mjs", root).status).toBe(0);
  });

  it("flags raw hex, transition: all, ease-in and ungated hover", () => {
    const dir = mkdtempSync(path.join(tmpdir(), "ok-ui-"));
    mkdirSync(path.join(dir, "src"));
    writeFileSync(
      path.join(dir, "src", "bad.css"),
      ".a { color: #ff0000; transition: all 150ms; animation-timing-function: ease-in; }\n.a:hover { opacity: .5; }\n",
    );
    const res = run("validate-ui-extra.mjs", dir);
    expect(res.status).toBe(1);
    for (const rule of ["no-raw-color", "no-transition-all", "no-ease-in", "hover-needs-media"]) {
      expect(res.stderr).toContain(rule);
    }
  });
});
