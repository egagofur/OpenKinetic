//! The headless pipeline: audio source, normalizer, VAD, speech worker, reconciler, event hub.
//!
//! ```text
//! AudioSource -> raw queue -> [capture thread: Normalizer] -> FrameRing -> [vad thread: Silero + Segmenter]
//!   -> SegmentMsg channel -> [SpeechWorker thread] -> WorkerOut channel -> [reconcile thread: Reconciler] -> EventHub
//! ```
//!
//! Shutdown is a chain: the capture thread ends first, the VAD thread drains the ring and closes the open
//! segment, the worker finishes its queue, and the reconcile thread aborts any segment still open and ends the
//! session. A fatal error anywhere takes the same path with `StopReason::Error` (Requirement 14.2).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, unbounded, TrySendError};

use crate::audio::level::LevelMeter;
use crate::audio::normalizer::Normalizer;
use crate::audio::{raw_channel, AudioSource, FrameRing, RawConsumer};
use crate::error::{to_payload, AppError};
use crate::events::hub::EventHub;
use crate::events::schema::{StopReason, SubtitlePayload};
use crate::events::word_event_to_payload;
use crate::metrics::LatencyProbe;
use crate::speech::reconciler::{Reconciler, ReconcilerConfig, WordOp};
use crate::speech::worker::{SpeechWorker, WorkerOut};
use crate::speech::{SegmentId, SpeechEngine};
use crate::vad::{SegmentMsg, Segmenter, SpeechProbability, VadConfig};

const IDLE_SLEEP: Duration = Duration::from_millis(2);
const SEGMENT_CHANNEL_CAPACITY: usize = 4096;

pub struct PipelineOpts {
    pub source: Box<dyn AudioSource>,
    pub vad: Box<dyn SpeechProbability + Send>,
    pub vad_cfg: VadConfig,
    pub engine: Box<dyn SpeechEngine>,
    pub render_config: crate::events::schema::RenderConfig,
    pub reconciler_cfg: ReconcilerConfig,
    pub frame_ring_capacity: usize,
    pub raw_capacity_blocks: usize,
    /// Receives the input level in dBFS about ten times a second. Levels never enter the event hub, so the
    /// sequence numbers that OBS clients rely on stay gapless.
    pub on_level: Option<LevelSink>,
}

pub type LevelSink = Arc<dyn Fn(f32) + Send + Sync>;

impl PipelineOpts {
    pub fn new(source: Box<dyn AudioSource>, vad: Box<dyn SpeechProbability + Send>, engine: Box<dyn SpeechEngine>) -> Self {
        Self {
            source,
            vad,
            vad_cfg: VadConfig::default(),
            engine,
            render_config: crate::events::schema::RenderConfig::default_preset(),
            reconciler_cfg: ReconcilerConfig::default(),
            frame_ring_capacity: 512,
            raw_capacity_blocks: 64,
            on_level: None,
        }
    }
}

#[derive(Default)]
struct Shared {
    /// Set to request a stop. `fatal` says whether it was caused by an error.
    stop: AtomicBool,
    fatal: AtomicBool,
    capture_done: AtomicBool,
    /// Frames the VAD thread had to drop because the speech channel was full.
    speech_dropped_frames: AtomicU64,
}

pub struct SessionHandle {
    session_id: String,
    shared: Arc<Shared>,
    ring: Arc<FrameRing>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl SessionHandle {
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Asks the pipeline to stop and waits until every thread has finished. Safe to call twice.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.join();
    }

    fn join(&self) {
        let mut threads = self.threads.lock().unwrap_or_else(|e| e.into_inner());
        for t in threads.drain(..) {
            let _ = t.join();
        }
        // Requirement 13.3: nothing audio-shaped survives the session.
        while self.ring.pop().is_some() {}
    }

    /// True once every thread has exited, whether by `stop` or by a fatal error.
    pub fn is_finished(&self) -> bool {
        self.threads.lock().unwrap_or_else(|e| e.into_inner()).iter().all(|t| t.is_finished())
    }

