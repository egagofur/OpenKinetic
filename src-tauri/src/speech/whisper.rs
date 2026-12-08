//! Whisper.cpp backend (Requirement 6). Partial hypotheses come from re-running inference on the audio
//! accumulated so far, once per `partial_interval_ms` of audio. The schedule counts samples, not wall-clock
//! time, so it is testable.

use std::collections::HashMap;

use super::{EngineConfig, Hypothesis, SegmentId, SpeechEngine, SpeechError, TimestampQuality, Token};
use crate::audio::{AudioFrame, SAMPLE_RATE};

/// Whisper rejects clips shorter than this (100 ms).
const MIN_INFERENCE_SAMPLES: usize = (SAMPLE_RATE / 10) as usize;
/// Do not bother running a partial on less than half a second of audio.
const MIN_PARTIAL_SAMPLES: usize = (SAMPLE_RATE / 2) as usize;

/// One sub-word token as the decoder reports it. Times are in centiseconds from the start of the audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawToken {
    pub text: String,
    pub t0_cs: i64,
    pub t1_cs: i64,
}

/// Runs the model. Faked in tests.
pub trait Transcriber: Send {
    fn transcribe(&mut self, audio: &[f32]) -> Result<Vec<RawToken>, String>;
}

/// Decoder control tokens such as `[_BEG_]`, `[_TT_150]`, `<|endoftext|>`.
fn is_special(text: &str) -> bool {
    let t = text.trim();
    t.starts_with("[_") || (t.starts_with("<|") && t.ends_with("|>"))
}

/// Groups sub-word tokens into words. A token that starts with whitespace begins a new word; anything else
/// (including trailing punctuation) continues the current word.
pub fn group_tokens(raw: &[RawToken]) -> Vec<Token> {
    let mut words: Vec<(String, u32, u32)> = Vec::new();
    for t in raw.iter().filter(|t| !is_special(&t.text)) {
        let start = (t.t0_cs.max(0) as u32).saturating_mul(10);
        let end = (t.t1_cs.max(0) as u32).saturating_mul(10).max(start);
        let starts_word = t.text.starts_with(char::is_whitespace);
        let body = t.text.trim();
        if body.is_empty() {
            continue;
        }
        match words.last_mut() {
            Some(last) if !starts_word => {
                last.0.push_str(body);
                last.2 = last.2.max(end);
            }
            _ => words.push((body.to_string(), start, end)),
        }
    }
    words.into_iter().map(|(w, s, e)| Token::new(&w, s, e)).collect()
}

struct Seg {
    audio: Vec<f32>,
    revision: u32,
    last_partial_at: usize,
}

pub struct WhisperBackend {
    transcriber: Box<dyn Transcriber>,
    interval_samples: usize,
    segments: HashMap<u64, Seg>,
}

impl WhisperBackend {
    pub fn new(cfg: &EngineConfig) -> Result<Self, SpeechError> {
        let t = WhisperTranscriber::load(cfg)?;
        Ok(Self::with_transcriber(Box::new(t), cfg.partial_interval_ms))
    }

    pub fn with_transcriber(transcriber: Box<dyn Transcriber>, partial_interval_ms: u32) -> Self {
        let interval_samples = (SAMPLE_RATE as usize * partial_interval_ms as usize / 1000).max(1);
        Self { transcriber, interval_samples, segments: HashMap::new() }
    }

    fn infer(&mut self, id: SegmentId, is_final: bool) -> Result<Hypothesis, SpeechError> {
        let seg = self.segments.get_mut(&id.0).expect("segment checked by caller");
        let tokens = if seg.audio.len() < MIN_INFERENCE_SAMPLES {
            Vec::new()
        } else {
            let raw = self
                .transcriber
                .transcribe(&seg.audio)
                .map_err(|reason| SpeechError::InferenceFailed { segment_id: id, reason })?;
            group_tokens(&raw)
        };
        seg.revision += 1;
        Ok(Hypothesis { segment_id: id, revision: seg.revision, is_final, tokens, timestamp_quality: TimestampQuality::Word })
    }

    fn unknown(id: SegmentId) -> SpeechError {
        SpeechError::InferenceFailed { segment_id: id, reason: "unknown segment".into() }
    }
}

impl SpeechEngine for WhisperBackend {
    fn name(&self) -> &'static str {
        "whisper"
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

/// whisper.cpp and ggml print decoded tokens to stderr in some builds. Speech content must never reach a
/// log (Requirement 13.4), so both loggers are replaced by a function that drops every message.
unsafe extern "C" fn discard_log(_level: whisper_rs_sys::ggml_log_level, _text: *const std::os::raw::c_char, _user: *mut std::os::raw::c_void) {}

fn silence_native_logs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: `discard_log` has the callback signature and ignores its arguments.
        unsafe {
            whisper_rs_sys::whisper_log_set(Some(discard_log), std::ptr::null_mut());
            whisper_rs_sys::ggml_log_set(Some(discard_log), std::ptr::null_mut());
        }
    });
}

pub struct WhisperTranscriber {
    state: whisper_rs::WhisperState,
    language: String,
    threads: i32,
}

