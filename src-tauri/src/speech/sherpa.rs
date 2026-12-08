//! Sherpa-ONNX backend (Requirement 7) through the official `sherpa-onnx` crate.
//!
//! D12: no streaming Indonesian model is known, so this backend runs an offline model and gets partials by
//! re-inference, exactly like Whisper (see `reinference`). Three model layouts are recognised (see `Layout`):
//! the Whisper export, the Qwen3-ASR family and the Omnilingual CTC model. Both of the last two list Indonesian.

use std::path::{Path, PathBuf};

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};

use super::reinference::{ReinferenceBackend, Transcriber, Transcript};
use super::{EngineConfig, SpeechError, TimestampQuality, Token};
use crate::audio::SAMPLE_RATE;

fn is_special(t: &str) -> bool {
    let t = t.trim();
    t.starts_with("[_") || (t.starts_with("<|") && t.ends_with("|>"))
}

/// Builds words from model tokens (Requirement 7.4).
///
/// A token starts a new word when it begins with whitespace or the SentencePiece marker `▁`. Token-level
/// times become word times: a word starts at its first token and ends where the next word starts (the last
/// word ends at `audio_ms`). With no timestamps, words share `0..audio_ms` in proportion to their length.
/// Either way the result is `Approximate`, because the model gave no word-level times.
pub fn map_token_timestamps(tokens: &[String], timestamps_s: Option<&[f32]>, audio_ms: u32) -> (Vec<Token>, TimestampQuality) {
    struct W {
        text: String,
        first_token: usize,
    }
    let mut words: Vec<W> = Vec::new();
    // A token that is only a space ends the current word. Character-level CTC models mark word breaks this way.
    let mut break_before_next = false;
    for (i, raw) in tokens.iter().enumerate() {
        if is_special(raw) {
            continue;
        }
        let starts = break_before_next || raw.starts_with(char::is_whitespace) || raw.starts_with('\u{2581}');
        let body = raw.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{2581}');
        let body = body.trim_end();
        if body.is_empty() {
            break_before_next = !raw.is_empty();
            continue;
        }
        break_before_next = false;
        match words.last_mut() {
            Some(last) if !starts => last.text.push_str(body),
            _ => words.push(W { text: body.to_string(), first_token: i }),
        }
    }
    if words.is_empty() {
        return (Vec::new(), TimestampQuality::Approximate);
    }

    let usable = timestamps_s.filter(|t| t.len() == tokens.len());
    let starts_ms: Vec<u32> = match usable {
        Some(ts) => words.iter().map(|w| (ts[w.first_token].max(0.0) * 1000.0) as u32).collect(),
        None => {
            let total: usize = words.iter().map(|w| w.text.chars().count().max(1)).sum();
            let mut acc = 0usize;
            words
                .iter()
                .map(|w| {
                    let start = (audio_ms as u64 * acc as u64 / total as u64) as u32;
                    acc += w.text.chars().count().max(1);
                    start
                })
                .collect()
        }
    };
    let out = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let start = starts_ms[i];
            let end = starts_ms.get(i + 1).copied().unwrap_or(audio_ms).max(start);
            Token::new(&w.text, start, end)
        })
        .collect();
    (out, TimestampQuality::Approximate)
}

pub struct SherpaTranscriber {
    recognizer: OfflineRecognizer,
}

fn find(dir: &Path, needle: &str, ext: &str) -> Option<PathBuf> {
    let mut hits: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains(needle) && n.ends_with(ext)))
        .collect();
    // Prefer the int8 export: smaller and faster on CPU.
    hits.sort_by_key(|p| !p.to_string_lossy().contains("int8"));
    hits.into_iter().next()
}

