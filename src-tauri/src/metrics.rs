//! End-to-end latency (Requirement 15.3, D10): from the moment a segment's first audio frame was captured to
//! the moment its first word was handed to the event hub. Browser paint time is not included.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::speech::SegmentId;

const MAX_SAMPLES: usize = 1024;
const MAX_PENDING: usize = 256;

#[derive(Default)]
struct Inner {
    starts: HashMap<u64, Instant>,
    samples: VecDeque<Duration>,
}

#[derive(Default)]
pub struct LatencyProbe {
    inner: Mutex<Inner>,
}

impl LatencyProbe {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn mark_segment_start(&self, id: SegmentId, captured_at: Instant) {
        let mut g = self.lock();
        g.starts.entry(id.0).or_insert(captured_at);
        if g.starts.len() > MAX_PENDING {
            // Segments that never produced a word must not accumulate for a 4-hour session.
            if let Some(oldest) = g.starts.keys().min().copied() {
                g.starts.remove(&oldest);
            }
        }
    }

    /// Records one sample per segment; later calls for the same segment are ignored.
    pub fn mark_first_word_dispatched(&self, id: SegmentId, now: Instant) {
        let mut g = self.lock();
        if let Some(start) = g.starts.remove(&id.0) {
            if g.samples.len() == MAX_SAMPLES {
                g.samples.pop_front();
            }
            g.samples.push_back(now.saturating_duration_since(start));
        }
    }

    pub fn samples(&self) -> Vec<Duration> {
        self.lock().samples.iter().copied().collect()
    }

    pub fn clear(&self) {
        let mut g = self.lock();
        g.starts.clear();
        g.samples.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_word_latency_uses_injected_instants() {
        let t0 = Instant::now();
        let p = LatencyProbe::new();
        p.mark_segment_start(SegmentId(1), t0);
        p.mark_segment_start(SegmentId(2), t0 + Duration::from_millis(100));
        p.mark_first_word_dispatched(SegmentId(1), t0 + Duration::from_millis(640));
        p.mark_first_word_dispatched(SegmentId(1), t0 + Duration::from_millis(9_000));
        p.mark_first_word_dispatched(SegmentId(2), t0 + Duration::from_millis(900));
        p.mark_first_word_dispatched(SegmentId(3), t0 + Duration::from_millis(1));
        assert_eq!(p.samples(), vec![Duration::from_millis(640), Duration::from_millis(800)], "once per segment, unknown ids ignored");
    }

    #[test]
    fn memory_stays_bounded() {
        let t0 = Instant::now();
        let p = LatencyProbe::new();
        for i in 0..5_000u64 {
            p.mark_segment_start(SegmentId(i), t0);
            if i % 2 == 0 {
                p.mark_first_word_dispatched(SegmentId(i), t0 + Duration::from_millis(5));
            }
        }
        assert!(p.samples().len() <= MAX_SAMPLES);
        assert!(p.lock().starts.len() <= MAX_PENDING + 1);
    }
}
