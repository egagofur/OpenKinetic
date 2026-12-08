//! Owns one `SpeechEngine` on its own thread and feeds it `SegmentMsg`s in order (Requirement 5.6).
//! Frames that pile up while inference runs are batched, so partials slow down instead of queueing.

use std::collections::HashSet;
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender};

use super::{Hypothesis, SegmentId, SpeechEngine, SpeechError};
use crate::audio::AudioFrame;
use crate::vad::SegmentMsg;

#[derive(Debug, PartialEq, Eq)]
pub enum WorkerOut {
    Hypothesis(Hypothesis),
    /// The segment will never get a final. The pipeline calls `Reconciler::abort_segment` and shows a
    /// non-fatal error. Later segments are still processed.
    SegmentFailed { id: SegmentId, error: SpeechError },
}

pub struct SpeechWorker;

impl SpeechWorker {
    pub fn spawn(mut engine: Box<dyn SpeechEngine>, rx: Receiver<SegmentMsg>, tx: Sender<WorkerOut>) -> JoinHandle<()> {
        std::thread::Builder::new()
            .name("openkinetic-speech".into())
            .spawn(move || {
                let mut failed: HashSet<u64> = HashSet::new();
                let mut pending: Option<SegmentMsg> = None;
                loop {
                    let msg = match pending.take() {
                        Some(m) => m,
                        None => match rx.recv() {
                            Ok(m) => m,
                            Err(_) => break,
                        },
                    };
                    let keep_going = match msg {
                        SegmentMsg::Begin { id } => {
                            let r = engine.begin_segment(id);
                            report(&mut *engine, &tx, &mut failed, id, r.map(|_| None))
                        }
                        SegmentMsg::Frame { id, frame } => {
                            // Gather every frame already waiting for the same segment into one batch.
                            let mut batch: Vec<AudioFrame> = vec![frame];
                            while let Ok(next) = rx.try_recv() {
                                match next {
                                    SegmentMsg::Frame { id: nid, frame } if nid == id => batch.push(frame),
                                    other => {
                                        pending = Some(other);
                                        break;
                                    }
                                }
                            }
                            if failed.contains(&id.0) {
                                true
                            } else {
                                let r = engine.push_frames(id, &batch);
                                report(&mut *engine, &tx, &mut failed, id, r)
                            }
                        }
                        SegmentMsg::End { id, .. } => {
                            if failed.remove(&id.0) {
                                true
                            } else {
                                let r = engine.end_segment(id).map(Some);
                                let ok = report(&mut *engine, &tx, &mut failed, id, r);
                                failed.remove(&id.0);
                                ok
                            }
                        }
                    };
                    if !keep_going {
                        break;
                    }
                }
            })
            .expect("spawn speech worker")
    }
}

