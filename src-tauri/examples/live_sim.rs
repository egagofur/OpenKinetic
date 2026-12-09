//! Plays a WAV of any rate and channel count through the whole live pipeline (resample, Silero VAD, segmenter,
//! speech engine, reconciler) and prints what a viewer would see over time. For finding out what goes wrong
//! live when a file transcribes fine on its own.
//!
//!   cargo run --release --example live_sim -- <whisper|sherpa> <model> <clip.wav> [speed]

use std::sync::Arc;
use std::time::{Duration, Instant};

use openkinetic_lib::audio::DeviceFormat;
use openkinetic_lib::events::hub::EventHub;
use openkinetic_lib::events::schema::{SubtitlePayload, WordOp};
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::metrics::LatencyProbe;
use openkinetic_lib::pipeline::{Pipeline, PipelineOpts};
use openkinetic_lib::speech::{create_engine, EngineConfig, EngineKind};
use openkinetic_lib::testing::{FormatSource, SourceHandle};
use openkinetic_lib::vad::SileroModel;

/// 16-bit PCM WAV, any rate and channel count. Returns interleaved samples.
fn read_pcm16(path: &str) -> (Vec<f32>, u32, u16) {
    let b = std::fs::read(path).expect("read wav");
    let (mut rate, mut ch, mut data) = (0u32, 0u16, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let body = &b[i + 8..(i + 8 + len).min(b.len())];
        if &b[i..i + 4] == b"fmt " {
            ch = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
        } else if &b[i..i + 4] == b"data" {
            data = Some(body);
        }
        i += 8 + len + (len & 1);
    }
    let d = data.expect("data chunk");
    (d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(), rate, ch)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("usage: live_sim <whisper|sherpa> <model> <clip.wav> [speed]");
        std::process::exit(2);
    }
    let kind = if a[1] == "sherpa" { EngineKind::Sherpa } else { EngineKind::Whisper };
    let speed: f64 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let (samples, rate, ch) = read_pcm16(&a[3]);
    println!("clip: {rate} Hz, {ch} ch, {:.1} s", samples.len() as f64 / (rate as f64 * ch as f64));

    let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../models");
    let vad = SileroModel::load(&models.join("silero_vad.onnx")).expect("silero");
    // Extra options after the speed: beam=N, prompt=TEXT, ctx
    let mut decode = openkinetic_lib::speech::whisper::DecodeOptions::default();
    for opt in a.iter().skip(5) {
        if let Some(v) = opt.strip_prefix("beam=") {
            decode.final_beam = v.parse().expect("beam=N");
        } else if let Some(v) = opt.strip_prefix("prompt=") {
            decode.base_prompt = v.to_string();
        } else if opt == "ctx" {
            decode.carry_context = true;
        }
    }
    let cfg = EngineConfig::new(kind, &a[2]);
    let engine: Box<dyn openkinetic_lib::speech::SpeechEngine> = if kind == EngineKind::Whisper {
        Box::new(openkinetic_lib::speech::whisper::new_backend_with(&cfg, decode).expect("engine"))
    } else {
        create_engine(&cfg).expect("engine")
    };
    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 4096);
    let mut sub = hub.subscribe();
    let handle = SourceHandle::default();
    let opts = PipelineOpts::new(Box::new(FormatSource(handle.clone(), DeviceFormat { sample_rate: rate, channels: ch })), Box::new(vad), engine);
    let session = Pipeline::start(opts, hub, Arc::new(LatencyProbe::new())).expect("start");

    let t0 = Instant::now();
    let mut screen: std::collections::BTreeMap<(u64, u32), (String, bool)> = Default::default();
    let mut last = String::new();
    let render = |screen: &std::collections::BTreeMap<(u64, u32), (String, bool)>| {
        screen.values().map(|(t, c)| if *c { t.clone() } else { format!("~{t}") }).collect::<Vec<_>>().join(" ")
    };
    let mut drain = |screen: &mut std::collections::BTreeMap<(u64, u32), (String, bool)>, last: &mut String| {
        while let Some(e) = sub.try_recv() {
            if let SubtitlePayload::Word(w) = e.payload {
                let k = (w.segment_id, w.index);
                match w.op {
                    WordOp::Add | WordOp::Replace => {
                        screen.insert(k, (w.text.unwrap_or_default(), false));
                    }
                    WordOp::Commit => {
                        screen.insert(k, (w.text.unwrap_or_default(), true));
                    }
                    WordOp::Remove => {
                        screen.remove(&k);
                    }
                }
                let now = render(screen);
                if now != *last {
                    println!("[{:5.1}s] {now}", t0.elapsed().as_secs_f64());
                    *last = now;
                }
            }
        }
    };

    // Feed in 10 ms blocks at `speed` times real time, then a second of silence so the last segment closes.
    let block = (rate as usize / 100) * ch as usize;
    for chunk in samples.chunks(block) {
        handle.push(chunk);
        std::thread::sleep(Duration::from_secs_f64(0.01 / speed));
        drain(&mut screen, &mut last);
    }
    handle.push(&vec![0.0; rate as usize * ch as usize * 2]);
    let deadline = Instant::now() + Duration::from_secs(40);
    while Instant::now() < deadline && screen.values().any(|(_, c)| !*c) || Instant::now() < t0 + Duration::from_secs_f64(samples.len() as f64 / (rate as f64 * ch as f64 * speed) + 3.0) {
        drain(&mut screen, &mut last);
        std::thread::sleep(Duration::from_millis(50));
    }
    session.stop();
    drain(&mut screen, &mut last);
    println!("final: {}", render(&screen));
}
