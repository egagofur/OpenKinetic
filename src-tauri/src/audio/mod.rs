//! Audio capture types. Callbacks only copy into pre-sized buffers (Requirement 3.5);
//! downmix, resampling and framing happen on the Normalizer thread.

pub mod level;
pub mod loopback;
pub mod microphone;
pub mod normalizer;

use crossbeam_queue::ArrayQueue;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::error::AppError;

pub const SAMPLE_RATE: u32 = 16_000;
/// 32 ms at 16 kHz. Silero VAD consumes exactly this many samples per call.
pub const FRAME_SAMPLES: usize = 512;
/// Samples per raw block handed from the OS audio callback to the Normalizer thread.
pub const RAW_BLOCK_SAMPLES: usize = 4096;

#[derive(Clone)]
pub struct AudioFrame {
    pub samples: [f32; FRAME_SAMPLES],
    /// Increments by 1 per frame produced by the Normalizer.
    pub seq: u64,
    pub captured_at: Instant,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DeviceFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Mic,
    System,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Permission {
    Microphone,
    ScreenRecording,
    AudioCapture,
}

impl Permission {
    /// The name shown in macOS System Settings (Requirement 1.4, 2.2).
    pub fn display_name(self) -> &'static str {
        match self {
            Permission::Microphone => "Microphone",
            Permission::ScreenRecording => "Screen & System Audio Recording",
            Permission::AudioCapture => "Screen & System Audio Recording",
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AudioError {
    #[error("permission denied: {}", .permission.display_name())]
    PermissionDenied { permission: Permission },
    #[error("no input device")]
    NoInputDevice,
    #[error("input device lost")]
    DeviceLost,
    #[error("input device '{name}' not found")]
    DeviceNotFound { name: String, available: Vec<String> },
    #[error("unsupported macOS version {macos}")]
    Unsupported { macos: String },
    #[error("audio backend error: {source_message}")]
    Backend { source_message: String },
}

impl From<AudioError> for AppError {
    fn from(e: AudioError) -> Self {
        match e {
            AudioError::PermissionDenied { permission } => {
                AppError::PermissionDenied { permission: permission.display_name().to_string() }
            }
            AudioError::NoInputDevice => AppError::NoInputDevice,
            AudioError::DeviceLost => AppError::DeviceLost,
            AudioError::DeviceNotFound { name, available } => AppError::InputDeviceNotFound { name, available },
            AudioError::Unsupported { macos } => AppError::UnsupportedPlatform { detail: format!("macOS {macos}") },
            AudioError::Backend { source_message } => AppError::UnsupportedPlatform { detail: source_message },
        }
    }
}

/// One OS-callback buffer: interleaved samples in the device's own format.
pub struct RawBlock {
    pub len: usize,
    pub samples: [f32; RAW_BLOCK_SAMPLES],
}

/// Producer end handed to an `AudioSource`. `push_slice` never allocates or blocks.
#[derive(Clone)]
pub struct RawProducer {
    queue: Arc<ArrayQueue<RawBlock>>,
    dropped_blocks: Arc<AtomicU64>,
}

pub struct RawConsumer {
    queue: Arc<ArrayQueue<RawBlock>>,
    dropped_blocks: Arc<AtomicU64>,
}

pub fn raw_channel(capacity_blocks: usize) -> (RawProducer, RawConsumer) {
    let queue = Arc::new(ArrayQueue::new(capacity_blocks));
    let dropped = Arc::new(AtomicU64::new(0));
    (
        RawProducer { queue: queue.clone(), dropped_blocks: dropped.clone() },
        RawConsumer { queue, dropped_blocks: dropped },
    )
}

impl RawProducer {
    /// Copies `data` into fixed-size blocks. When the queue is full the oldest block is dropped.
    pub fn push_slice(&self, data: &[f32]) {
        for chunk in data.chunks(RAW_BLOCK_SAMPLES) {
            let mut block = RawBlock { len: chunk.len(), samples: [0.0; RAW_BLOCK_SAMPLES] };
            block.samples[..chunk.len()].copy_from_slice(chunk);
            if self.queue.force_push(block).is_some() {
                self.dropped_blocks.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl RawConsumer {
    pub fn pop(&self) -> Option<RawBlock> {
        self.queue.pop()
    }

    pub fn dropped_blocks(&self) -> u64 {
        self.dropped_blocks.load(Ordering::Relaxed)
    }
}

pub trait AudioSource: Send {
    fn kind(&self) -> SourceKind;
    /// Starts capturing and returns the device's native format.
    fn start(&mut self, out: RawProducer) -> Result<DeviceFormat, AudioError>;
    /// Releases OS resources in under one second (Requirement 1.5). Safe to call twice.
    fn stop(&mut self);
    /// Returns a fatal error raised after `start` (for example a lost device), once.
    fn poll_error(&mut self) -> Option<AudioError> {
        None
    }
}

/// Bounded ring of normalized frames. When full, the oldest frame is dropped and counted (Requirement 3.3, 3.4).
pub struct FrameRing {
    queue: ArrayQueue<AudioFrame>,
    dropped: AtomicU64,
}

impl FrameRing {
    pub fn new(capacity: usize) -> Self {
        Self { queue: ArrayQueue::new(capacity), dropped: AtomicU64::new(0) }
    }

    pub fn push(&self, frame: AudioFrame) {
        if self.queue.force_push(frame).is_some() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn pop(&self) -> Option<AudioFrame> {
        self.queue.pop()
    }

    pub fn dropped_frames(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}
