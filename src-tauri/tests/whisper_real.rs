//! Runs the real Whisper model on speech synthesised by macOS `say`. Needs `models/ggml-tiny.bin`
//! (or set OK_WHISPER_MODEL). Run with `cargo test --test whisper_real -- --ignored`.

use openkinetic_lib::audio::{AudioFrame, FRAME_SAMPLES};
use openkinetic_lib::speech::{create_engine, EngineConfig, EngineKind, SegmentId};
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

fn model() -> PathBuf {
    std::env::var("OK_WHISPER_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/ggml-tiny.bin"))
}

/// 16 kHz mono 16-bit WAV to f32 samples.
fn read_wav(path: &std::path::Path) -> Vec<f32> {
    let b = std::fs::read(path).expect("read wav");
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        if id == b"data" {
            let end = (i + 8 + len).min(b.len());
            return b[i + 8..end].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        }
        i += 8 + len + (len & 1);
    }
    panic!("no data chunk");
}

#[test]
#[ignore = "needs models/ggml-tiny.bin and macOS `say`"]
fn word_timestamps_present() {
    let wav = std::env::temp_dir().join("openkinetic-say.wav");
    let status = Command::new("say")
        .args(["-v", "Samantha", "-o"])
        .arg(&wav)
        .args(["--file-format=WAVE", "--data-format=LEI16@16000", "Deploy to production right now"])
        .status()
        .expect("run say");
    assert!(status.success());
    let audio = read_wav(&wav);
    assert!(audio.len() > 16_000, "synthesised audio too short");

    let mut cfg = EngineConfig::new(EngineKind::Whisper, model());
    cfg.language = "en".into();
    let mut engine = create_engine(&cfg).expect("load model");
    let id = SegmentId(1);
    engine.begin_segment(id).unwrap();
    let mut partials = 0;
    let mut revisions = vec![];
    for (i, chunk) in audio.chunks(FRAME_SAMPLES).enumerate() {
        let mut samples = [0.0f32; FRAME_SAMPLES];
        samples[..chunk.len()].copy_from_slice(chunk);
        let f = AudioFrame { samples, seq: i as u64 + 1, captured_at: Instant::now() };
        if let Some(h) = engine.push_frame(id, &f).unwrap() {
            partials += 1;
            revisions.push(h.revision);
        }
    }
    let fin = engine.end_segment(id).unwrap();
    assert!(fin.is_final);
    assert!(revisions.iter().all(|r| *r < fin.revision) && revisions.windows(2).all(|w| w[0] < w[1]));
    assert!(partials >= 1, "expected at least one partial for a multi-second utterance");

    let words: Vec<_> = fin.tokens.iter().map(|t| (t.text.expose().to_lowercase(), t.start_ms, t.end_ms)).collect();
    assert!(!words.is_empty(), "model returned no words");
    assert!(words.iter().all(|(_, s, e)| s <= e), "start must not exceed end");
    assert!(words.windows(2).all(|w| w[0].1 <= w[1].1), "word starts must not go backwards: {words:?}");
    assert!(words.last().unwrap().2 > words[0].1, "timestamps must advance: {words:?}");
    let text = words.iter().map(|w| w.0.as_str()).collect::<Vec<_>>().join(" ");
    assert!(text.contains("deploy") || text.contains("production"), "unexpected transcript shape (length only): {} words", words.len());
}
