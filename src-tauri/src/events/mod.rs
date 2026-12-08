//! Event delivery: one `EventHub` feeds the Tauri Channel and the WebSocket with the same envelopes.

pub mod hub;
pub mod schema;
pub mod snapshot;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::speech::reconciler::{WordEvent, WordOp as ReconcilerOp};
use crate::speech::TimestampQuality;
use schema::{TimestampQualityWire, WordOp, WordPayload};

/// Monotonic milliseconds. Injected so tests control time.
pub trait MonoClock: Send + Sync {
    fn now_ms(&self) -> u64;
}

pub struct RealMonoClock(Instant);

impl RealMonoClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for RealMonoClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonoClock for RealMonoClock {
    fn now_ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}

/// A clock tests advance by hand.
#[derive(Clone, Default)]
pub struct ManualClock(Arc<AtomicU64>);

impl ManualClock {
    pub fn set(&self, ms: u64) {
        self.0.store(ms, Ordering::SeqCst);
    }

    pub fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl MonoClock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Maps a reconciler event to its wire form.
pub fn word_event_to_payload(e: &WordEvent) -> WordPayload {
    WordPayload {
        op: match e.op {
            ReconcilerOp::Add => WordOp::Add,
            ReconcilerOp::Replace => WordOp::Replace,
            ReconcilerOp::Commit => WordOp::Commit,
            ReconcilerOp::Remove => WordOp::Remove,
        },
        segment_id: e.key.segment_id.0,
        index: e.key.index,
        text: e.text.as_ref().map(|t| t.expose().clone()),
        start_ms: e.start_ms,
        end_ms: e.end_ms,
        revision: e.revision,
        timestamp_quality: match e.timestamp_quality {
            TimestampQuality::Word => TimestampQualityWire::Word,
            TimestampQuality::Approximate => TimestampQualityWire::Approximate,
        },
    }
}
