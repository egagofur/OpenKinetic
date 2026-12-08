//! Runs the real Sherpa-ONNX Whisper export on speech from macOS `say`, in the same process as the Silero
//! model (ONNX Runtime via `ort`), to prove the two runtimes coexist.
//! Needs `models/sherpa/sherpa-onnx-whisper-tiny/` and `models/silero_vad.onnx`.
//! Run with `cargo test --test sherpa_real -- --ignored`.

use openkinetic_lib::audio::{AudioFrame, FRAME_SAMPLES};
use openkinetic_lib::speech::{create_engine, EngineConfig, EngineKind, SegmentId, TimestampQuality};
use openkinetic_lib::vad::{SileroModel, SpeechProbability};
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read_wav(path: &std::path::Path) -> Vec<f32> {
    let b = std::fs::read(path).expect("read wav");
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        if &b[i..i + 4] == b"data" {
            let end = (i + 8 + len).min(b.len());
            return b[i + 8..end].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        }
        i += 8 + len + (len & 1);
    }
    panic!("no data chunk");
}

fn frames(audio: &[f32]) -> Vec<AudioFrame> {
    audio
        .chunks(FRAME_SAMPLES)
        .enumerate()
        .map(|(i, c)| {
            let mut samples = [0.0f32; FRAME_SAMPLES];
            samples[..c.len()].copy_from_slice(c);
            AudioFrame { samples, seq: i as u64 + 1, captured_at: Instant::now() }
        })
        .collect()
}

#[test]
#[ignore = "needs the sherpa whisper-tiny export, silero_vad.onnx and macOS `say`"]
fn emits_incremental_partials_and_coexists_with_ort() {
    let wav = std::env::temp_dir().join("openkinetic-say-sherpa.wav");
    assert!(Command::new("say")
        .args(["-v", "Samantha", "-o"])
        .arg(&wav)
        .args(["--file-format=WAVE", "--data-format=LEI16@16000", "Deploy to production right now"])
        .status()
        .unwrap()
        .success());
    let audio = read_wav(&wav);
    let fr = frames(&audio);

    // ONNX Runtime #1 (ort, static) scores the frames.
    let mut silero = SileroModel::load(&root().join("models/silero_vad.onnx")).expect("silero");
    let loud = fr.iter().filter(|f| silero.probability(f).unwrap() > 0.5).count();
    assert!(loud > 5, "silero should hear speech in synthesised speech, heard {loud} frames");

    // ONNX Runtime #2 (sherpa, shared) transcribes the same audio.
    let dir = std::fs::read_dir(root().join("models/sherpa"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.is_dir())
        .expect("model dir under models/sherpa");
    let mut cfg = EngineConfig::new(EngineKind::Sherpa, dir);
    cfg.language = "en".into();
    let mut engine = create_engine(&cfg).expect("sherpa engine");
    let id = SegmentId(1);
    engine.begin_segment(id).unwrap();
    let mut revisions = vec![];
    for f in &fr {
        if let Some(h) = engine.push_frame(id, f).unwrap() {
            assert_eq!(h.timestamp_quality, TimestampQuality::Approximate);
            revisions.push(h.revision);
        }
    }
    let fin = engine.end_segment(id).unwrap();
    assert!(fin.is_final && fin.timestamp_quality == TimestampQuality::Approximate);
    assert!(revisions.len() >= 1, "7.2: incremental partials expected for a multi-second utterance");
    assert!(revisions.windows(2).all(|w| w[0] < w[1]) && revisions.iter().all(|r| *r < fin.revision));
    let words: Vec<_> = fin.tokens.iter().map(|t| (t.text.expose().to_lowercase(), t.start_ms, t.end_ms)).collect();
    assert!(!words.is_empty(), "no words");
    assert!(words.iter().all(|w| w.1 <= w.2));
    assert!(words.windows(2).all(|w| w[0].1 <= w[1].1), "{words:?}");
    let text = words.iter().map(|w| w.0.clone()).collect::<Vec<_>>().join(" ");
    assert!(text.contains("deploy") || text.contains("production"), "transcript shape: {} words", words.len());
}