/// The model families this backend knows how to configure, recognised by the files in the model directory.
#[derive(Debug, PartialEq, Eq)]
pub enum Layout {
    /// `*encoder*.onnx`, `*decoder*.onnx`, `*tokens.txt` (the sherpa-onnx Whisper export).
    Whisper { encoder: PathBuf, decoder: PathBuf, tokens: PathBuf },
    /// `conv_frontend.onnx`, `*encoder*.onnx`, `*decoder*.onnx`, `tokenizer/` (Qwen3-ASR and Rumble-2-Flash).
    Qwen3 { conv_frontend: PathBuf, encoder: PathBuf, decoder: PathBuf, tokenizer: PathBuf },
    /// `model*.onnx` and `tokens.txt` only (Meta Omnilingual ASR CTC, 1600+ languages). CTC decoding has no
    /// autoregressive step, so repeated partial decodes are cheap.
    OmniCtc { model: PathBuf, tokens: PathBuf },
}

pub fn detect_layout(dir: &Path) -> Result<Layout, String> {
    if !dir.is_dir() {
        return Err("expected a model directory".into());
    }
    let need = |what: &str, needle: &str, ext: &str| find(dir, needle, ext).ok_or_else(|| format!("no {what} in the model directory"));
    if dir.join("conv_frontend.onnx").is_file() {
        let tokenizer = dir.join("tokenizer");
        if !tokenizer.is_dir() {
            return Err("no tokenizer/ folder in the model directory".into());
        }
        return Ok(Layout::Qwen3 {
            conv_frontend: dir.join("conv_frontend.onnx"),
            encoder: need("*encoder*.onnx", "encoder", ".onnx")?,
            decoder: need("*decoder*.onnx", "decoder", ".onnx")?,
            tokenizer,
        });
    }
    if find(dir, "encoder", ".onnx").is_none() {
        if let (Some(model), Some(tokens)) = (find(dir, "model", ".onnx"), find(dir, "tokens", ".txt")) {
            return Ok(Layout::OmniCtc { model, tokens });
        }
    }
    Ok(Layout::Whisper {
        encoder: need("*encoder*.onnx", "encoder", ".onnx")?,
        decoder: need("*decoder*.onnx", "decoder", ".onnx")?,
        tokens: need("*tokens.txt", "tokens", ".txt")?,
    })
}

impl SherpaTranscriber {
    pub fn load(cfg: &EngineConfig) -> Result<Self, SpeechError> {
        let fail = |reason: String| SpeechError::ModelLoadFailed { path: cfg.model_path.clone(), reason };
        let s = |p: &Path| p.to_str().map(String::from).ok_or_else(|| fail("path is not valid UTF-8".into()));

        let mut c = OfflineRecognizerConfig::default();
        match detect_layout(&cfg.model_path).map_err(fail)? {
            Layout::Whisper { encoder, decoder, tokens } => {
                c.model_config.whisper.encoder = Some(s(&encoder)?);
                c.model_config.whisper.decoder = Some(s(&decoder)?);
                c.model_config.whisper.language = Some(cfg.language.clone());
                c.model_config.whisper.task = Some("transcribe".into());
                c.model_config.whisper.enable_token_timestamps = true;
                c.model_config.tokens = Some(s(&tokens)?);
            }
            Layout::OmniCtc { model, tokens } => {
                c.model_config.omnilingual.model = Some(s(&model)?);
                c.model_config.tokens = Some(s(&tokens)?);
            }
            Layout::Qwen3 { conv_frontend, encoder, decoder, tokenizer } => {
                let q = &mut c.model_config.qwen3_asr;
                q.conv_frontend = Some(s(&conv_frontend)?);
                q.encoder = Some(s(&encoder)?);
                q.decoder = Some(s(&decoder)?);
                q.tokenizer = Some(s(&tokenizer)?);
                // Room for a 30 s segment of Indonesian (about 100 to 200 tokens).
                q.max_total_len = 1024;
                q.max_new_tokens = 512;
            }
        }
        c.model_config.num_threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32;
        c.model_config.debug = false;
        c.model_config.provider = Some("cpu".into());
        let recognizer = OfflineRecognizer::create(&c).ok_or_else(|| fail("sherpa-onnx rejected the model files".into()))?;
        Ok(Self { recognizer })
    }
}

