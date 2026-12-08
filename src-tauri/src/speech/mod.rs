//! Speech-to-text types. Task 5 adds `SpeechEngine`, `Hypothesis` and `Token` here.

/// Rises monotonically from 1 per session; assigned by the VAD segmenter.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SegmentId(pub u64);
