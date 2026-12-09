//! Whisper.cpp backend (Requirement 6): word grouping and the model call. Scheduling lives in `reinference`.

use super::reinference::{ReinferenceBackend, Transcriber, Transcript};
use super::{EngineConfig, SpeechError, TimestampQuality, Token};

/// One sub-word token as the decoder reports it. Times are in centiseconds from the start of the audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawToken {
    pub text: String,
    pub t0_cs: i64,
    pub t1_cs: i64,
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

/// Builds the Whisper engine selected by `EngineKind::Whisper`.
pub fn new_backend(cfg: &EngineConfig) -> Result<ReinferenceBackend, SpeechError> {
    new_backend_with(cfg, DecodeOptions::live(&cfg.language))
}

pub fn new_backend_with(cfg: &EngineConfig, decode: DecodeOptions) -> Result<ReinferenceBackend, SpeechError> {
    let t = WhisperTranscriber::load(cfg)?.with_decode(decode);
    Ok(ReinferenceBackend::with_transcriber("whisper", Box::new(t), cfg.partial_interval_ms))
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

/// Segments whisper itself rates as more likely silence than speech are dropped.
const NO_SPEECH_DROP: f32 = 0.6;

/// Phrases whisper is known to produce from silence or noise, after normalisation (lower case, no punctuation).
/// A hypothesis made of nothing else is dropped. Real speech that is only "terima kasih" is lost, which is the
/// lesser evil next to a caption that thanks the viewer every time the speaker breathes.
const HALLUCINATIONS: [&str; 10] = [
    "terima kasih",
    "terima kasih telah menonton",
    "terima kasih sudah menonton",
    "terima kasih atas perhatiannya",
    "sampai jumpa",
    "sampai jumpa di video berikutnya",
    "jangan lupa subscribe",
    "subtitle by",
    "thank you",
    "thanks for watching",
];

fn normalise(t: &str) -> String {
    t.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True when the words are nothing but a known whisper hallucination.
pub fn is_hallucination(words: &[Token]) -> bool {
    if words.is_empty() || words.len() > 8 {
        return false;
    }
    let text = normalise(&words.iter().map(|t| t.text.expose().as_str()).collect::<Vec<_>>().join(" "));
    HALLUCINATIONS.contains(&text.as_str())
}

/// Longest run of words at the start of a hypothesis that is checked against the end of the carried context.
const MAX_ECHO_WORDS: usize = 4;

/// Drops words at the start of `words` that only repeat the end of `previous`, the context fed to the decode.
/// With carried context, whisper often "continues" the prompt on a short or quiet clip, so the last word of the
/// previous sentence shows up again at the start of the next ("Hello guys" then "guys"). Someone who really
/// repeats their last word across a pause loses that one repeat, which reads better than a stutter on every pause.
pub fn strip_context_echo(previous: &str, mut words: Vec<Token>) -> Vec<Token> {
    let prev: Vec<String> = normalise(previous).split_whitespace().map(String::from).collect();
    let keys: Vec<String> = words.iter().map(|t| normalise(t.text.expose())).collect();
    let max = MAX_ECHO_WORDS.min(prev.len()).min(keys.len());
    let overlap = (1..=max).rev().find(|&n| keys[..n] == prev[prev.len() - n..]).unwrap_or(0);
    words.drain(..overlap);
    words
}

pub struct WhisperTranscriber {
    state: whisper_rs::WhisperState,
    language: String,
    threads: i32,
    trim_encoder: bool,
    decode: DecodeOptions,
    /// Text of the last final hypothesis, fed to the next decode as context. Memory only, never logged, and
    /// dropped with the engine at the end of the session (Requirement 13.3).
    previous: String,
}

/// Decoder settings that trade speed for accuracy. Chosen with `okbench` and the live replay; see
/// `docs/benchmarks.md`.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodeOptions {
    /// Beam width for the final decode of a segment. 1 is greedy. Partials are always greedy.
    pub final_beam: i32,
    /// Fixed text placed before every decode. Biases spelling towards Indonesian and the technical terms
    /// people use in captions.
    pub base_prompt: String,
    /// Also prepend the end of the previous final so short segments ("tes tes") inherit the language.
    pub carry_context: bool,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self { final_beam: 1, base_prompt: String::new(), carry_context: false }
    }
}

/// Fixed context for Indonesian captions with English technical terms.
pub const INDONESIAN_PROMPT: &str = "Transkripsi percakapan dalam Bahasa Indonesia. Istilah teknis: caption, deploy, production, live, OBS, mic.";