impl Transcriber for SherpaTranscriber {
    fn transcribe(&mut self, audio: &[f32]) -> Result<Transcript, String> {
        let stream = self.recognizer.create_stream();
        // The default (6 tokens per second) truncates fast speech and short partial clips.
        stream.set_option("max_tokens_per_second", "15");
        stream.accept_waveform(SAMPLE_RATE as i32, audio);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or("sherpa-onnx returned no result")?;
        let audio_ms = (audio.len() as u64 * 1000 / SAMPLE_RATE as u64) as u32;
        let (tokens, quality) = map_token_timestamps(&result.tokens, result.timestamps.as_deref(), audio_ms);
        Ok(Transcript { tokens, quality })
    }

    fn quality_when_empty(&self) -> TimestampQuality {
        TimestampQuality::Approximate
    }
}

/// Builds the Sherpa engine selected by `EngineKind::Sherpa`.
pub fn new_backend(cfg: &EngineConfig) -> Result<ReinferenceBackend, SpeechError> {
    let t = SherpaTranscriber::load(cfg)?;
    Ok(ReinferenceBackend::with_transcriber("sherpa", Box::new(t), cfg.partial_interval_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioFrame, FRAME_SAMPLES};
    use crate::speech::contract::check_engine_contract;
    use crate::speech::{SegmentId, SpeechEngine};
    use std::time::Instant;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn approximate_quality_when_model_lacks_word_timestamps() {
        let toks = s(&[" deploy", " ke", " produ", "ction"]);
        let (words, q) = map_token_timestamps(&toks, None, 2000);
        assert_eq!(q, TimestampQuality::Approximate);
        let texts: Vec<&str> = words.iter().map(|w| w.text.expose().as_str()).collect();
        assert_eq!(texts, vec!["deploy", "ke", "production"]);
        assert_eq!(words[0].start_ms, 0);
        assert_eq!(words.last().unwrap().end_ms, 2000);
        assert!(words.windows(2).all(|w| w[0].end_ms == w[1].start_ms), "words tile the clip with no gaps");
        assert!(words.iter().all(|w| w.start_ms <= w.end_ms));
    }

    #[test]
    fn token_timestamps_become_word_times_and_stay_approximate() {
        let toks = s(&[" deploy", " produ", "ction", " now"]);
        let ts = [0.10f32, 0.60, 0.80, 1.40];
        let (words, q) = map_token_timestamps(&toks, Some(&ts), 2000);
        assert_eq!(q, TimestampQuality::Approximate, "7.4: derived from token times");
        let got: Vec<(String, u32, u32)> = words.iter().map(|w| (w.text.expose().clone(), w.start_ms, w.end_ms)).collect();
        assert_eq!(got, vec![("deploy".into(), 100, 600), ("production".into(), 600, 1400), ("now".into(), 1400, 2000)]);
    }

    #[test]
    fn sentencepiece_markers_and_special_tokens() {
        let toks = s(&["<|id|>", "\u{2581}halo", "\u{2581}dun", "ia", ".", "[_TT_5]", " "]);
        let (words, _) = map_token_timestamps(&toks, None, 1000);
        let texts: Vec<&str> = words.iter().map(|w| w.text.expose().as_str()).collect();
        assert_eq!(texts, vec!["halo", "dunia."]);
    }

    #[test]
    fn a_lone_space_token_separates_words_for_character_level_models() {
        let toks = s(&["h", "a", "l", "o", " ", "d", "u", "n", "i", "a", "\u{2581}", "k", "i", "t", "a"]);
        let (words, _) = map_token_timestamps(&toks, None, 1500);
        let texts: Vec<&str> = words.iter().map(|w| w.text.expose().as_str()).collect();
        assert_eq!(texts, vec!["halo", "dunia", "kita"]);
        // A space at the very start or end, or twice in a row, makes no empty word.
        let (w2, _) = map_token_timestamps(&s(&[" ", "a", " ", " ", "b", " "]), None, 100);
        assert_eq!(w2.iter().map(|w| w.text.expose().as_str()).collect::<Vec<_>>(), vec!["a", "b"]);
    }

    #[test]
    fn mismatched_timestamp_length_falls_back_to_even_split() {
        let toks = s(&[" a", " b"]);
        let (words, q) = map_token_timestamps(&toks, Some(&[0.5]), 1000);
        assert_eq!(q, TimestampQuality::Approximate);
        assert_eq!((words[0].start_ms, words[1].start_ms), (0, 500));
    }

    #[test]
    fn empty_and_blank_tokens_give_no_words() {
        assert!(map_token_timestamps(&[], None, 1000).0.is_empty());
        assert!(map_token_timestamps(&s(&[" ", "<|endoftext|>"]), None, 1000).0.is_empty());
    }

    struct Stub;
    impl Transcriber for Stub {
        fn transcribe(&mut self, audio: &[f32]) -> Result<Transcript, String> {
            let ms = (audio.len() as u64 * 1000 / 16_000) as u32;
            let (tokens, quality) = map_token_timestamps(&s(&[" halo", " dunia"]), None, ms);
            Ok(Transcript { tokens, quality })
        }
        fn quality_when_empty(&self) -> TimestampQuality {
            TimestampQuality::Approximate
        }
    }

    #[test]
    fn exactly_one_final_per_segment() {
        let mut e = ReinferenceBackend::with_transcriber("sherpa", Box::new(Stub), 500);
        assert_eq!(check_engine_contract(&mut e, &[(SegmentId(1), 80), (SegmentId(2), 2), (SegmentId(3), 40)]), Ok(()));
        // Every hypothesis carries the quality the transcriber reported.
        e.begin_segment(SegmentId(9)).unwrap();
        let f = AudioFrame { samples: [0.0; FRAME_SAMPLES], seq: 1, captured_at: Instant::now() };
        e.push_frame(SegmentId(9), &f).unwrap();
        assert_eq!(e.end_segment(SegmentId(9)).unwrap().timestamp_quality, TimestampQuality::Approximate);
    }

    fn tmp_dir(name: &str, files: &[&str], dirs: &[&str]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ok-sherpa-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in files {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        for x in dirs {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        d
    }

    #[test]
    fn layout_is_detected_from_the_files() {
        let w = tmp_dir("w", &["tiny-encoder.onnx", "tiny-encoder.int8.onnx", "tiny-decoder.onnx", "tiny-tokens.txt"], &[]);
        match detect_layout(&w).unwrap() {
            Layout::Whisper { encoder, tokens, .. } => {
                assert!(encoder.to_string_lossy().contains("int8"), "the int8 export is preferred");
                assert!(tokens.ends_with("tiny-tokens.txt"));
            }
            other => panic!("{other:?}"),
        }
        let q = tmp_dir("q", &["conv_frontend.onnx", "encoder.int8.onnx", "decoder.int8.onnx"], &["tokenizer"]);
        assert!(matches!(detect_layout(&q).unwrap(), Layout::Qwen3 { .. }));
        let o = tmp_dir("o", &["model.int8.onnx", "tokens.txt"], &[]);
        assert!(matches!(detect_layout(&o).unwrap(), Layout::OmniCtc { .. }));
        let no_tok = tmp_dir("qn", &["conv_frontend.onnx", "encoder.int8.onnx", "decoder.int8.onnx"], &[]);
        assert!(detect_layout(&no_tok).unwrap_err().contains("tokenizer"));
        assert!(detect_layout(&tmp_dir("empty", &[], &[])).unwrap_err().contains("encoder"));
    }

    #[test]
    fn missing_or_incomplete_model_directory_reports_its_path() {
        let missing = EngineConfig::new(crate::speech::EngineKind::Sherpa, "models/sherpa/nope");
        match new_backend(&missing) {
            Err(SpeechError::ModelLoadFailed { path, .. }) => assert!(path.ends_with("nope")),
            other => panic!("unexpected {:?}", other.err()),
        }
        let empty = std::env::temp_dir().join("openkinetic-empty-sherpa-dir");
        std::fs::create_dir_all(&empty).unwrap();
        match new_backend(&EngineConfig::new(crate::speech::EngineKind::Sherpa, &empty)) {
            Err(SpeechError::ModelLoadFailed { reason, .. }) => assert!(reason.contains("encoder")),
            other => panic!("unexpected {:?}", other.err()),
        }
    }
}
