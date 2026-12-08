//! Lists input devices and measures the level of each channel of the default input for a few seconds.
//! Values are levels only (RMS and peak in dBFS); no audio is stored.
//!
//!   cargo run --example mic_probe -- [seconds]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-9).log10()
}

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.description().ok()).map(|d| d.name().to_string());
    println!("Perangkat input:");
    for d in host.input_devices().expect("list devices") {
        let name = d.description().map(|x| x.name().to_string()).unwrap_or_default();
        let cfg = d.default_input_config().map(|c| format!("{} ch, {} Hz", c.channels(), c.sample_rate())).unwrap_or_else(|e| format!("({e})"));
        println!("  {} {name}: {cfg}", if Some(&name) == default_name.as_ref() { "*" } else { " " });
    }
    let Some(dev) = host.default_input_device() else { return println!("tidak ada input default") };
    let cfg = dev.default_input_config().expect("config");
    let ch = cfg.channels() as usize;
    println!("\nMengukur '{}' selama {secs} detik ({ch} kanal, {} Hz)...", default_name.unwrap_or_default(), cfg.sample_rate());
    let acc: Arc<Mutex<Vec<(f64, f64, u64)>>> = Arc::new(Mutex::new(vec![(0.0, 0.0, 0); ch]));
    let a2 = acc.clone();
    let stream = dev
        .build_input_stream(
            &cfg.config(),
            move |data: &[f32], _| {
                let mut a = a2.lock().unwrap();
                for frame in data.chunks_exact(ch) {
                    for (c, s) in frame.iter().enumerate() {
                        let s = *s as f64;
                        a[c].0 += s * s;
                        a[c].1 = a[c].1.max(s.abs());
                        a[c].2 += 1;
                    }
                }
            },
            |e| eprintln!("stream error: {e}"),
            None,
        )
        .expect("open stream (izin Microphone untuk terminal?)");
    stream.play().unwrap();
    std::thread::sleep(Duration::from_secs(secs));
    drop(stream);
    for (i, (sq, peak, n)) in acc.lock().unwrap().iter().enumerate() {
        let rms = (sq / (*n).max(1) as f64).sqrt();
        println!("  kanal {}: RMS {:6.1} dBFS, puncak {:6.1} dBFS ({} sampel)", i + 1, db(rms), db(*peak), n);
    }
}
