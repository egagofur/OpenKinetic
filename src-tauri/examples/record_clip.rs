//! Records N seconds from an input device to a 16-bit WAV in the device's own format. For building a personal
//! test set; the file stays where you put it and is never uploaded.
//!
//!   cargo run --example record_clip -- <out.wav> [seconds] [device name]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = a.get(1).expect("usage: record_clip <out.wav> [seconds] [device]");
    let secs: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(15);
    let host = cpal::default_host();
    let dev = match a.get(3) {
        Some(name) => host.input_devices().unwrap().find(|d| d.description().map(|x| x.name() == name).unwrap_or(false)).expect("device not found"),
        None => host.default_input_device().expect("no input"),
    };
    let cfg = dev.default_input_config().unwrap();
    let (rate, ch) = (cfg.sample_rate(), cfg.channels());
    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let b2 = buf.clone();
    let stream = dev.build_input_stream(&cfg.config(), move |d: &[f32], _| b2.lock().unwrap().extend_from_slice(d), |e| eprintln!("{e}"), None).unwrap();
    stream.play().unwrap();
    std::thread::sleep(Duration::from_secs(secs));
    drop(stream);
    let s = buf.lock().unwrap();
    let mut w = Vec::with_capacity(44 + s.len() * 2);
    let data_len = (s.len() * 2) as u32;
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&ch.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2 * ch as u32).to_le_bytes());
    w.extend_from_slice(&(2 * ch).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for x in s.iter() {
        w.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(out, w).unwrap();
    println!("wrote {out}: {secs} s, {rate} Hz, {ch} ch");
}