    /// Waits for a pipeline that stopped by itself. Returns false on timeout.
    pub fn wait_finished(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.is_finished() {
                self.join();
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    pub fn frames_buffered(&self) -> usize {
        self.ring.len()
    }

    pub fn dropped_audio_frames(&self) -> u64 {
        self.ring.dropped_frames()
    }

    pub fn dropped_speech_frames(&self) -> u64 {
        self.shared.speech_dropped_frames.load(Ordering::Relaxed)
    }
}

impl Drop for SessionHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct Pipeline;

fn publish_error(hub: &EventHub, err: &AppError) {
    hub.publish(SubtitlePayload::Error(to_payload(err)));
}

fn spawn<F: FnOnce() + Send + 'static>(name: &str, f: F) -> JoinHandle<()> {
    std::thread::Builder::new().name(name.into()).spawn(f).expect("spawn pipeline thread")
}

impl Pipeline {
    /// Starts capture and every stage. Nothing is started, and no event is published, when the source fails.
    pub fn start(mut opts: PipelineOpts, hub: Arc<EventHub>, probe: Arc<LatencyProbe>) -> Result<SessionHandle, AppError> {
        let (producer, consumer) = raw_channel(opts.raw_capacity_blocks);
        let format = opts.source.start(producer).map_err(AppError::from)?;

        let session_id = uuid::Uuid::new_v4().to_string();
        probe.clear();
        hub.begin_session(session_id.clone(), opts.render_config.clone());

        let shared = Arc::new(Shared::default());
        let ring = Arc::new(FrameRing::new(opts.frame_ring_capacity));
        let (seg_tx, seg_rx) = bounded::<SegmentMsg>(SEGMENT_CHANNEL_CAPACITY);
        let (out_tx, out_rx) = unbounded::<WorkerOut>();
        let mut threads = Vec::new();

        // Capture: owns the source, normalises raw blocks into 512-sample frames.
        {
            let (shared, ring, hub) = (shared.clone(), ring.clone(), hub.clone());
            let mut source = opts.source;
            let on_level = opts.on_level.clone();
            threads.push(spawn("openkinetic-capture", move || {
                capture_loop(&mut *source, consumer, Normalizer::new(format), &ring, &shared, &hub, on_level.as_deref());
                source.stop();
                shared.capture_done.store(true, Ordering::SeqCst);
            }));
        }

        // VAD: scores frames, cuts segments.
        {
            let (shared, ring, hub, probe) = (shared.clone(), ring.clone(), hub.clone(), probe.clone());
            let (mut vad, cfg) = (opts.vad, opts.vad_cfg);
            threads.push(spawn("openkinetic-vad", move || {
                vad_loop(&mut *vad, Segmenter::new(cfg), &ring, &seg_tx, &shared, &hub, &probe);
                // Dropping `seg_tx` here lets the worker finish its queue and exit.
            }));
        }

        // Speech: owns the engine.
        threads.push(SpeechWorker::spawn(opts.engine, seg_rx, out_tx));

        // Reconcile: turns hypotheses into word events and finally ends the session.
        {
            let (shared, hub, probe) = (shared.clone(), hub.clone(), probe.clone());
            let cfg = opts.reconciler_cfg;
            threads.push(spawn("openkinetic-reconcile", move || {
                reconcile_loop(Reconciler::new(cfg), out_rx, &hub, &probe);
                let reason = if shared.fatal.load(Ordering::SeqCst) { StopReason::Error } else { StopReason::User };
                hub.end_session(reason);
            }));
        }

        Ok(SessionHandle { session_id, shared, ring, threads: Mutex::new(threads) })
    }
}

fn capture_loop(
    source: &mut dyn AudioSource,
    raw: RawConsumer,
    mut norm: Normalizer,
    ring: &FrameRing,
    shared: &Shared,
    hub: &EventHub,
    on_level: Option<&(dyn Fn(f32) + Send + Sync)>,
) {
    let mut frames = Vec::new();
    let mut meter = LevelMeter::default();
    loop {
        if let Some(err) = source.poll_error() {
            fail(shared, hub, err.into());
            return;
        }
        let mut worked = false;
        while let Some(block) = raw.pop() {
            worked = true;
            frames.clear();
            norm.process(&block.samples[..block.len], &mut frames);
            for f in frames.drain(..) {
                if let (Some(sink), Some(db)) = (on_level, meter.push(&f)) {
                    sink(db);
                }
                ring.push(f);
            }
        }
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        if !worked {
            std::thread::sleep(IDLE_SLEEP);
        }
    }
}

fn fail(shared: &Shared, hub: &EventHub, err: AppError) {
    publish_error(hub, &err);
    shared.fatal.store(true, Ordering::SeqCst);
    shared.stop.store(true, Ordering::SeqCst);
}

fn vad_loop(
    vad: &mut dyn SpeechProbability,
    mut seg: Segmenter,
    ring: &FrameRing,
    tx: &crossbeam_channel::Sender<SegmentMsg>,
    shared: &Shared,
    hub: &EventHub,
    probe: &LatencyProbe,
) {
    let mut out: Vec<SegmentMsg> = Vec::new();
    let mut overload_reported = false;
    let send = |msgs: &mut Vec<SegmentMsg>, overload_reported: &mut bool| -> bool {
        for m in msgs.drain(..) {
            if let SegmentMsg::Frame { id, frame } = &m {
                probe.mark_segment_start(*id, frame.captured_at);
            }
            let is_frame = matches!(m, SegmentMsg::Frame { .. });
            match tx.try_send(m) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) if is_frame => {
                    shared.speech_dropped_frames.fetch_add(1, Ordering::Relaxed);
                    if !*overload_reported {
                        *overload_reported = true;
                        hub.publish(SubtitlePayload::Error(crate::events::schema::ErrorPayload {
                            component: "speech".into(),
                            code: "Overloaded".into(),
                            message: "Pengenalan ucapan tertinggal dari audio; sebagian frame dibuang.".into(),
                            hint: "Pakai model yang lebih kecil atau tutup aplikasi yang berat.".into(),
                            fatal: false,
                        }));
                    }
                }
                // Begin and End must not be lost or the worker would see a broken segment.
                Err(TrySendError::Full(m)) => {
                    if tx.send(m).is_err() {
                        return false;
                    }
                }
                Err(TrySendError::Disconnected(_)) => return false,
            }
        }
        true
    };

    loop {
        let stopping = shared.stop.load(Ordering::SeqCst);
        let capture_done = shared.capture_done.load(Ordering::SeqCst);
        match ring.pop() {
            Some(frame) => match vad.probability(&frame) {
                Ok(p) => {
                    seg.push(frame, p, &mut out);
                    if !send(&mut out, &mut overload_reported) {
                        return;
                    }
                }
                Err(e) => {
                    fail(shared, hub, e.into());
                    break;
                }
            },
            None => {
                if (stopping || shared.fatal.load(Ordering::SeqCst)) && capture_done {
                    break;
                }
                std::thread::sleep(IDLE_SLEEP);
            }
        }
    }
    seg.flush(&mut out);
    send(&mut out, &mut overload_reported);
}

fn reconcile_loop(mut rec: Reconciler, rx: crossbeam_channel::Receiver<WorkerOut>, hub: &EventHub, probe: &LatencyProbe) {
    let publish_words = |events: Vec<crate::speech::reconciler::WordEvent>| {
        for e in events {
            if matches!(e.op, WordOp::Add | WordOp::Commit) {
                probe.mark_first_word_dispatched(e.key.segment_id, Instant::now());
            }
            hub.publish(SubtitlePayload::Word(word_event_to_payload(&e)));
        }
    };
    while let Ok(msg) = rx.recv() {
        match msg {
            WorkerOut::Hypothesis(h) => publish_words(rec.ingest(h)),
            WorkerOut::SegmentFailed { id, error } => {
                publish_words(rec.abort_segment(id));
                publish_error(hub, &error.into());
            }
        }
    }
    // The worker is gone. Words still on screen from segments without a final are committed (Requirement 9).
    let open: Vec<SegmentId> = rec.open_segments();
    for id in open {
        publish_words(rec.abort_segment(id));
    }
}
