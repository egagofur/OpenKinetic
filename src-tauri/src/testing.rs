//! Test doubles for headless pipelines. No hardware, no model files.
//! Compiled into the library so integration tests and the session manager tests share one set.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::audio::{AudioError, AudioFrame, AudioSource, DeviceFormat, RawProducer, SourceKind, FRAME_SAMPLES};
use crate::vad::{SpeechProbability, VadError};

/// Lets a test push audio into a running pipeline and trigger failures.
#[derive(Clone, Default)]
pub struct SourceHandle {
    pub producer: Arc<Mutex<Option<RawProducer>>>,
    pub lose_device: Arc<AtomicBool>,
    pub stopped: Arc<AtomicBool>,
}

impl SourceHandle {
    pub fn push(&self, samples: &[f32]) {
        self.producer.lock().unwrap().as_ref().expect("source started").push_slice(samples);
    }
}

pub struct FakeSource(pub SourceHandle);

impl AudioSource for FakeSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Mic
    }
    fn start(&mut self, out: RawProducer) -> Result<DeviceFormat, AudioError> {
        *self.0.producer.lock().unwrap() = Some(out);
        Ok(DeviceFormat { sample_rate: 16_000, channels: 1 })
    }
    fn stop(&mut self) {
        self.0.stopped.store(true, Ordering::SeqCst);
    }
    fn poll_error(&mut self) -> Option<AudioError> {
        self.0.lose_device.swap(false, Ordering::SeqCst).then_some(AudioError::DeviceLost)
    }
}

/// Loud frames count as speech.
pub struct AmplitudeVad;

impl SpeechProbability for AmplitudeVad {
    fn probability(&mut self, f: &AudioFrame) -> Result<f32, VadError> {
        let rms = (f.samples.iter().map(|s| s * s).sum::<f32>() / FRAME_SAMPLES as f32).sqrt();
        Ok(if rms > 0.05 { 0.9 } else { 0.0 })
    }
}

pub fn tone(frames: usize) -> Vec<f32> {
    (0..frames * FRAME_SAMPLES).map(|i| 0.4 * (i as f32 * 0.2).sin()).collect()
}

/// Like `FakeSource` but reports an arbitrary device format, so the resampler and downmix are exercised.
pub struct FormatSource(pub SourceHandle, pub DeviceFormat);

impl AudioSource for FormatSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Mic
    }
    fn start(&mut self, out: RawProducer) -> Result<DeviceFormat, AudioError> {
        *self.0.producer.lock().unwrap() = Some(out);
        Ok(self.1)
    }
    fn stop(&mut self) {
        self.0.stopped.store(true, Ordering::SeqCst);
    }
}