impl DecodeOptions {
    /// What live sessions use. On a real 20 s recording from a built-in microphone this turned
    /// "des des des Hello?" into "Tis, tis, tis. Halo?" and recovered "Hasil" and "Selesai"; on the TTS set it
    /// kept WER at 7.1% and lowered revisions per word from 0.54 to 0.46. Beam search gave no gain on either.
    pub fn live(language: &str) -> Self {
        Self { final_beam: 1, base_prompt: if language == "id" { INDONESIAN_PROMPT.into() } else { String::new() }, carry_context: true }
    }
}

/// Last `max_chars` characters of `text`, starting at a word boundary.
pub fn tail_words(text: &str, max_chars: usize) -> &str {
    if text.chars().count() <= max_chars {
        return text;
    }
    let start = text.char_indices().rev().nth(max_chars - 1).map_or(0, |(i, _)| i);
    let rest = &text[start..];
    rest.find(' ').map_or(rest, |sp| &rest[sp + 1..])
}

/// Encoder frames for `samples` of 16 kHz audio: 50 per second, plus two seconds of slack, within whisper's
/// 30 s (1500 frame) window. Whisper pads every clip to 30 s by default, which makes a 2 s partial cost as
/// much as a 30 s one.
/// Trimming was checked on tiny, base and small (encoder width 384, 512, 768). On large-v3-turbo it turns the
/// transcript into garbage (125% WER on the smoke set), so wider encoders keep whisper's padded window.
pub fn trim_supported(audio_state: i32) -> bool {
    audio_state <= 768
}

pub fn audio_ctx_for(samples: usize) -> i32 {
    let frames = (samples as f64 / 16_000.0 * 50.0).ceil() as i32 + 100;
    frames.clamp(256, 1500)
}

impl WhisperTranscriber {
    pub fn load(cfg: &EngineConfig) -> Result<Self, SpeechError> {
        silence_native_logs();
        let fail = |reason: String| SpeechError::ModelLoadFailed { path: cfg.model_path.clone(), reason };
        let path = cfg.model_path.to_str().ok_or_else(|| fail("path is not valid UTF-8".into()))?;
        let ctx = whisper_rs::WhisperContext::new_with_params(path, whisper_rs::WhisperContextParameters::default())
            .map_err(|e| fail(e.to_string()))?;
        let trim_encoder = cfg.trim_encoder && trim_supported(ctx.model_n_audio_state());
        let state = ctx.create_state().map_err(|e| fail(e.to_string()))?;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32;
        Ok(Self { state, language: cfg.language.clone(), threads, trim_encoder, decode: DecodeOptions::default(), previous: String::new() })
    }

    pub fn with_decode(mut self, decode: DecodeOptions) -> Self {
        self.decode = decode;
        self
    }

    fn prompt(&self) -> String {
        let ctx = if self.decode.carry_context { tail_words(&self.previous, 160) } else { "" };
        match (self.decode.base_prompt.is_empty(), ctx.is_empty()) {
            (true, true) => String::new(),
            (false, true) => self.decode.base_prompt.clone(),
            (true, false) => ctx.to_string(),
            (false, false) => format!("{} {ctx}", self.decode.base_prompt),
        }
    }

    fn run(&mut self, audio: &[f32], beam: i32) -> Result<Transcript, String> {
        use whisper_rs::{FullParams, SamplingStrategy};
        let strategy = if beam > 1 { SamplingStrategy::BeamSearch { beam_size: beam, patience: -1.0 } } else { SamplingStrategy::Greedy { best_of: 1 } };
        let prompt = self.prompt();
        let mut params = FullParams::new(strategy);
        if !prompt.is_empty() {
            params.set_initial_prompt(&prompt);
        }

        params.set_language(Some(&self.language));
        params.set_n_threads(self.threads);
        params.set_translate(false);
        params.set_no_context(true);
        params.set_single_segment(true);
        params.set_token_timestamps(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_no_speech_thold(NO_SPEECH_DROP);
        if self.trim_encoder {
            params.set_audio_ctx(audio_ctx_for(audio.len()));
        }
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        self.state.full(params, audio).map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for segment in self.state.as_iter() {
            // Whisper invents stock phrases ("Terima kasih telah menonton") over breaths and room noise.
            // It also says how likely a segment is to be no speech at all; trust it.
            if segment.no_speech_probability() > NO_SPEECH_DROP {
                continue;
            }
            for i in 0..segment.n_tokens() {
                let Some(tok) = segment.get_token(i) else { continue };
                let text = tok.to_str_lossy().map_err(|e| e.to_string())?.into_owned();
                let d = tok.token_data();
                out.push(RawToken { text, t0_cs: d.t0, t1_cs: d.t1 });
            }
        }
        let tokens = group_tokens(&out);
        let tokens = if is_hallucination(&tokens) { Vec::new() } else { tokens };
        let tokens = if self.decode.carry_context { strip_context_echo(&self.previous, tokens) } else { tokens };
        Ok(Transcript { tokens, quality: TimestampQuality::Word })
    }
}

impl Transcriber for WhisperTranscriber {
    fn transcribe(&mut self, audio: &[f32]) -> Result<Transcript, String> {
        self.run(audio, 1)
    }

