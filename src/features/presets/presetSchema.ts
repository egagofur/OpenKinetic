import { TEMPLATE_IDS } from "@/renderer/templates";
import type { RenderConfig } from "@/types/subtitle-event";

type Rule = { key: keyof RenderConfig; kind: "int" | "ratio" | "number" | "string" | "style"; min?: number; max?: number };

/** Caption styles the renderer knows (src/renderer/templates.ts). Keep in step with `STYLES` in Rust. */
export const CAPTION_STYLES: readonly string[] = TEMPLATE_IDS;

const RULES: Rule[] = [
  { key: "enter_ms", kind: "int", min: 1, max: 5000 },
  { key: "crossfade_ms", kind: "int", min: 1, max: 5000 },
  { key: "exit_ms", kind: "int", min: 1, max: 5000 },
  { key: "display_ms", kind: "int", min: 500, max: 600_000 },
  { key: "tentative_opacity", kind: "ratio" },
  { key: "committed_opacity", kind: "ratio" },
  { key: "max_words", kind: "int", min: 1, max: 5000 },
  { key: "max_width_px", kind: "int", min: 100, max: 10_000 },
  { key: "max_height_px", kind: "int", min: 20, max: 10_000 },
  { key: "font_family", kind: "string" },
  { key: "font_size_px", kind: "int", min: 8, max: 400 },
  { key: "line_height", kind: "number", min: 0.8, max: 3 },
  { key: "style", kind: "style" },
];

/** Validates a preset JSON value and returns it as a `RenderConfig`. Throws a message naming the bad field. */
export function parsePreset(json: unknown): RenderConfig {
  if (typeof json !== "object" || json === null || Array.isArray(json)) throw new Error("preset must be a JSON object");
  // Presets written before styles existed are cards.
  const obj: Record<string, unknown> = { style: "card", ...(json as Record<string, unknown>) };
  for (const r of RULES) {
    const v = obj[r.key];
    const fail = (why: string): never => {
      throw new Error(`preset field "${r.key}" ${why}`);
    };
    if (r.kind === "style") {
      if (typeof v !== "string" || !CAPTION_STYLES.includes(v)) fail(`must be one of ${CAPTION_STYLES.join(", ")}`);
      continue;
    }
    if (r.kind === "string") {
      if (typeof v !== "string" || v.trim() === "") fail("must be a non-empty string");
      continue;
    }
    if (typeof v !== "number" || !Number.isFinite(v)) fail("must be a number");
    const n = v as number;
    if (r.kind === "int" && !Number.isInteger(n)) fail("must be an integer");
    if (r.kind === "ratio" && (n < 0 || n > 1)) fail("must be between 0 and 1");
    if (r.min !== undefined && n < r.min) fail(`must be at least ${r.min}`);
    if (r.max !== undefined && n > r.max) fail(`must be at most ${r.max}`);
  }
  return obj as unknown as RenderConfig;
}
