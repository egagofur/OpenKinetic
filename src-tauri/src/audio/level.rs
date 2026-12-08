//! Input level for the control panel (Requirement 17.2). Only a number leaves this module, never audio.

use super::AudioFrame;

/// Floor for silence, so the meter has a finite left end.
pub const MIN_DBFS: f32 = -90.0;

/// Root mean square of `samples` in dB relative to full scale, clamped to `MIN_DBFS`..0.
pub fn rms_dbfs(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return MIN_DBFS;
    }
    let mean_sq = samples.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>() / samples.len() as f64;
    ((10.0 * mean_sq.max(1e-12).log10()) as f32).clamp(MIN_DBFS, 0.0)
}

/// Reports one level every `frames_per_report` frames. At 32 ms per frame, 3 frames is 96 ms: about 10.4 Hz.
pub struct LevelMeter {
    frames_per_report: u32,
    sum_sq: f64,
    samples: u64,
    frames: u32,
}

impl LevelMeter {
    pub fn new(frames_per_report: u32) -> Self {
        Self { frames_per_report: frames_per_report.max(1), sum_sq: 0.0, samples: 0, frames: 0 }
    }

    /// Feeds one frame; returns a level when a report is due.
    pub fn push(&mut self, f: &AudioFrame) -> Option<f32> {
        self.sum_sq += f.samples.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>();
        self.samples += f.samples.len() as u64;
        self.frames += 1;
        if self.frames < self.frames_per_report {
            return None;
        }
        let mean = self.sum_sq / self.samples.max(1) as f64;
        self.sum_sq = 0.0;
        self.samples = 0;
        self.frames = 0;
        Some(((10.0 * mean.max(1e-12).log10()) as f32).clamp(MIN_DBFS, 0.0))
    }
}

impl Default for LevelMeter {
    fn default() -> Self {
        Self::new(3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioFrame, FRAME_SAMPLES};
    use std::time::Instant;

    fn frame(v: impl Fn(usize) -> f32) -> AudioFrame {
        let mut samples = [0.0f32; FRAME_SAMPLES];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = v(i);
        }
        AudioFrame { samples, seq: 1, captured_at: Instant::now() }
    }

    #[test]
    fn rms_dbfs_known_values() {
        let sine: Vec<f32> = (0..4800).map(|i| (2.0 * std::f32::consts::PI * 100.0 * i as f32 / 48_000.0).sin()).collect();
        assert!((rms_dbfs(&sine) - (-3.01)).abs() < 0.05, "a full-scale sine is -3.01 dBFS");
        assert!((rms_dbfs(&[0.5; 100]) - (-6.02)).abs() < 0.01);
        assert!(rms_dbfs(&[1.0; 100]).abs() < 1e-4, "full scale is 0 dBFS");
        assert_eq!(rms_dbfs(&[0.0; 100]), MIN_DBFS);
        assert_eq!(rms_dbfs(&[]), MIN_DBFS);
        assert_eq!(rms_dbfs(&[1e-9; 10]), MIN_DBFS, "clamped, never -inf");
        assert!(rms_dbfs(&[3.0; 10]) <= 0.0, "over-range input is clamped to 0");
    }

    #[test]
    fn level_rate_at_least_10hz() {
        let mut m = LevelMeter::default();
        let f = frame(|_| 0.1);
        let reports = (0..100).filter(|_| m.push(&f).is_some()).count();
        // 100 frames = 3.2 s. At least 10 reports per second means at least 32.
        assert!(reports >= 32, "{reports} reports in 3.2 s");
        let period_ms = 3.0 * 32.0;
        assert!(1000.0 / period_ms >= 10.0);
    }

    #[test]
    fn a_report_averages_its_frames() {
        let mut m = LevelMeter::new(2);
        assert!(m.push(&frame(|_| 1.0)).is_none());
        let db = m.push(&frame(|_| 0.0)).unwrap();
        assert!((db - (-3.01)).abs() < 0.05, "half the energy of full scale: {db}");
        assert!(m.push(&frame(|_| 0.0)).is_none() && m.push(&frame(|_| 0.0)).unwrap() == MIN_DBFS, "state resets between reports");
    }
}
