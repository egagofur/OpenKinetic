//! `SubtitleEvent` v1: the single wire schema shared by the Tauri Channel and the WebSocket.
//! TypeScript types are generated into `src/types/generated` by `cargo test` (ts-rs).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const SCHEMA_VERSION: u8 = 1;

#[derive(Serialize, Deserialize, TS, PartialEq, Debug, Clone)]
#[ts(export)]
pub struct SubtitleEnvelope {
    pub v: u8,
    #[ts(type = "number")]
    pub seq: u64,
    pub session_id: String,
    #[ts(type = "number")]
    pub t_ms: u64,
    #[serde(flatten)]
    pub payload: SubtitlePayload,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum SubtitlePayload {
    SessionStarted { config: RenderConfig },
    Word(WordPayload),
    Snapshot { words: Vec<SnapshotWord> },
    SessionStopped { reason: StopReason },
    Error(ErrorPayload),
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WordOp {
    Add,
    Replace,
    Commit,
    Remove,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TimestampQualityWire {
    Word,
    Approximate,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WordState {
    Tentative,
    Committed,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StopReason {
    User,
    Error,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Debug, Clone)]
#[ts(export)]
pub struct WordPayload {
    pub op: WordOp,
    #[ts(type = "number")]
    pub segment_id: u64,
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    pub start_ms: u32,
    pub end_ms: u32,
    pub revision: u32,
    pub timestamp_quality: TimestampQualityWire,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Debug, Clone)]
#[ts(export)]
pub struct SnapshotWord {
    #[ts(type = "number")]
    pub segment_id: u64,
    pub index: u32,
    pub text: String,
    pub state: WordState,
    pub age_ms: u32,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Eq, Debug, Clone)]
#[ts(export)]
pub struct ErrorPayload {
    pub component: String,
    pub code: String,
    pub message: String,
    pub hint: String,
    pub fatal: bool,
}

#[derive(Serialize, Deserialize, TS, PartialEq, Debug, Clone)]
#[ts(export)]
pub struct RenderConfig {
    pub enter_ms: u32,
    pub crossfade_ms: u32,
    pub exit_ms: u32,
    pub display_ms: u32,
    pub tentative_opacity: f32,
    pub committed_opacity: f32,
    pub max_words: u32,
    pub max_width_px: u32,
    pub max_height_px: u32,
    pub font_family: String,
    pub font_size_px: u32,
    pub line_height: f32,
}

impl RenderConfig {
    /// The built-in preset (`presets/default.json`).
    pub fn default_preset() -> Self {
        serde_json::from_str(include_str!("../../../presets/default.json")).expect("presets/default.json is valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::Value;

    const FIXTURES: [(&str, &str); 4] = [
        ("word_add", include_str!("../../../tests/fixtures/subtitle-events/word_add.json")),
        ("word_remove", include_str!("../../../tests/fixtures/subtitle-events/word_remove.json")),
        ("snapshot", include_str!("../../../tests/fixtures/subtitle-events/snapshot.json")),
        ("error", include_str!("../../../tests/fixtures/subtitle-events/error.json")),
    ];

    #[test]
    fn golden_fixtures_parse_in_rust() {
        for (name, raw) in FIXTURES {
            let env: SubtitleEnvelope = serde_json::from_str(raw).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(env.v, SCHEMA_VERSION, "{name}");
            let again: Value = serde_json::to_value(&env).unwrap();
            let original: Value = serde_json::from_str(raw).unwrap();
            assert_eq!(again, original, "{name} must serialize back to the same JSON");
        }
    }

    #[test]
    fn remove_has_no_text_field() {
        let env: SubtitleEnvelope = serde_json::from_str(FIXTURES[1].1).unwrap();
        let SubtitlePayload::Word(w) = env.payload else { panic!("expected word") };
        assert_eq!(w.op, WordOp::Remove);
        assert!(w.text.is_none());
    }

    #[test]
    fn default_preset_matches_render_config() {
        let cfg: RenderConfig = serde_json::from_str(include_str!("../../../presets/default.json")).unwrap();
        assert_eq!(
            (cfg.enter_ms, cfg.crossfade_ms, cfg.exit_ms, cfg.display_ms, cfg.max_words),
            (150, 100, 300, 6000, 200)
        );
        assert_eq!((cfg.tentative_opacity, cfg.committed_opacity), (0.7, 1.0));
    }

    fn arb_payload() -> impl Strategy<Value = SubtitlePayload> {
        let op = prop_oneof![Just(WordOp::Add), Just(WordOp::Replace), Just(WordOp::Commit), Just(WordOp::Remove)];
        let q = prop_oneof![Just(TimestampQualityWire::Word), Just(TimestampQualityWire::Approximate)];
        let word = (op, any::<u64>(), any::<u32>(), proptest::option::of("[a-zA-Z0-9./ -]{0,12}"), any::<u32>(), any::<u32>(), any::<u32>(), q)
            .prop_map(|(op, segment_id, index, text, start_ms, end_ms, revision, timestamp_quality)| {
                SubtitlePayload::Word(WordPayload { op, segment_id, index, text, start_ms, end_ms, revision, timestamp_quality })
            });
        let snap = proptest::collection::vec(
            (any::<u64>(), any::<u32>(), "[a-z]{1,8}", prop_oneof![Just(WordState::Tentative), Just(WordState::Committed)], any::<u32>()),
            0..5,
        )
        .prop_map(|v| SubtitlePayload::Snapshot {
            words: v
                .into_iter()
                .map(|(segment_id, index, text, state, age_ms)| SnapshotWord { segment_id, index, text, state, age_ms })
                .collect(),
        });
        let stopped = prop_oneof![Just(StopReason::User), Just(StopReason::Error)].prop_map(|reason| SubtitlePayload::SessionStopped { reason });
        prop_oneof![word, snap, stopped]
    }

    proptest! {
        // JSON numbers beyond 2^53 lose precision in JavaScript, so seq/t_ms/segment_id stay within it.
        #[test]
        fn schema_round_trip(seq in 1u64..(1 << 53), t_ms in 0u64..(1 << 53), payload in arb_payload()) {
            let payload = match payload {
                SubtitlePayload::Word(mut w) => { w.segment_id %= 1 << 53; SubtitlePayload::Word(w) }
                SubtitlePayload::Snapshot { words } => SubtitlePayload::Snapshot {
                    words: words.into_iter().map(|mut w| { w.segment_id %= 1 << 53; w }).collect(),
                },
                other => other,
            };
            let env = SubtitleEnvelope { v: SCHEMA_VERSION, seq, session_id: "2f0c8c1e-6f58-4a52-9c1b-0b7f5b1d9a11".into(), t_ms, payload };
            let json = serde_json::to_string(&env).unwrap();
            let back: SubtitleEnvelope = serde_json::from_str(&json).unwrap();
            prop_assert_eq!(back, env);
        }
    }
}