impl WhisperTranscriber {
    pub fn load(cfg: &EngineConfig) -> Result<Self, SpeechError> {
        silence_native_logs();
        let fail = |reason: String| SpeechError::ModelLoadFailed { path: cfg.model_path.clone(), reason };
        let path = cfg.model_path.to_str().ok_or_else(|| fail("path is not valid UTF-8".into()))?;
        let ctx = whisper_rs::WhisperContext::new_with_params(path, whisper_rs::WhisperContextParameters::default())
            .map_err(|e| fail(e.to_string()))?;
        let state = ctx.create_state().map_err(|e| fail(e.to_string()))?;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32;
        Ok(Self { state, language: cfg.language.clone(), threads })
    }
}

impl Transcriber for WhisperTranscriber {
    fn transcribe(&mut self, audio: &[f32]) -> Result<Vec<RawToken>, String> {
        use whisper_rs::{FullParams, SamplingStrategy};
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(&self.language));
        params.set_n_threads(self.threads);
        params.set_translate(false);
        params.set_no_context(true);
        params.set_single_segment(true);
        params.set_token_timestamps(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        self.state.full(params, audio).map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for segment in self.state.as_iter() {
            for i in 0..segment.n_tokens() {
                let Some(tok) = segment.get_token(i) else { continue };
                let text = tok.to_str_lossy().map_err(|e| e.to_string())?.into_owned();
                let d = tok.token_data();
                out.push(RawToken { text, t0_cs: d.t0, t1_cs: d.t1 });
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::FRAME_SAMPLES;
    use crate::speech::contract::check_engine_contract;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn raw(text: &str, a: i64, b: i64) -> RawToken {
        RawToken { text: text.into(), t0_cs: a, t1_cs: b }
    }

    fn frame(seq: u64) -> AudioFrame {
        AudioFrame { samples: [0.1; FRAME_SAMPLES], seq, captured_at: Instant::now() }
    }

    #[derive(Clone, Default)]
    struct Fake {
        calls: Arc<Mutex<Vec<usize>>>,
        fail: bool,
    }

    impl Transcriber for Fake {
        fn transcribe(&mut self, audio: &[f32]) -> Result<Vec<RawToken>, String> {
            self.calls.lock().unwrap().push(audio.len());
            if self.fail {
                return Err("boom".into());
            }
            Ok(vec![raw(" halo", 0, 20), raw(" dunia", 25, 60)])
        }
    }

    #[test]
    fn groups_subword_tokens_into_words() {
        let toks = vec![
            raw("[_BEG_]", 0, 0),
            raw(" produ", 10, 25),
            raw("ction", 25, 40),
            raw(",", 40, 41),
            raw(" ke", 45, 60),
            raw("<|endoftext|>", 60, 60),
            raw(" ", 61, 62),
            raw(" Next", 70, 80),
            raw(".js", 80, 95),
        ];
        let words = group_tokens(&toks);
        let got: Vec<(String, u32, u32)> = words.iter().map(|t| (t.text.expose().clone(), t.start_ms, t.end_ms)).collect();
        assert_eq!(
            got,
            vec![("production,".into(), 100, 410), ("ke".into(), 450, 600), ("Next.js".into(), 700, 950)]
        );
    }

    #[test]
    fn negative_or_reversed_times_never_break_the_token_contract() {
        let words = group_tokens(&[raw(" a", -5, -9), raw(" b", 30, 10)]);
        assert!(words.iter().all(|t| t.start_ms <= t.end_ms));
    }

    #[test]
    fn partial_scheduled_every_500ms_of_audio() {
        let fake = Fake::default();
        let calls = fake.calls.clone();
        let mut e = WhisperBackend::with_transcriber(Box::new(fake), 500);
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
        let mut e = WhisperBackend::with_transcriber(Box::new(Fake::default()), 100);
        e.begin_segment(SegmentId(1)).unwrap();
        for i in 0..15 {
            assert!(e.push_frame(SegmentId(1), &frame(i)).unwrap().is_none(), "frame {i}");
        }
    }

    #[test]
    fn exactly_one_final_per_segment() {
        let mut e = WhisperBackend::with_transcriber(Box::new(Fake::default()), 500);
        let segs = [(SegmentId(1), 60), (SegmentId(2), 3), (SegmentId(3), 200)];
        assert_eq!(check_engine_contract(&mut e, &segs), Ok(()));
    }

    #[test]
    fn short_segment_gets_an_empty_final_without_calling_the_model() {
        let fake = Fake::default();
        let calls = fake.calls.clone();
        let mut e = WhisperBackend::with_transcriber(Box::new(fake), 500);
        e.begin_segment(SegmentId(1)).unwrap();
        e.push_frame(SegmentId(1), &frame(0)).unwrap(); // 32 ms
        let h = e.end_segment(SegmentId(1)).unwrap();
        assert!(h.is_final && h.tokens.is_empty());
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn inference_failure_aborts_only_that_segment() {
        let mut e = WhisperBackend::with_transcriber(Box::new(Fake { fail: true, ..Default::default() }), 500);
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
        let mut e = WhisperBackend::with_transcriber(Box::new(fake), 500);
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

    #[test]
    fn missing_model_is_model_load_failed_with_path() {
        let cfg = EngineConfig::new(crate::speech::EngineKind::Whisper, "models/definitely-missing.bin");
        match WhisperBackend::new(&cfg) {
            Err(SpeechError::ModelLoadFailed { path, .. }) => assert!(path.ends_with("definitely-missing.bin")),
            other => panic!("expected ModelLoadFailed, got {:?}", other.err()),
        }
    }
}
