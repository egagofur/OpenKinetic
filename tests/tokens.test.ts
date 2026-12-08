import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(path.resolve(import.meta.dirname, "../src/styles/tokens.css"), "utf8");

const ROLES = [
  "--surface-primary",
  "--surface-secondary",
  "--border-subtle",
  "--border-strong",
  "--content-primary",
  "--content-secondary",
  "--content-tertiary",
  "--action-primary",
  "--action-primary-content",
  "--status-danger",
  "--focus-ring",
  "--caption-text",
  "--caption-text-tentative",
  "--caption-highlight",
  "--caption-outline",
];
const DARK_OVERRIDES = [
  "--surface-primary",
  "--surface-secondary",
  "--border-subtle",
  "--border-strong",
  "--content-primary",
  "--content-secondary",
  "--content-tertiary",
  "--action-primary",
  "--action-primary-content",
  "--status-danger",
  "--focus-ring",
];

function blocks(selector: string): string {
  const out: string[] = [];
  const re = new RegExp(`${selector.replace(/[[\]"]/g, "\\$&")}\\s*\\{([^}]*)\\}`, "g");
  for (const m of css.matchAll(re)) out.push(m[1] ?? "");
  return out.join("\n");
}

describe("tokens.css", () => {
  it("defines every semantic role in the light theme", () => {
    const light = blocks(":root");
    for (const role of ROLES) expect(light, role).toContain(`${role}:`);
  });

  it("overrides every themed role in the dark theme", () => {
    const dark = blocks('[data-theme="dark"]');
    for (const role of DARK_OVERRIDES) expect(dark, role).toContain(`${role}:`);
  });

  it("binds semantic roles to primitives, never to literals", () => {
    for (const role of ROLES) {
      const m = css.match(new RegExp(`${role}:\\s*([^;]+);`));
      expect(m?.[1], role).toMatch(/^var\(--/);
    }
  });
});
