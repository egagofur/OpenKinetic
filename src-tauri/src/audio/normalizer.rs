//! Converts any device format to mono float32 at 16 kHz in fixed 512-sample frames (Requirement 3.1, 3.2).

use std::time::Instant;

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

use super::{AudioFrame, DeviceFormat, FRAME_SAMPLES, SAMPLE_RATE};

const TARGET_CHUNK_IN: usize = 1024;

pub struct Normalizer {
    fmt: DeviceFormat,
    resampler: Option<Fft<f32>>,
    in_chunk: usize,
    mono_in: Vec<f32>,
    resample_out: Vec<f32>,
    pending: Vec<f32>,
    next_seq: u64,
}

impl Normalizer {
    pub fn new(fmt: DeviceFormat) -> Self {
        let mut n = Self {
            fmt,
            resampler: None,
            in_chunk: 0,
            mono_in: Vec::new(),
            resample_out: Vec::new(),
            pending: Vec::with_capacity(FRAME_SAMPLES * 4),
            next_seq: 0,
        };
        n.configure(fmt);
        n
    }

    fn configure(&mut self, fmt: DeviceFormat) {
        self.fmt = fmt;
        self.mono_in.clear();
        if fmt.sample_rate == SAMPLE_RATE {
            self.resampler = None;
            self.in_chunk = 0;
            return;
        }
        let r = Fft::<f32>::new(fmt.sample_rate as usize, SAMPLE_RATE as usize, TARGET_CHUNK_IN, 1, 1, FixedSync::Input)
            .expect("valid sample rates");
        self.in_chunk = r.input_frames_next();
        self.resample_out = vec![0.0; r.output_frames_max()];
        self.mono_in.reserve(self.in_chunk * 2);
        self.resampler = Some(r);
    }

    /// Switches format mid-stream (Requirement 3.2). Output keeps its sequence numbering;
    /// samples buffered inside the old resampler (under one chunk) are discarded.
    pub fn reconfigure(&mut self, fmt: DeviceFormat) {
        if fmt != self.fmt {
            self.configure(fmt);
        }
    }

    pub fn process(&mut self, interleaved: &[f32], out: &mut Vec<AudioFrame>) {
        self.process_at(interleaved, Instant::now(), out);
    }

    pub fn process_at(&mut self, interleaved: &[f32], captured_at: Instant, out: &mut Vec<AudioFrame>) {
        let ch = self.fmt.channels.max(1) as usize;
        let inv = 1.0 / ch as f32;
        if self.resampler.is_none() {
            for frame in interleaved.chunks_exact(ch) {
                self.pending.push(frame.iter().sum::<f32>() * inv);
            }
        } else {
            for frame in interleaved.chunks_exact(ch) {
                self.mono_in.push(frame.iter().sum::<f32>() * inv);
            }
            while self.mono_in.len() >= self.in_chunk {
                let r = self.resampler.as_mut().expect("resampler present");
                let input = InterleavedSlice::new(&self.mono_in[..self.in_chunk], 1, self.in_chunk).expect("input size");
                let out_cap = self.resample_out.len();
                let mut output = InterleavedSlice::new_mut(&mut self.resample_out, 1, out_cap).expect("output size");
                let (consumed, produced) = r.process_into_buffer(&input, &mut output, None).expect("resample");
                self.pending.extend_from_slice(&self.resample_out[..produced]);
                self.mono_in.drain(..consumed);
            }
        }
        while self.pending.len() >= FRAME_SAMPLES {
            let mut samples = [0.0f32; FRAME_SAMPLES];
            samples.copy_from_slice(&self.pending[..FRAME_SAMPLES]);
            self.pending.drain(..FRAME_SAMPLES);
            self.next_seq += 1;
            out.push(AudioFrame { samples, seq: self.next_seq, captured_at });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sine(rate: u32, channels: u16, secs: f32, hz: f32, amp: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        let mut v = Vec::with_capacity(n * channels as usize);
        for i in 0..n {
            let s = amp * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin();
            for _ in 0..channels {
                v.push(s);
            }
        }
        v
    }

    fn run(fmt: DeviceFormat, data: &[f32], block: usize) -> Vec<AudioFrame> {
        let mut n = Normalizer::new(fmt);
        let mut out = Vec::new();
        for chunk in data.chunks(block * fmt.channels as usize) {
            n.process(chunk, &mut out);
        }
        out
    }

    fn rms(frames: &[AudioFrame]) -> f32 {
        let (mut sum, mut cnt) = (0.0f64, 0usize);
        for f in frames {
            for s in f.samples {
                sum += (s as f64) * (s as f64);
                cnt += 1;
            }
        }
        (sum / cnt as f64).sqrt() as f32
    }

    #[test]
    fn normalizer_outputs_fixed_frames_for_any_rate_and_channels() {
        for rate in [8_000u32, 16_000, 22_050, 32_000, 44_100, 48_000, 96_000] {
            for channels in [1u16, 2, 6] {
                let fmt = DeviceFormat { sample_rate: rate, channels };
                let data = sine(rate, channels, 2.0, 440.0, 0.5);
                let frames = run(fmt, &data, 480);
                let expected = (2.0 * 16_000.0 / FRAME_SAMPLES as f32) as usize;
                assert!(
                    frames.len() + 6 >= expected && frames.len() <= expected,
                    "{rate} Hz x{channels}: got {} frames, expected about {expected}",
                    frames.len()
                );
                for (i, f) in frames.iter().enumerate() {
                    assert_eq!(f.seq, i as u64 + 1, "seq gapless");
                    assert!(f.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                }
                // 440 Hz sine of amplitude 0.5 has RMS 0.354. Skip the resampler warm-up frames.
                let steady = &frames[frames.len().min(8)..];
                let r = rms(steady);
                assert!((r - 0.354).abs() < 0.03, "{rate} Hz x{channels}: rms {r}");
            }
        }
    }

    #[test]
    fn stereo_downmix_averages_channels() {
        let fmt = DeviceFormat { sample_rate: 16_000, channels: 2 };
        let mut data = Vec::new();
        for _ in 0..FRAME_SAMPLES {
            data.push(1.0);
            data.push(0.0);
        }
        let frames = run(fmt, &data, FRAME_SAMPLES);
        assert_eq!(frames.len(), 1);
        assert!(frames[0].samples.iter().all(|s| (*s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn normalizer_survives_rate_change_mid_stream() {
        let mut n = Normalizer::new(DeviceFormat { sample_rate: 48_000, channels: 2 });
        let mut out = Vec::new();
        n.process(&sine(48_000, 2, 1.0, 440.0, 0.5), &mut out);
        let before = out.len();
        assert!(before > 0);
        n.reconfigure(DeviceFormat { sample_rate: 44_100, channels: 1 });
        n.process(&sine(44_100, 1, 1.0, 440.0, 0.5), &mut out);
        assert!(out.len() > before + 20, "output continues after the change");
        for (i, f) in out.iter().enumerate() {
            assert_eq!(f.seq, i as u64 + 1);
            assert!(f.samples.iter().all(|s| s.is_finite()));
        }
    }

    proptest! {
        // Any block size, including tiny ones, must produce the same number of frames as one big block.
        #[test]
        fn block_size_does_not_change_frame_count(block in 1usize..4000) {
            let fmt = DeviceFormat { sample_rate: 48_000, channels: 2 };
            let data = sine(48_000, 2, 1.0, 300.0, 0.4);
            let whole = run(fmt, &data, 48_000).len();
            let split = run(fmt, &data, block).len();
            prop_assert_eq!(whole, split);
        }
    }
}
