//! Transcribes one 16 kHz mono WAV with a chosen backend and prints the words it produced.
//! For checking what a model returns on audio you own.
//!
//!   cargo run --example transcribe_probe -- <whisper|sherpa> <model> <clip.wav>

use openkinetic_lib::audio::{AudioFrame, FRAME_SAMPLES};
use openkinetic_lib::bench::read_wav;
use openkinetic_lib::speech::{create_engine, EngineConfig, EngineKind, SegmentId};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("usage: transcribe_probe <whisper|sherpa> <model> <clip.wav>");
        std::process::exit(2);
    }
    let kind = if a[1] == "sherpa" { EngineKind::Sherpa } else { EngineKind::Whisper };
    let audio = read_wav(std::path::Path::new(&a[3])).expect("read wav");
    let mut cfg = EngineConfig::new(kind, &a[2]);
    cfg.trim_encoder = std::env::var_os("OK_NO_TRIM").is_none();
    let mut engine = create_engine(&cfg).expect("engine");
    let id = SegmentId(1);
    engine.begin_segment(id).unwrap();
    for (i, c) in audio.chunks(FRAME_SAMPLES).enumerate() {
        let mut samples = [0.0f32; FRAME_SAMPLES];
        samples[..c.len()].copy_from_slice(c);
        let _ = engine.push_frame(id, &AudioFrame { samples, seq: i as u64 + 1, captured_at: Instant::now() });
    }
    let fin = engine.end_segment(id).unwrap();
    let words: Vec<String> = fin.tokens.iter().map(|t| format!("{}[{}-{}]", t.text.expose(), t.start_ms, t.end_ms)).collect();
    println!("{} words: {}", words.len(), words.join(" "));
}
