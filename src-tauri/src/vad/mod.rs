//! Voice activity detection: Silero probabilities feed a pure state machine that cuts speech segments.

pub mod segmenter;
pub mod silero;

pub use segmenter::{SegmentMsg, Segmenter, VadConfig};
pub use silero::SileroModel;

use crate::audio::AudioFrame;

/// Speech probability for one 32 ms frame. Implemented by `SileroModel` and by test stubs.
pub trait SpeechProbability {
    fn probability(&mut self, frame: &AudioFrame) -> Result<f32, VadError>;
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum VadError {
    #[error("VAD model failed to load from {path}: {reason}")]
    ModelLoad { path: String, reason: String },
    #[error("VAD inference failed: {0}")]
    Inference(String),
}

impl From<VadError> for crate::error::AppError {
    fn from(e: VadError) -> Self {
        match e {
            VadError::ModelLoad { path, reason } => crate::error::AppError::ModelLoadFailed { path, reason },
            VadError::Inference(_) => crate::error::AppError::InferenceFailed { segment_id: 0 },
        }
    }
}
