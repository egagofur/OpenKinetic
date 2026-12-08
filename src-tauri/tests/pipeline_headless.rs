//! The whole pipeline with a fake audio source, a stub VAD and a scripted engine: no hardware, no models.

use openkinetic_lib::audio::{AudioError, AudioSource, DeviceFormat, RawProducer, SourceKind, FRAME_SAMPLES};
use openkinetic_lib::events::hub::{EventHub, Subscription};
use openkinetic_lib::events::schema::{SubtitleEnvelope, SubtitlePayload, StopReason, WordOp};
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::metrics::LatencyProbe;
use openkinetic_lib::pipeline::{Pipeline, PipelineOpts};
use openkinetic_lib::speech::mock::{deploy_script, MockEngine};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use openkinetic_lib::testing::{tone, AmplitudeVad, FakeSource, SourceHandle as Handle};

struct DeniedSource;
impl AudioSource for DeniedSource {
    fn kind(&self) -> SourceKind {
        SourceKind::System
    }
    fn start(&mut self, _: RawProducer) -> Result<DeviceFormat, AudioError> {
        Err(AudioError::PermissionDenied { permission: openkinetic_lib::audio::Permission::ScreenRecording })
    }
    fn stop(&mut self) {}
}

fn setup() -> (Arc<EventHub>, Arc<LatencyProbe>, Handle, Subscription) {
    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 4096);
    let handle = Handle::default();
    let probe = Arc::new(LatencyProbe::new());
    let sub = hub.subscribe();
    (hub, probe, handle, sub)
}

fn start(hub: &Arc<EventHub>, probe: &Arc<LatencyProbe>, handle: &Handle) -> openkinetic_lib::pipeline::SessionHandle {
    let opts = PipelineOpts::new(Box::new(FakeSource(handle.clone())), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)));
    Pipeline::start(opts, hub.clone(), probe.clone()).expect("pipeline starts")
}

