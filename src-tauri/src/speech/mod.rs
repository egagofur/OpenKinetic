//! Speech-to-text behind one trait (Requirement 5). Backends (Whisper.cpp, Sherpa-ONNX) are swappable
//! without touching the reconciler or the animation engine.

pub mod contract;
pub mod mock;
pub mod reconciler;
pub mod reinference;
pub mod sherpa;
pub mod whisper;
pub mod worker;

use std::path::PathBuf;

use crate::audio::AudioFrame;
use crate::redact::Redacted;

/// Rises monotonically from 1 per session; assigned by the VAD segmenter.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SegmentId(pub u64);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TimestampQuality {
    /// The backend reported a start and end time for each word.
    Word,
    /// Only token-level times exist, so word times are derived.
    Approximate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// One word. Never empty or whitespace only.
    pub text: Redacted<String>,
    /// Relative to the start of the segment.
    pub start_ms: u32,
    pub end_ms: u32,
}

impl Token {
    pub fn new(text: &str, start_ms: u32, end_ms: u32) -> Self {
        Self { text: Redacted::new(text.to_string()), start_ms, end_ms }
    }

    pub fn is_blank(&self) -> bool {
        self.text.expose().trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hypothesis {
    pub segment_id: SegmentId,
    /// Rises monotonically per `segment_id`, starting at 1.
    pub revision: u32,
    pub is_final: bool,
    pub tokens: Vec<Token>,
    pub timestamp_quality: TimestampQuality,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SpeechError {
    #[error("model failed to load from {}: {reason}", .path.display())]
    ModelLoadFailed { path: PathBuf, reason: String },
    #[error("inference failed for segment {}: {reason}", .segment_id.0)]
    InferenceFailed { segment_id: SegmentId, reason: String },
    #[error("backend {name} is not available in this build")]
    BackendUnavailable { name: &'static str },
}

impl From<SpeechError> for crate::error::AppError {
    fn from(e: SpeechError) -> Self {
        match e {
            SpeechError::ModelLoadFailed { path, reason } => {
                crate::error::AppError::ModelLoadFailed { path: path.display().to_string(), reason }
            }
            SpeechError::InferenceFailed { segment_id, .. } => crate::error::AppError::InferenceFailed { segment_id: segment_id.0 },
            SpeechError::BackendUnavailable { name } => {
                crate::error::AppError::ModelLoadFailed { path: format!("backend {name}"), reason: "tidak tersedia pada build ini".into() }
            }
        }
    }
}

pub trait SpeechEngine: Send {
    fn name(&self) -> &'static str;
    fn begin_segment(&mut self, id: SegmentId) -> Result<(), SpeechError>;
    /// Returns zero or one partial hypothesis. Partial scheduling belongs to the backend.
    fn push_frame(&mut self, id: SegmentId, frame: &AudioFrame) -> Result<Option<Hypothesis>, SpeechError>;
    /// Pushes a batch of consecutive frames and returns the newest partial, if any. Backends override this to
    /// run at most one inference per batch, so a backlog slows partials down instead of piling them up.
    fn push_frames(&mut self, id: SegmentId, frames: &[AudioFrame]) -> Result<Option<Hypothesis>, SpeechError> {
        let mut latest = None;
        for f in frames {
            if let Some(h) = self.push_frame(id, f)? {
                latest = Some(h);
            }
        }
        Ok(latest)
    }
    /// Exactly one final hypothesis; its revision exceeds every partial of this segment.
    fn end_segment(&mut self, id: SegmentId) -> Result<Hypothesis, SpeechError>;
    fn abort_segment(&mut self, id: SegmentId);
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EngineKind {
    Whisper,
    Sherpa,
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub kind: EngineKind,
    pub model_path: PathBuf,
    /// "id" for Indonesian (assumption A1).
    pub language: String,
    pub partial_interval_ms: u32,
    /// Whisper only: shorten the encoder window to the audio that exists instead of a padded 30 s.
    pub trim_encoder: bool,
}

impl EngineConfig {
    pub fn new(kind: EngineKind, model_path: impl Into<PathBuf>) -> Self {
        Self { kind, model_path: model_path.into(), language: "id".into(), partial_interval_ms: 500, trim_encoder: true }
    }
}

/// Builds the selected backend. The caller only sees `dyn SpeechEngine` (Requirement 5.4).
pub fn create_engine(cfg: &EngineConfig) -> Result<Box<dyn SpeechEngine>, SpeechError> {
    if !cfg.model_path.exists() {
        return Err(SpeechError::ModelLoadFailed { path: cfg.model_path.clone(), reason: "path does not exist".into() });
    }
    match cfg.kind {
        EngineKind::Whisper => Ok(Box::new(whisper::new_backend(cfg)?)),
        EngineKind::Sherpa => Ok(Box::new(sherpa::new_backend(cfg)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_engine_returns_model_load_failed_with_path() {
        let cfg = EngineConfig::new(EngineKind::Whisper, "models/nope/ggml-small.bin");
        let err = create_engine(&cfg).err().expect("must fail");
        match &err {
            SpeechError::ModelLoadFailed { path, .. } => assert!(path.ends_with("ggml-small.bin")),
            other => panic!("unexpected {other:?}"),
        }
        let app: crate::error::AppError = err.into();
        let p = crate::error::to_payload(&app);
        assert!(p.message.contains("ggml-small.bin") && p.component == "speech");
    }

    #[test]
    fn factory_builds_either_kind_without_touching_reconciler() {
        // Both kinds go through the same function and return the same trait object type.
        for kind in [EngineKind::Whisper, EngineKind::Sherpa] {
            let cfg = EngineConfig::new(kind, "models/nope");
            let r: Result<Box<dyn SpeechEngine>, SpeechError> = create_engine(&cfg);
            assert!(matches!(r, Err(SpeechError::ModelLoadFailed { .. })));
        }
    }

    #[test]
    fn token_blank_detection() {
        assert!(Token::new("  ", 0, 1).is_blank());
        assert!(!Token::new("a", 0, 1).is_blank());
    }
}
