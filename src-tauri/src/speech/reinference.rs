//! Backends that only decode whole clips (Whisper.cpp, offline Sherpa models) get partial hypotheses by
//! re-running inference on the audio accumulated so far, once per `partial_interval_ms` of audio. The schedule
//! counts samples, not wall-clock time, so it is testable.

use std::collections::HashMap;

use super::{Hypothesis, SegmentId, SpeechEngine, SpeechError, TimestampQuality, Token};
use crate::audio::{AudioFrame, SAMPLE_RATE};

/// Decoders reject clips shorter than this (100 ms).
const MIN_INFERENCE_SAMPLES: usize = (SAMPLE_RATE / 10) as usize;
/// Do not bother running a partial on less than half a second of audio.
const MIN_PARTIAL_SAMPLES: usize = (SAMPLE_RATE / 2) as usize;

pub struct Transcript {
    pub tokens: Vec<Token>,
    pub quality: TimestampQuality,
}

/// Runs the model on a whole clip. Faked in tests.
pub trait Transcriber: Send {
    fn transcribe(&mut self, audio: &[f32]) -> Result<Transcript, String>;
    /// The final decode of a segment. Backends may spend more effort here (beam search) and remember the result
    /// as context for the next segment. Defaults to `transcribe`.
    fn transcribe_final(&mut self, audio: &[f32]) -> Result<Transcript, String> {
        self.transcribe(audio)
    }
    /// Quality reported on the empty hypothesis of a clip too short to decode.
    fn quality_when_empty(&self) -> TimestampQuality {
        TimestampQuality::Word
    }
}

struct Seg {
    audio: Vec<f32>,
    revision: u32,
    last_partial_at: usize,
}

pub struct ReinferenceBackend {
    name: &'static str,
    transcriber: Box<dyn Transcriber>,
    interval_samples: usize,
    segments: HashMap<u64, Seg>,
}

impl ReinferenceBackend {
    pub fn with_transcriber(name: &'static str, transcriber: Box<dyn Transcriber>, partial_interval_ms: u32) -> Self {
        let interval_samples = (SAMPLE_RATE as usize * partial_interval_ms as usize / 1000).max(1);
        Self { name, transcriber, interval_samples, segments: HashMap::new() }
    }

    fn infer(&mut self, id: SegmentId, is_final: bool) -> Result<Hypothesis, SpeechError> {
        let seg = self.segments.get_mut(&id.0).expect("segment checked by caller");
        let Transcript { tokens, quality } = if seg.audio.len() < MIN_INFERENCE_SAMPLES {
            Transcript { tokens: Vec::new(), quality: self.transcriber.quality_when_empty() }
        } else {
            let audio = &seg.audio;
            let result = if is_final { self.transcriber.transcribe_final(audio) } else { self.transcriber.transcribe(audio) };
            result.map_err(|reason| SpeechError::InferenceFailed { segment_id: id, reason })?
        };
        seg.revision += 1;
        Ok(Hypothesis { segment_id: id, revision: seg.revision, is_final, tokens, timestamp_quality: quality })
    }

    fn unknown(id: SegmentId) -> SpeechError {
        SpeechError::InferenceFailed { segment_id: id, reason: "unknown segment".into() }
    }
}

