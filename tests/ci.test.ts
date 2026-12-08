import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const root = path.resolve(import.meta.dirname, "..");
const ci = readFileSync(path.join(root, ".github/workflows/ci.yml"), "utf8");

describe("CI", () => {
  it("ci_runs_validate_ui", () => {
    expect(ci).toContain("pnpm validate:ui");
  });

  it("runs both test suites, the typecheck, and the privacy script", () => {
    for (const cmd of ["pnpm typecheck", "pnpm test", "cargo test", "check-no-http-client.sh"]) expect(ci, cmd).toContain(cmd);
  });

  it("keeps the generated TypeScript types committed", () => {
    expect(ci).toContain("git diff --exit-code src/types/generated");
  });
});
