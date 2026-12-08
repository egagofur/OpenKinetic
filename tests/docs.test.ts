import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

describe("docs/engineering-targets.md", () => {
  it("marks all 8 targets as belum terverifikasi", () => {
    const text = readFileSync(path.resolve(import.meta.dirname, "../docs/engineering-targets.md"), "utf8");
    const rows = text.split("\n").filter((l) => /^\|(?!---)/.test(l) && !l.includes("Target |"));
    expect(rows).toHaveLength(8);
    for (const row of rows) expect(row).toContain("belum terverifikasi");
  });
});