impl SpeechEngine for ReinferenceBackend {
    fn name(&self) -> &'static str {
        self.name
    }

    fn begin_segment(&mut self, id: SegmentId) -> Result<(), SpeechError> {
        self.segments.insert(id.0, Seg { audio: Vec::new(), revision: 0, last_partial_at: 0 });
        Ok(())
    }

    fn push_frame(&mut self, id: SegmentId, frame: &AudioFrame) -> Result<Option<Hypothesis>, SpeechError> {
        self.push_frames(id, std::slice::from_ref(frame))
    }

    fn push_frames(&mut self, id: SegmentId, frames: &[AudioFrame]) -> Result<Option<Hypothesis>, SpeechError> {
        let seg = self.segments.get_mut(&id.0).ok_or_else(|| Self::unknown(id))?;
        for f in frames {
            seg.audio.extend_from_slice(&f.samples);
        }
        let due = seg.audio.len() >= MIN_PARTIAL_SAMPLES && seg.audio.len() - seg.last_partial_at >= self.interval_samples;
        if !due {
            return Ok(None);
        }
        // Align to the schedule so a long batch counts as one interval, not many.
        seg.last_partial_at = seg.audio.len() / self.interval_samples * self.interval_samples;
        self.infer(id, false).map(Some)
    }

    fn end_segment(&mut self, id: SegmentId) -> Result<Hypothesis, SpeechError> {
        if !self.segments.contains_key(&id.0) {
            return Err(Self::unknown(id));
        }
        let result = self.infer(id, true);
        self.segments.remove(&id.0);
        result
    }

    fn abort_segment(&mut self, id: SegmentId) {
        self.segments.remove(&id.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::FRAME_SAMPLES;
    use crate::speech::contract::check_engine_contract;
    use crate::speech::Token;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn frame(seq: u64) -> AudioFrame {
        AudioFrame { samples: [0.1; FRAME_SAMPLES], seq, captured_at: Instant::now() }
    }

    #[derive(Clone, Default)]
    struct Fake {
        calls: Arc<Mutex<Vec<usize>>>,
        fail: bool,
    }

    impl Transcriber for Fake {
        fn transcribe(&mut self, audio: &[f32]) -> Result<Transcript, String> {
            self.calls.lock().unwrap().push(audio.len());
            if self.fail {
                return Err("boom".into());
            }
            Ok(Transcript { tokens: vec![Token::new("halo", 0, 200), Token::new("dunia", 250, 600)], quality: TimestampQuality::Word })
        }
    }

    #[test]
    fn partial_scheduled_every_500ms_of_audio() {
        let fake = Fake::default();
        let calls = fake.calls.clone();
        let mut e = ReinferenceBackend::with_transcriber("test", Box::new(fake), 500);
        e.begin_segment(SegmentId(1)).unwrap();
        let mut partials = 0;
        for i in 0..96 {
            if e.push_frame(SegmentId(1), &frame(i)).unwrap().is_some() {
                partials += 1;
            }
        }
        // 96 frames = 3.07 s. 500 ms = 8000 samples = 15.6 frames: partials at frames 16, 32, ... 96.
        assert_eq!(partials, 6);
        let lens = calls.lock().unwrap().clone();
        assert!(lens.windows(2).all(|w| w[1] > w[0]), "each partial sees more audio");
        assert_eq!(lens[0], 16 * FRAME_SAMPLES);
    }

    #[test]
    fn no_partial_before_half_a_second() {
        let mut e = ReinferenceBackend::with_transcriber("test", Box::new(Fake::default()), 100);
        e.begin_segment(SegmentId(1)).unwrap();
        for i in 0..15 {
            assert!(e.push_frame(SegmentId(1), &frame(i)).unwrap().is_none(), "frame {i}");
        }
    }

    #[test]
    fn exactly_one_final_per_segment() {
        let mut e = ReinferenceBackend::with_transcriber("test", Box::new(Fake::default()), 500);
        let segs = [(SegmentId(1), 60), (SegmentId(2), 3), (SegmentId(3), 200)];
        assert_eq!(check_engine_contract(&mut e, &segs), Ok(()));
    }

    #[test]
    fn short_segment_gets_an_empty_final_without_calling_the_model() {
        let fake = Fake::default();
        let calls = fake.calls.clone();
        let mut e = ReinferenceBackend::with_transcriber("test", Box::new(fake), 500);
        e.begin_segment(SegmentId(1)).unwrap();
        e.push_frame(SegmentId(1), &frame(0)).unwrap(); // 32 ms
        let h = e.end_segment(SegmentId(1)).unwrap();
        assert!(h.is_final && h.tokens.is_empty());
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn inference_failure_aborts_only_that_segment() {
        let mut e = ReinferenceBackend::with_transcriber("test", Box::new(Fake { fail: true, ..Default::default() }), 500);
        e.begin_segment(SegmentId(1)).unwrap();
        let err = (0..40).find_map(|i| e.push_frame(SegmentId(1), &frame(i)).err());
        assert!(matches!(err, Some(SpeechError::InferenceFailed { segment_id: SegmentId(1), .. })));
        e.abort_segment(SegmentId(1));
        // The engine still accepts the next segment (Requirement 5.6).
        e.begin_segment(SegmentId(2)).unwrap();
        assert!(e.push_frame(SegmentId(2), &frame(0)).is_ok());
    }

    #[test]
    fn push_frames_runs_at_most_one_inference_per_batch() {
        let fake = Fake::default();
        let calls = fake.calls.clone();
        let mut e = ReinferenceBackend::with_transcriber("test", Box::new(fake), 500);
        e.begin_segment(SegmentId(1)).unwrap();
        let batch: Vec<AudioFrame> = (0..100).map(frame).collect();
        assert!(e.push_frames(SegmentId(1), &batch).unwrap().is_some());
        assert_eq!(calls.lock().unwrap().len(), 1, "a backlog must not trigger one inference per interval");
        // The schedule resumes from the aligned position.
        // 100 frames = 51 200 samples; aligned mark = 48 000. Three more frames stay under the next 8 000.
        let more: Vec<AudioFrame> = (100..103).map(frame).collect();
        assert!(e.push_frames(SegmentId(1), &more).unwrap().is_none());
        let rest: Vec<AudioFrame> = (103..110).map(frame).collect();
        assert!(e.push_frames(SegmentId(1), &rest).unwrap().is_some(), "next interval is due again");
    }

}
