import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import type { SubtitleEnvelope } from "@/types/subtitle-event";
import { isSupportedEnvelope } from "@/types/subtitle-event";

const dir = path.resolve(import.meta.dirname, "fixtures/subtitle-events");

describe("golden fixtures", () => {
  const files = readdirSync(dir).filter((f) => f.endsWith(".json"));

  it("has the four required fixtures", () => {
    expect(files.sort()).toEqual(["error.json", "snapshot.json", "word_add.json", "word_remove.json"]);
  });

  it.each(files)("%s parses and round-trips as SubtitleEnvelope", (file) => {
    const raw = readFileSync(path.join(dir, file), "utf8");
    const env = JSON.parse(raw) as SubtitleEnvelope;
    expect(env.v).toBe(1);
    expect(env.seq).toBeGreaterThan(0);
    expect(typeof env.session_id).toBe("string");
    expect(JSON.parse(JSON.stringify(env))).toEqual(env);
    expect(isSupportedEnvelope(env)).toBe(true);
  });

  it("rejects a newer schema version", () => {
    const raw = readFileSync(path.join(dir, "word_add.json"), "utf8");
    const env = { ...(JSON.parse(raw) as SubtitleEnvelope), v: 2 };
    expect(isSupportedEnvelope(env as unknown as SubtitleEnvelope)).toBe(false);
  });
});
