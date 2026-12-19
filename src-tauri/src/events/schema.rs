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
    SessionStarted {
        config: RenderConfig,
        /// The look for OBS Browser Sources when it differs from the overlay's (the panel's "OBS style").
        /// Absent means OBS draws `config` like the overlay.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        obs_config: Option<RenderConfig>,
    },
    /// The panel picked another caption style while the session runs. Clients redraw the words they already
    /// show in the new look instead of starting over. Same fields as `session_started`.
    StyleChanged {
        config: RenderConfig,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        obs_config: Option<RenderConfig>,
    },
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
    /// How the caption looks: one of `STYLES` ("card" is the dark card whose words scroll, "pop" the orange pill,
    /// the rest are templates in src/renderer/templates.ts). Older presets without the field get "card".
    #[serde(default = "default_style")]
    pub style: String,
}

fn default_style() -> String {
    STYLE_CARD.into()
}

pub const STYLE_CARD: &str = "card";
pub const STYLE_POP: &str = "pop";
/// The default look for OBS Browser Sources: the AEL live-run panel.
pub const STYLE_AEL_RUN: &str = "ael-run";

/// Every caption style and its built-in preset. Keep in step with TEMPLATES in src/renderer/templates.ts.
pub const STYLES: [(&str, &str); 19] = [
    (STYLE_POP, include_str!("../../../presets/pop.json")),
    ("kaca", include_str!("../../../presets/kaca.json")),
    (STYLE_CARD, include_str!("../../../presets/default.json")),
    ("fokus", include_str!("../../../presets/fokus.json")),
    ("streaming", include_str!("../../../presets/streaming.json")),
    ("berita", include_str!("../../../presets/berita.json")),
    ("kelas", include_str!("../../../presets/kelas.json")),
    ("dokumenter", include_str!("../../../presets/dokumenter.json")),
    ("creator", include_str!("../../../presets/creator.json")),
    ("kapsul", include_str!("../../../presets/kapsul.json")),
    ("karaoke", include_str!("../../../presets/karaoke.json")),
    ("komik", include_str!("../../../presets/komik.json")),
    ("terminal", include_str!("../../../presets/terminal.json")),
    ("neon", include_str!("../../../presets/neon.json")),
    ("tumpuk", include_str!("../../../presets/tumpuk.json")),
    ("stabilo", include_str!("../../../presets/stabilo.json")),
    (STYLE_AEL_RUN, include_str!("../../../presets/ael-run.json")),
    ("ael-receipt", include_str!("../../../presets/ael-receipt.json")),
    ("ael-headline", include_str!("../../../presets/ael-headline.json")),
];

impl RenderConfig {
    /// The built-in preset (`presets/default.json`).
    pub fn default_preset() -> Self {
        serde_json::from_str(include_str!("../../../presets/default.json")).expect("presets/default.json is valid")
    }

    /// The built-in preset for a caption style, or `None` for an unknown style.
    pub fn preset(style: &str) -> Option<Self> {
        let (_, raw) = STYLES.iter().find(|(id, _)| *id == style)?;
        Some(serde_json::from_str(raw).unwrap_or_else(|e| panic!("presets for {style} are invalid: {e}")))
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

    #[test]
    fn every_style_has_a_preset_with_the_same_timing() {
        let card = RenderConfig::preset(STYLE_CARD).unwrap();
        let pop = RenderConfig::preset(STYLE_POP).unwrap();
        assert_eq!((card.style.as_str(), pop.style.as_str()), (STYLE_CARD, STYLE_POP));
        assert_eq!((pop.enter_ms, pop.crossfade_ms, pop.exit_ms, pop.display_ms), (card.enter_ms, card.crossfade_ms, card.exit_ms, card.display_ms));
        // Two lines of pop captions fit the stage.
        assert_eq!((pop.max_height_px as f32 / (pop.font_size_px as f32 * pop.line_height)).floor(), 2.0);
        assert!(RenderConfig::preset("disko").is_none());
        let old: RenderConfig = serde_json::from_str(&include_str!("../../../presets/default.json").replace(",\n  \"style\": \"card\"", "")).unwrap();
        assert_eq!(old.style, STYLE_CARD);
    }

    #[test]
    fn every_template_preset_parses_names_itself_and_fits_its_lines() {
        // Lines each template shows at once (TEMPLATES in src/renderer/templates.ts).
        let lines = |id: &str| match id {
            "terminal" | "tumpuk" => 3.0,
            "kapsul" => 1.0,
            _ => 2.0,
        };
        let card = RenderConfig::preset(STYLE_CARD).unwrap();
        for (id, _) in STYLES {
            let p = RenderConfig::preset(id).unwrap();
            assert_eq!(p.style, id);
            assert_eq!((p.enter_ms, p.crossfade_ms, p.exit_ms, p.display_ms), (card.enter_ms, card.crossfade_ms, card.exit_ms, card.display_ms), "{id}");
            if id != STYLE_CARD {
                let fit = (p.max_height_px as f32 / (p.font_size_px as f32 * p.line_height)).floor();
                assert_eq!(fit, lines(id), "{id}: the stage must hold exactly its lines");
            }
        }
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