/// Sends a hypothesis or a failure. Returns false when the receiver is gone and the worker should stop.
fn report(
    engine: &mut dyn SpeechEngine,
    tx: &Sender<WorkerOut>,
    failed: &mut HashSet<u64>,
    id: SegmentId,
    result: Result<Option<Hypothesis>, SpeechError>,
) -> bool {
    match result {
        Ok(Some(h)) => tx.send(WorkerOut::Hypothesis(h)).is_ok(),
        Ok(None) => true,
        Err(error) => {
            engine.abort_segment(id);
            failed.insert(id.0);
            tx.send(WorkerOut::SegmentFailed { id, error }).is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::FRAME_SAMPLES;
    use crate::speech::mock::{deploy_script, MockEngine};
    use crate::speech::{TimestampQuality, Token};
    use crossbeam_channel::unbounded;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn frame(seq: u64) -> AudioFrame {
        AudioFrame { samples: [0.0; FRAME_SAMPLES], seq, captured_at: Instant::now() }
    }

    fn feed(tx: &Sender<SegmentMsg>, id: u64, frames: u64) {
        let id = SegmentId(id);
        tx.send(SegmentMsg::Begin { id }).unwrap();
        for i in 0..frames {
            tx.send(SegmentMsg::Frame { id, frame: frame(i) }).unwrap();
        }
        tx.send(SegmentMsg::End { id, forced: false }).unwrap();
    }

    fn collect(rx: &Receiver<WorkerOut>) -> Vec<WorkerOut> {
        let mut out = vec![];
        while let Ok(m) = rx.recv_timeout(Duration::from_secs(2)) {
            out.push(m);
        }
        out
    }

    #[test]
    fn inference_failure_aborts_only_that_segment() {
        let engine = MockEngine::new(deploy_script(), 16).failing_on(SegmentId(2));
        let (seg_tx, seg_rx) = unbounded();
        let (out_tx, out_rx) = unbounded();
        let h = SpeechWorker::spawn(Box::new(engine), seg_rx, out_tx);
        feed(&seg_tx, 1, 20);
        feed(&seg_tx, 2, 20);
        feed(&seg_tx, 3, 20);
        drop(seg_tx);
        h.join().unwrap();
        let out: Vec<WorkerOut> = out_rx.try_iter().collect();
        let finals: Vec<u64> = out
            .iter()
            .filter_map(|o| match o {
                WorkerOut::Hypothesis(h) if h.is_final => Some(h.segment_id.0),
                _ => None,
            })
            .collect();
        assert_eq!(finals, vec![1, 3], "segment 2 has no final but 3 still works");
        let failed: Vec<u64> = out
            .iter()
            .filter_map(|o| match o {
                WorkerOut::SegmentFailed { id, .. } => Some(id.0),
                _ => None,
            })
            .collect();
        assert_eq!(failed, vec![2]);
    }

    struct Counting {
        inferences: Arc<AtomicUsize>,
        frames: usize,
    }

    impl SpeechEngine for Counting {
        fn name(&self) -> &'static str {
            "counting"
        }
        fn begin_segment(&mut self, _: SegmentId) -> Result<(), SpeechError> {
            Ok(())
        }
        fn push_frame(&mut self, id: SegmentId, f: &AudioFrame) -> Result<Option<Hypothesis>, SpeechError> {
            self.push_frames(id, std::slice::from_ref(f))
        }
        fn push_frames(&mut self, id: SegmentId, frames: &[AudioFrame]) -> Result<Option<Hypothesis>, SpeechError> {
            self.frames += frames.len();
            // One "inference" per batch, like the Whisper backend.
            let n = self.inferences.fetch_add(1, Ordering::SeqCst) as u32 + 1;
            Ok(Some(Hypothesis {
                segment_id: id,
                revision: n,
                is_final: false,
                tokens: vec![Token::new("a", 0, 1)],
                timestamp_quality: TimestampQuality::Word,
            }))
        }
        fn end_segment(&mut self, id: SegmentId) -> Result<Hypothesis, SpeechError> {
            Ok(Hypothesis {
                segment_id: id,
                revision: u32::MAX,
                is_final: true,
                tokens: vec![],
                timestamp_quality: TimestampQuality::Word,
            })
        }
        fn abort_segment(&mut self, _: SegmentId) {}
    }

    #[test]
    fn worker_coalesces_backlog_before_inference() {
        let inferences = Arc::new(AtomicUsize::new(0));
        let engine = Counting { inferences: inferences.clone(), frames: 0 };
        let (seg_tx, seg_rx) = unbounded();
        let (out_tx, out_rx) = unbounded();
        // Queue the whole segment before the worker starts: a pure backlog.
        feed(&seg_tx, 1, 300);
        drop(seg_tx);
        SpeechWorker::spawn(Box::new(engine), seg_rx, out_tx).join().unwrap();
        let out = collect(&out_rx);
        assert_eq!(inferences.load(Ordering::SeqCst), 1, "300 queued frames must become one batch");
        assert_eq!(out.len(), 2, "one partial and one final");
    }

    #[test]
    fn worker_stops_when_the_input_channel_closes() {
        let (seg_tx, seg_rx) = unbounded();
        let (out_tx, _out_rx) = unbounded();
        let h = SpeechWorker::spawn(Box::new(MockEngine::new(deploy_script(), 16)), seg_rx, out_tx);
        drop(seg_tx);
        h.join().unwrap();
    }

    #[test]
    fn worker_stops_when_the_output_receiver_is_gone() {
        let (seg_tx, seg_rx) = unbounded();
        let (out_tx, out_rx) = unbounded();
        drop(out_rx);
        let h = SpeechWorker::spawn(Box::new(MockEngine::new(deploy_script(), 1)), seg_rx, out_tx);
        feed(&seg_tx, 1, 5);
        h.join().unwrap();
    }
}
