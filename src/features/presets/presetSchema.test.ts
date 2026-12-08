import { describe, expect, it } from "vitest";
import preset from "../../../presets/default.json";
import { parsePreset } from "./presetSchema";

describe("parsePreset", () => {
  it("preset_default_matches_requirements_values", () => {
    const c = parsePreset(preset);
    expect([c.enter_ms, c.crossfade_ms, c.exit_ms, c.display_ms, c.tentative_opacity, c.committed_opacity, c.max_words]).toEqual([
      150, 100, 300, 6000, 0.7, 1.0, 200,
    ]);
  });

  it("names the field that is wrong", () => {
    expect(() => parsePreset({ ...preset, enter_ms: "150" })).toThrow('"enter_ms" must be a number');
    expect(() => parsePreset({ ...preset, tentative_opacity: 1.5 })).toThrow('"tentative_opacity" must be between 0 and 1');
    expect(() => parsePreset({ ...preset, max_words: 0 })).toThrow('"max_words" must be at least 1');
    expect(() => parsePreset({ ...preset, font_family: " " })).toThrow('"font_family" must be a non-empty string');
    expect(() => parsePreset({ ...preset, font_size_px: 12.5 })).toThrow('"font_size_px" must be an integer');
    const { exit_ms: _drop, ...partial } = preset;
    expect(() => parsePreset(partial)).toThrow('"exit_ms"');
    expect(() => parsePreset(null)).toThrow("JSON object");
    expect(() => parsePreset([])).toThrow("JSON object");
  });
});
