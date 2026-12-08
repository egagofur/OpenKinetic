//! Scripted engine for tests and headless pipelines. Emits a fixed script per segment.

use std::collections::HashMap;

use super::{Hypothesis, SegmentId, SpeechEngine, SpeechError, TimestampQuality, Token};
use crate::audio::AudioFrame;

/// Words as `(text, start_ms, end_ms)`.
pub type ScriptWords = Vec<(&'static str, u32, u32)>;

#[derive(Clone, Debug, Default)]
pub struct MockScript {
    /// One entry per partial hypothesis, emitted in order.
    pub partials: Vec<ScriptWords>,
    pub final_words: ScriptWords,
}

struct SegState {
    frames: u32,
    next_partial: usize,
    revision: u32,
}

pub struct MockEngine {
    scripts: HashMap<u64, MockScript>,
    default_script: MockScript,
    frames_per_partial: u32,
    fail_on: Option<SegmentId>,
    active: HashMap<u64, SegState>,
}

impl MockEngine {
    /// `frames_per_partial` = 16 frames is 512 ms of audio.
    pub fn new(default_script: MockScript, frames_per_partial: u32) -> Self {
        Self { scripts: HashMap::new(), default_script, frames_per_partial, fail_on: None, active: HashMap::new() }
    }

    pub fn with_script(mut self, id: SegmentId, script: MockScript) -> Self {
        self.scripts.insert(id.0, script);
        self
    }

    /// Makes `end_segment` fail for this segment with `InferenceFailed`.
    pub fn failing_on(mut self, id: SegmentId) -> Self {
        self.fail_on = Some(id);
        self
    }

    fn script(&self, id: SegmentId) -> &MockScript {
        self.scripts.get(&id.0).unwrap_or(&self.default_script)
    }
}

fn tokens(words: &ScriptWords) -> Vec<Token> {
    words.iter().map(|(t, s, e)| Token::new(t, *s, *e)).collect()
}

impl SpeechEngine for MockEngine {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn begin_segment(&mut self, id: SegmentId) -> Result<(), SpeechError> {
        self.active.insert(id.0, SegState { frames: 0, next_partial: 0, revision: 0 });
        Ok(())
    }

    fn push_frame(&mut self, id: SegmentId, _frame: &AudioFrame) -> Result<Option<Hypothesis>, SpeechError> {
        let every = self.frames_per_partial.max(1);
        let partial_count = self.script(id).partials.len();
        let Some(st) = self.active.get_mut(&id.0) else {
            return Err(SpeechError::InferenceFailed { segment_id: id, reason: "frame for unknown segment".into() });
        };
        st.frames += 1;
        if st.frames % every != 0 || st.next_partial >= partial_count {
            return Ok(None);
        }
        let idx = st.next_partial;
        st.next_partial += 1;
        st.revision += 1;
        let revision = st.revision;
        let words = self.script(id).partials[idx].clone();
        Ok(Some(Hypothesis {
            segment_id: id,
            revision,
            is_final: false,
            tokens: tokens(&words),
            timestamp_quality: TimestampQuality::Word,
        }))
    }

    fn end_segment(&mut self, id: SegmentId) -> Result<Hypothesis, SpeechError> {
        let Some(mut st) = self.active.remove(&id.0) else {
            return Err(SpeechError::InferenceFailed { segment_id: id, reason: "end of unknown segment".into() });
        };
        if self.fail_on == Some(id) {
            return Err(SpeechError::InferenceFailed { segment_id: id, reason: "scripted failure".into() });
        }
        st.revision += 1;
        Ok(Hypothesis {
            segment_id: id,
            revision: st.revision,
            is_final: true,
            tokens: tokens(&self.script(id).final_words),
            timestamp_quality: TimestampQuality::Word,
        })
    }

    fn abort_segment(&mut self, id: SegmentId) {
        self.active.remove(&id.0);
    }
}

/// The walkthrough sentence used across tests: partial text drifts, then settles.
pub fn deploy_script() -> MockScript {
    MockScript {
        partials: vec![
            vec![("deploy", 0, 380)],
            vec![("deploy", 0, 380), ("ke", 400, 520), ("product", 540, 900)],
        ],
        final_words: vec![("Deploy", 0, 380), ("ke", 400, 520), ("production", 540, 1010), ("sekarang.", 1030, 1500)],
    }
}
