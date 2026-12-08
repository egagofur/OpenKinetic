export type { ErrorPayload } from "./generated/ErrorPayload";
export type { RenderConfig } from "./generated/RenderConfig";
export type { SnapshotWord } from "./generated/SnapshotWord";
export type { StopReason } from "./generated/StopReason";
export type { SubtitleEnvelope } from "./generated/SubtitleEnvelope";
export type { SubtitlePayload } from "./generated/SubtitlePayload";
export type { TimestampQualityWire } from "./generated/TimestampQualityWire";
export type { WordOp } from "./generated/WordOp";
export type { WordPayload } from "./generated/WordPayload";
export type { WordState } from "./generated/WordState";

import type { SubtitleEnvelope } from "./generated/SubtitleEnvelope";

export const SCHEMA_VERSION = 1;

/** Protocol rule 3: clients show an error when `v` is newer than they understand. */
export function isSupportedEnvelope(env: Pick<SubtitleEnvelope, "v">): boolean {
  return env.v <= SCHEMA_VERSION;
}