    fn transcribe_final(&mut self, audio: &[f32]) -> Result<Transcript, String> {
        let t = self.run(audio, self.decode.final_beam)?;
        if !t.tokens.is_empty() {
            let text = t.tokens.iter().map(|w| w.text.expose().as_str()).collect::<Vec<_>>().join(" ");
            self.previous = format!("{} {text}", tail_words(&self.previous, 200)).trim().to_string();
        }
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: &str, a: i64, b: i64) -> RawToken {
        RawToken { text: text.into(), t0_cs: a, t1_cs: b }
    }

    fn toks(text: &str) -> Vec<Token> {
        text.split_whitespace().map(|w| Token::new(w, 0, 1)).collect()
    }

    fn joined(t: &[Token]) -> String {
        t.iter().map(|w| w.text.expose().as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn context_echo_at_the_start_is_dropped() {
        assert_eq!(joined(&strip_context_echo("halo Hello guys", toks("guys"))), "");
        assert_eq!(joined(&strip_context_echo("halo Hello guys.", toks("Guys, apa kabar"))), "apa kabar");
        assert_eq!(joined(&strip_context_echo("kita deploy ke production", toks("ke production sekarang"))), "sekarang");
        // Only the start is checked, and only against the end of the context.
        assert_eq!(joined(&strip_context_echo("halo Hello guys", toks("apa kabar guys"))), "apa kabar guys");
        assert_eq!(joined(&strip_context_echo("halo Hello guys", toks("Hello lagi"))), "Hello lagi");
        assert_eq!(joined(&strip_context_echo("", toks("halo"))), "halo");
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
    fn live_decode_uses_the_indonesian_prompt_only_for_indonesian() {
        assert_eq!(DecodeOptions::live("id").base_prompt, INDONESIAN_PROMPT);
        assert!(DecodeOptions::live("en").base_prompt.is_empty());
        assert!(DecodeOptions::live("id").carry_context);
        assert!(!INDONESIAN_PROMPT.contains("Terima kasih"), "a prompt must not seed a known hallucination");
    }

    #[test]
    fn tail_words_cuts_at_a_word_boundary() {
        assert_eq!(tail_words("halo dunia", 50), "halo dunia");
        assert_eq!(tail_words("satu dua tiga empat", 9), "empat");
        assert_eq!(tail_words("satu dua tiga empat", 11), "tiga empat");
        assert_eq!(tail_words("áéí óú", 3), "óú", "counts characters, not bytes");
    }

    #[test]
    fn stock_phrases_alone_are_hallucinations_but_inside_speech_they_are_kept() {
        let w = |s: &str| s.split(' ').map(|x| Token::new(x, 0, 1)).collect::<Vec<_>>();
        assert!(is_hallucination(&w("Terima kasih.")));
        assert!(is_hallucination(&w("Terima kasih telah menonton!")));
        assert!(is_hallucination(&w("Thank you.")));
        assert!(!is_hallucination(&w("Terima kasih atas waktunya, kita lanjut ke deploy")));
        assert!(!is_hallucination(&w("Deploy ke production")));
        assert!(!is_hallucination(&[]));
    }

    #[test]
    fn trimming_is_limited_to_the_encoder_widths_that_were_checked() {
        assert!([384, 512, 768].iter().all(|w| trim_supported(*w)));
        assert!(![1024, 1280].iter().any(|w| trim_supported(*w)), "medium is unchecked, large breaks");
    }

    #[test]
    fn audio_ctx_follows_the_audio_length_within_whispers_window() {
        assert_eq!(audio_ctx_for(0), 256);
        assert_eq!(audio_ctx_for(16_000 * 2), 256, "2 s of audio is 100 frames + 100 slack, floored at 256");
        assert_eq!(audio_ctx_for(16_000 * 10), 600);
        assert_eq!(audio_ctx_for(16_000 * 29), 1500, "never above the 30 s window");
        assert_eq!(audio_ctx_for(16_000 * 60), 1500);
    }

    #[test]
    fn negative_or_reversed_times_never_break_the_token_contract() {
        let words = group_tokens(&[raw(" a", -5, -9), raw(" b", 30, 10)]);
        assert!(words.iter().all(|t| t.start_ms <= t.end_ms));
    }

    #[test]
    fn missing_model_is_model_load_failed_with_path() {
        let cfg = EngineConfig::new(crate::speech::EngineKind::Whisper, "models/definitely-missing.bin");
        match new_backend(&cfg) {
            Err(SpeechError::ModelLoadFailed { path, .. }) => assert!(path.ends_with("definitely-missing.bin")),
            other => panic!("expected ModelLoadFailed, got {:?}", other.err()),
        }
    }
}