fn collect_until(sub: &mut Subscription, out: &mut Vec<SubtitleEnvelope>, secs: u64, done: impl Fn(&[SubtitleEnvelope]) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline && !done(out) {
        match sub.try_recv() {
            Some(e) => out.push(e),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn words(env: &[SubtitleEnvelope]) -> Vec<(WordOp, u32, Option<String>)> {
    env.iter()
        .filter_map(|e| match &e.payload {
            SubtitlePayload::Word(w) => Some((w.op, w.index, w.text.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn speech_flows_from_audio_to_committed_words_and_stops_cleanly() {
    let (hub, probe, handle, mut sub) = setup();
    let session = start(&hub, &probe, &handle);
    // Sixty frames of speech (1.9 s), then enough silence for the VAD to close the segment.
    handle.push(&tone(60));
    handle.push(&vec![0.0; 20 * FRAME_SAMPLES]);

    let mut got = Vec::new();
    collect_until(&mut sub, &mut got, 10, |e| words(e).iter().any(|w| w.0 == WordOp::Commit && w.1 == 3));
    let w = words(&got);
    assert!(w.contains(&(WordOp::Add, 0, Some("deploy".into()))), "{w:?}");
    assert!(w.contains(&(WordOp::Replace, 2, Some("production".into()))), "the partial \"product\" is corrected to \"production\" with one Replace: {w:?}");
    assert!(w.contains(&(WordOp::Commit, 3, Some("sekarang.".into()))), "{w:?}");

    session.stop();
    collect_until(&mut sub, &mut got, 2, |e| matches!(e.last().map(|x| &x.payload), Some(SubtitlePayload::SessionStopped { .. })));
    assert!(matches!(got.first().unwrap().payload, SubtitlePayload::SessionStarted { .. }));
    assert!(matches!(got.last().unwrap().payload, SubtitlePayload::SessionStopped { reason: StopReason::User }));
    assert!(got.windows(2).all(|p| p[1].seq == p[0].seq + 1 || matches!(p[1].payload, SubtitlePayload::Snapshot { .. })), "gapless seq");
    assert!(handle.stopped.load(Ordering::SeqCst), "the source was released");
    assert_eq!(session.frames_buffered(), 0);
    assert!(!probe.samples().is_empty(), "first-word latency was measured");
    session.stop(); // twice is fine
}

#[test]
fn stopping_mid_speech_commits_what_was_shown() {
    let (hub, probe, handle, mut sub) = setup();
    let session = start(&hub, &probe, &handle);
    handle.push(&tone(40)); // speech continues, no silence: the segment is still open
    let mut got = Vec::new();
    collect_until(&mut sub, &mut got, 10, |e| !words(e).is_empty());
    session.stop();
    collect_until(&mut sub, &mut got, 3, |e| matches!(e.last().map(|x| &x.payload), Some(SubtitlePayload::SessionStopped { .. })));
    let w = words(&got);
    let committed = w.iter().filter(|x| x.0 == WordOp::Commit).count();
    let added = w.iter().filter(|x| x.0 == WordOp::Add).count();
    assert!(added > 0 && committed > 0, "words on screen when the session stops are committed, not left tentative: {w:?}");
    assert!(matches!(got.last().unwrap().payload, SubtitlePayload::SessionStopped { .. }));
}

#[test]
fn fatal_error_stops_session_and_drops_buffers() {
    let (hub, probe, handle, mut sub) = setup();
    let session = start(&hub, &probe, &handle);
    handle.push(&tone(20));
    handle.lose_device.store(true, Ordering::SeqCst);

    assert!(session.wait_finished(Duration::from_secs(5)), "the pipeline must stop by itself");
    let mut got = Vec::new();
    collect_until(&mut sub, &mut got, 1, |_| false);
    let err = got.iter().find_map(|e| match &e.payload {
        SubtitlePayload::Error(p) => Some(p.clone()),
        _ => None,
    });
    let err = err.expect("an error event");
    assert_eq!((err.component.as_str(), err.code.as_str(), err.fatal), ("audio", "DeviceLost", true));
    assert!(!err.hint.is_empty());
    assert!(matches!(got.last().unwrap().payload, SubtitlePayload::SessionStopped { reason: StopReason::Error }));
    assert_eq!(session.frames_buffered(), 0, "14.2: buffers are dropped");
    assert!(handle.stopped.load(Ordering::SeqCst));
}

#[test]
fn a_failed_source_starts_nothing_and_publishes_nothing() {
    let (hub, probe, _handle, mut sub) = setup();
    let opts = PipelineOpts::new(Box::new(DeniedSource), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)));
    let err = Pipeline::start(opts, hub.clone(), probe).err().expect("must fail");
    let payload = openkinetic_lib::error::to_payload(&err);
    assert_eq!(payload.code, "PermissionDenied");
    assert!(payload.message.contains("Screen & System Audio Recording"));
    assert!(sub.try_recv().is_none(), "no session_started for a session that never began");
}

#[test]
fn a_new_session_starts_clean_after_the_previous_one() {
    let (hub, probe, handle, mut sub) = setup();
    let first = start(&hub, &probe, &handle);
    handle.push(&tone(60));
    handle.push(&vec![0.0; 20 * FRAME_SAMPLES]);
    let mut got = Vec::new();
    collect_until(&mut sub, &mut got, 10, |e| words(e).iter().any(|w| w.0 == WordOp::Commit));
    first.stop();

    let mut sub2 = hub.subscribe();
    let second = start(&hub, &probe, &Handle::default());
    let mut fresh = Vec::new();
    collect_until(&mut sub2, &mut fresh, 1, |_| false);
    assert!(matches!(fresh[0].payload, SubtitlePayload::SessionStarted { .. }));
    assert_eq!(fresh[0].seq, 1, "sequence restarts");
    assert_ne!(first.session_id(), second.session_id());
    assert!(words(&fresh).is_empty(), "no words leak from the previous session");
    second.stop();
}


#[test]
fn audio_level_not_sent_over_websocket() {
    // Levels go to their own sink. The event hub, and therefore every OBS client, never sees them.
    let (hub, probe, handle, mut sub) = setup();
    let levels = Arc::new(std::sync::Mutex::new(Vec::<f32>::new()));
    let sink = levels.clone();
    let mut opts = PipelineOpts::new(Box::new(FakeSource(handle.clone())), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)));
    opts.on_level = Some(Arc::new(move |db| sink.lock().unwrap().push(db)));
    let session = Pipeline::start(opts, hub.clone(), probe).unwrap();
    handle.push(&tone(60)); // 1.92 s of loud audio
    handle.push(&vec![0.0; 10 * FRAME_SAMPLES]);
    std::thread::sleep(Duration::from_millis(400));
    session.stop();

    let got = levels.lock().unwrap().clone();
    assert!(got.len() >= 20, "70 frames should give about 23 reports, got {}", got.len());
    assert!(got.iter().all(|d| (-90.0..=0.0).contains(d)));
    assert!(got.iter().any(|d| *d > -20.0) && got.last().copied().unwrap() < -80.0, "loud, then silence");
    let mut envelopes = vec![];
    while let Some(e) = sub.try_recv() {
        envelopes.push(e);
    }
    let json = serde_json::to_string(&envelopes).unwrap();
    assert!(!json.contains("level") && !json.contains("dbfs"), "no level data in the hub stream");
    assert!(envelopes.windows(2).all(|p| p[1].seq == p[0].seq + 1 || matches!(p[1].payload, SubtitlePayload::Snapshot { .. })), "seq stays gapless");
}
