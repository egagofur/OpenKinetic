//! Fans one ordered event stream out to every client (Tauri Channel and WebSocket).
//!
//! Publishing and subscribing happen under one lock, so a client that joins mid-sentence receives
//! `session_started`, a `snapshot`, and then exactly the envelopes after the snapshot: no gap, no duplicate
//! (Requirement 12.5, Property 16).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::broadcast;

use super::schema::{RenderConfig, StopReason, SubtitleEnvelope, SubtitlePayload, SCHEMA_VERSION};
use super::snapshot::SnapshotStore;
use super::MonoClock;

struct Session {
    id: String,
    started_ms: u64,
    /// Sequence number of the last envelope published.
    seq: u64,
    started: SubtitleEnvelope,
    store: SnapshotStore,
}

pub struct EventHub {
    session: Mutex<Option<Session>>,
    /// The OBS look for the next session (see `set_obs_config`).
    obs_config: Mutex<Option<RenderConfig>>,
    tx: broadcast::Sender<Arc<SubtitleEnvelope>>,
    clock: Arc<dyn MonoClock>,
}

impl EventHub {
    /// `capacity` is how many envelopes a slow client may fall behind before it is resynchronised.
    pub fn new(clock: Arc<dyn MonoClock>, capacity: usize) -> Arc<Self> {
        let (tx, _) = broadcast::channel(capacity.max(1));
        Arc::new(Self { session: Mutex::new(None), obs_config: Mutex::new(None), tx, clock })
    }

    fn lock(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn envelope(s: &Session, now_ms: u64, seq: u64, payload: SubtitlePayload) -> SubtitleEnvelope {
        SubtitleEnvelope { v: SCHEMA_VERSION, seq, session_id: s.id.clone(), t_ms: now_ms.saturating_sub(s.started_ms), payload }
    }

    /// The look OBS Browser Sources get from the next `session_started`; `None` means the overlay's look.
    /// Set it before the session starts; a running session keeps the look it started with.
    pub fn set_obs_config(&self, config: Option<RenderConfig>) {
        *self.obs_config.lock().unwrap_or_else(|e| e.into_inner()) = config;
    }

    /// Starts a session with no memory of the previous one (Requirement 14.3) and publishes `session_started`.
    pub fn begin_session(&self, session_id: String, config: RenderConfig) -> SubtitleEnvelope {
        let obs_config = self.obs_config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let now = self.clock.now_ms();
        let mut guard = self.lock();
        let store = SnapshotStore::new(&config);
        let mut s = Session {
            id: session_id,
            started_ms: now,
            seq: 1,
            started: SubtitleEnvelope { v: SCHEMA_VERSION, seq: 1, session_id: String::new(), t_ms: 0, payload: SubtitlePayload::SessionStarted { config: config.clone(), obs_config } },
            store,
        };
        s.started.session_id = s.id.clone();
        let env = s.started.clone();
        *guard = Some(s);
        let _ = self.tx.send(Arc::new(env.clone()));
        env
    }

    /// Switches the running session to another caption style and publishes `style_changed`. The OBS look
    /// follows only when OBS draws the overlay's style. Later subscribers get the new look in their
    /// `session_started`. Returns `None` when no session is active.
    pub fn change_style(&self, config: RenderConfig) -> Option<SubtitleEnvelope> {
        let now = self.clock.now_ms();
        let mut guard = self.lock();
        let s = guard.as_mut()?;
        let obs_config = match &mut s.started.payload {
            SubtitlePayload::SessionStarted { config: c, obs_config } => {
                *c = config.clone();
                obs_config.clone()
            }
            _ => None,
        };
        s.seq += 1;
        let env = Self::envelope(s, now, s.seq, SubtitlePayload::StyleChanged { config, obs_config });
        let _ = self.tx.send(Arc::new(env.clone()));
        Some(env)
    }

    /// Publishes a payload with the next sequence number. Returns `None` when no session is active.
    pub fn publish(&self, payload: SubtitlePayload) -> Option<SubtitleEnvelope> {
        let now = self.clock.now_ms();
        let mut guard = self.lock();
        let s = guard.as_mut()?;
        s.seq += 1;
        let env = Self::envelope(s, now, s.seq, payload);
        if let SubtitlePayload::Word(w) = &env.payload {
            s.store.apply(w, env.t_ms);
        }
        let _ = self.tx.send(Arc::new(env.clone()));
        Some(env)
    }

    /// Publishes `session_stopped`, then forgets the session and its words (Requirement 13.3).
    pub fn end_session(&self, reason: StopReason) -> Option<SubtitleEnvelope> {
        let env = self.publish(SubtitlePayload::SessionStopped { reason });
        *self.lock() = None;
        env
    }

    /// A snapshot whose `seq` equals the last envelope it reflects.
    pub fn snapshot_now(&self) -> Option<SubtitleEnvelope> {
        let now = self.clock.now_ms();
        let mut guard = self.lock();
        Self::snapshot_locked(guard.as_mut()?, now)
    }

    fn snapshot_locked(s: &mut Session, now: u64) -> Option<SubtitleEnvelope> {
        let t_ms = now.saturating_sub(s.started_ms);
        let words = s.store.snapshot(t_ms);
        Some(Self::envelope(s, now, s.seq, SubtitlePayload::Snapshot { words }))
    }

    pub fn subscribe(self: &Arc<Self>) -> Subscription {
        let now = self.clock.now_ms();
        let mut guard = self.lock();
        let mut initial = VecDeque::new();
        if let Some(s) = guard.as_mut() {
            initial.push_back(s.started.clone());
            if let Some(snap) = Self::snapshot_locked(s, now) {
                initial.push_back(snap);
            }
        }
        // The receiver is created under the same lock, so nothing published later can be missed.
        let rx = self.tx.subscribe();
        Subscription { initial, rx, hub: self.clone(), floor: 0 }
    }
}

/// One client's view of the stream.
pub struct Subscription {
    initial: VecDeque<SubtitleEnvelope>,
    rx: broadcast::Receiver<Arc<SubtitleEnvelope>>,
    hub: Arc<EventHub>,
    /// Envelopes with `seq` at or below this are already reflected in the last snapshot.
    floor: u64,
}

impl Subscription {
    fn accept(&mut self, env: SubtitleEnvelope) -> Option<SubtitleEnvelope> {
        match &env.payload {
            SubtitlePayload::SessionStarted { .. } => self.floor = 0,
            SubtitlePayload::Snapshot { .. } => self.floor = self.floor.max(env.seq),
            _ => {
                if env.seq <= self.floor {
                    return None;
                }
            }
        }
        Some(env)
    }

    fn on_lag(&mut self) -> Option<SubtitleEnvelope> {
        let snap = self.hub.snapshot_now()?;
        self.accept(snap)
    }

    /// Blocks for the next envelope. Returns `None` when the hub is gone. A client that fell too far behind
    /// gets a fresh snapshot instead of being disconnected.
    pub fn recv_blocking(&mut self) -> Option<SubtitleEnvelope> {
        loop {
            if let Some(env) = self.initial.pop_front() {
                if let Some(e) = self.accept(env) {
                    return Some(e);
                }
                continue;
            }
            match self.rx.blocking_recv() {
                Ok(env) => {
                    if let Some(e) = self.accept((*env).clone()) {
                        return Some(e);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    if let Some(e) = self.on_lag() {
                        return Some(e);
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }

    /// Non-blocking variant for tests and polling threads.
    pub fn try_recv(&mut self) -> Option<SubtitleEnvelope> {
        loop {
            if let Some(env) = self.initial.pop_front() {
                if let Some(e) = self.accept(env) {
                    return Some(e);
                }
                continue;
            }
            match self.rx.try_recv() {
                Ok(env) => {
                    if let Some(e) = self.accept((*env).clone()) {
                        return Some(e);
                    }
                }
                Err(broadcast::error::TryRecvError::Lagged(_)) => {
                    if let Some(e) = self.on_lag() {
                        return Some(e);
                    }
                }
                Err(_) => return None,
            }
        }
    }

    /// Async variant for the WebSocket server.
    pub async fn recv(&mut self) -> Option<SubtitleEnvelope> {
        loop {
            if let Some(env) = self.initial.pop_front() {
                if let Some(e) = self.accept(env) {
                    return Some(e);
                }
                continue;
            }
            match self.rx.recv().await {
                Ok(env) => {
                    if let Some(e) = self.accept((*env).clone()) {
                        return Some(e);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    if let Some(e) = self.on_lag() {
                        return Some(e);
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::schema::{TimestampQualityWire, WordOp, WordPayload, WordState};
    use crate::events::ManualClock;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    fn cfg() -> RenderConfig {
        RenderConfig {
            enter_ms: 150,
            crossfade_ms: 100,
            exit_ms: 300,
            display_ms: 6_000,
            tentative_opacity: 0.7,
            committed_opacity: 1.0,
            max_words: 200,
            max_width_px: 1200,
            max_height_px: 240,
            font_family: "system-ui".into(),
            font_size_px: 48,
            line_height: 1.25,
            style: "card".into(),
        }
    }

    fn word(op: WordOp, seg: u64, idx: u32, text: Option<&str>) -> SubtitlePayload {
        SubtitlePayload::Word(WordPayload {
            op,
            segment_id: seg,
            index: idx,
            text: text.map(String::from),
            start_ms: 0,
            end_ms: 10,
            revision: 1,
            timestamp_quality: TimestampQualityWire::Word,
        })
    }

    /// What a renderer would hold: `(segment, index) -> (text, committed)`.
    #[derive(Default, Debug, PartialEq, Eq, Clone)]
    struct Client(BTreeMap<(u64, u32), (String, bool)>);

    impl Client {
        fn apply(&mut self, e: &SubtitleEnvelope) {
            match &e.payload {
                SubtitlePayload::Snapshot { words } => {
                    self.0 = words.iter().map(|w| ((w.segment_id, w.index), (w.text.clone(), w.state == WordState::Committed))).collect();
                }
                SubtitlePayload::Word(w) => {
                    let k = (w.segment_id, w.index);
                    match w.op {
                        WordOp::Add => {
                            self.0.insert(k, (w.text.clone().unwrap_or_default(), false));
                        }
                        WordOp::Replace => {
                            if let Some(v) = self.0.get_mut(&k) {
                                v.0 = w.text.clone().unwrap_or_default();
                            }
                        }
                        WordOp::Commit => {
                            let v = self.0.entry(k).or_default();
                            if let Some(t) = &w.text {
                                v.0 = t.clone();
                            }
                            v.1 = true;
                        }
                        WordOp::Remove => {
                            self.0.remove(&k);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn hub(capacity: usize) -> (Arc<EventHub>, ManualClock) {
        let clock = ManualClock::default();
        (EventHub::new(Arc::new(clock.clone()), capacity), clock)
    }

    fn drain(sub: &mut Subscription) -> Vec<SubtitleEnvelope> {
        std::iter::from_fn(|| sub.try_recv()).collect()
    }

    #[test]
    fn session_started_carries_the_obs_look_to_early_and_late_clients() {
        let (h, _) = hub(8);
        let obs = RenderConfig { style: "ael-run".into(), ..cfg() };
        h.set_obs_config(Some(obs.clone()));
        let started = h.begin_session("s".into(), cfg());
        let SubtitlePayload::SessionStarted { obs_config, .. } = started.payload else { panic!("expected session_started") };
        assert_eq!(obs_config.as_ref(), Some(&obs));
        let mut late = h.subscribe();
        let first = late.try_recv().unwrap();
        assert!(matches!(first.payload, SubtitlePayload::SessionStarted { obs_config: Some(ref o), .. } if o == &obs));
        // Without an OBS look the field is left out of the JSON, so older pages read it unchanged.
        h.set_obs_config(None);
        let plain = serde_json::to_value(h.begin_session("t".into(), cfg())).unwrap();
        assert!(plain.get("obs_config").is_none());
    }

    #[test]
    fn style_change_reaches_live_and_late_clients_without_a_new_session() {
        let (h, _) = hub(8);
        assert!(h.change_style(cfg()).is_none(), "no session, nothing to change");
        h.begin_session("s".into(), cfg());
        let mut early = h.subscribe();
        drain(&mut early);
        let neon = RenderConfig { style: "neon".into(), ..cfg() };
        let env = h.change_style(neon.clone()).unwrap();
        assert_eq!((env.seq, env.session_id.as_str()), (2, "s"), "same session, next seq");
        let got = drain(&mut early);
        assert!(matches!(got.as_slice(), [e] if matches!(&e.payload, SubtitlePayload::StyleChanged { config, obs_config: None } if config == &neon)));
        // A client that joins later starts with the new look.
        let mut late = h.subscribe();
        let first = late.try_recv().unwrap();
        assert!(matches!(first.payload, SubtitlePayload::SessionStarted { ref config, .. } if config == &neon));
        assert_eq!(serde_json::to_value(&env).unwrap()["type"], "style_changed");
    }

    #[test]
    fn seq_is_gapless_and_snapshot_seq_matches() {
        let (h, clock) = hub(64);
        h.begin_session("s1".into(), cfg());
        let mut early = h.subscribe();
        for i in 0..5 {
            clock.advance(10);
            h.publish(word(WordOp::Add, 1, i, Some("a"))).unwrap();
        }
        let seqs: Vec<u64> = drain(&mut early).iter().map(|e| e.seq).collect();
        assert_eq!(seqs, vec![1, 1, 2, 3, 4, 5, 6], "started, empty snapshot, then 5 words");

        let mut late = h.subscribe();
        let got = drain(&mut late);
        assert!(matches!(got[0].payload, SubtitlePayload::SessionStarted { .. }) && got[0].seq == 1);
        assert!(matches!(got[1].payload, SubtitlePayload::Snapshot { .. }));
        assert_eq!(got[1].seq, 6, "snapshot.seq equals the last envelope it reflects");
        let next = h.publish(word(WordOp::Commit, 1, 0, Some("A"))).unwrap();
        assert_eq!(next.seq, 7);
        assert_eq!(late.try_recv().unwrap().seq, 7);
        assert!(got.iter().all(|e| e.session_id == "s1"));
        assert_eq!(next.t_ms, 50, "t_ms counts from the session start");
    }

    #[test]
    fn publish_without_a_session_is_ignored() {
        let (h, _) = hub(8);
        assert!(h.publish(word(WordOp::Add, 1, 0, Some("a"))).is_none());
        assert!(h.snapshot_now().is_none());
        assert!(h.subscribe().try_recv().is_none());
    }

    #[test]
    fn end_session_publishes_stop_then_forgets_words() {
        let (h, _) = hub(8);
        h.begin_session("s1".into(), cfg());
        let mut sub = h.subscribe();
        h.publish(word(WordOp::Add, 1, 0, Some("a")));
        let stop = h.end_session(StopReason::User).unwrap();
        assert!(matches!(stop.payload, SubtitlePayload::SessionStopped { reason: StopReason::User }));
        let got = drain(&mut sub);
        assert!(matches!(got.last().unwrap().payload, SubtitlePayload::SessionStopped { .. }));
        assert!(h.subscribe().try_recv().is_none(), "nothing left to replay after the session ended");
    }

    #[test]
    fn snapshot_excludes_expired_committed_words_and_keeps_tentative_ones() {
        let (h, clock) = hub(64);
        h.begin_session("s".into(), cfg());
        h.publish(word(WordOp::Add, 1, 0, Some("old")));
        h.publish(word(WordOp::Commit, 1, 0, Some("old")));
        h.publish(word(WordOp::Add, 1, 1, Some("pending")));
        clock.advance(6_299);
        let SubtitlePayload::Snapshot { words } = h.snapshot_now().unwrap().payload else { panic!() };
        assert_eq!(words.len(), 2, "still within display_ms + exit_ms");
        clock.advance(2);
        let SubtitlePayload::Snapshot { words } = h.snapshot_now().unwrap().payload else { panic!() };
        assert_eq!(words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["pending"]);
        assert_eq!(words[0].state, WordState::Tentative);
        assert_eq!(words[0].age_ms, 6_301, "age counts from the Add for tentative words");
    }

    #[test]
    fn snapshot_applies_the_max_words_cap_to_the_oldest_committed() {
        let (h, clock) = hub(512);
        let mut c = cfg();
        c.max_words = 5;
        h.begin_session("s".into(), c);
        for i in 0..8 {
            clock.advance(10);
            h.publish(word(WordOp::Add, 1, i, Some("w")));
            h.publish(word(WordOp::Commit, 1, i, Some("w")));
        }
        let SubtitlePayload::Snapshot { words } = h.snapshot_now().unwrap().payload else { panic!() };
        assert_eq!(words.iter().map(|w| w.index).collect::<Vec<_>>(), vec![3, 4, 5, 6, 7]);
    }

    #[test]
    fn lagging_client_receives_fresh_snapshot() {
        let (h, clock) = hub(4);
        h.begin_session("s".into(), cfg());
        let mut slow = h.subscribe();
        let mut full = Client::default();
        let mut live = h.subscribe();
        for i in 0..30 {
            clock.advance(5);
            h.publish(word(WordOp::Add, 1, i, Some("w")));
            if i % 2 == 1 {
                h.publish(word(WordOp::Commit, 1, i, Some("W")));
            }
            // `live` keeps up, `slow` never reads.
            while let Some(e) = live.try_recv() {
                full.apply(&e);
            }
        }
        let mut client = Client::default();
        let got = drain(&mut slow);
        assert!(got.iter().any(|e| matches!(e.payload, SubtitlePayload::Snapshot { .. }) && e.seq > 4), "must be resynchronised");
        for e in &got {
            client.apply(e);
        }
        assert_eq!(client, full, "after resync the slow client shows the same words");
        // And it follows the live stream afterwards.
        h.publish(word(WordOp::Add, 2, 0, Some("next")));
        let e = slow.try_recv().unwrap();
        assert_eq!(e.seq, h.snapshot_now().unwrap().seq);
        client.apply(&e);
        assert!(client.0.contains_key(&(2, 0)));
    }

    #[test]
    fn concurrent_publishing_never_gives_a_late_joiner_a_gap_or_duplicate() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (h, _) = hub(4096);
        let mut uncapped = cfg();
        uncapped.max_words = 10_000;
        h.begin_session("s".into(), uncapped);
        let done = Arc::new(AtomicBool::new(false));
        let publisher = {
            let (h, done) = (h.clone(), done.clone());
            std::thread::spawn(move || {
                for i in 0..400u32 {
                    h.publish(word(WordOp::Add, 1, i, Some("w")));
                    if i % 3 == 0 {
                        h.publish(word(WordOp::Commit, 1, i, Some("W")));
                    }
                }
                done.store(true, Ordering::SeqCst);
            })
        };
        let joiners: Vec<_> = (0..8u64)
            .map(|n| {
                let (h, done) = (h.clone(), done.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_micros(150 * n));
                    let mut sub = h.subscribe();
                    let (mut c, mut last_seq) = (Client::default(), 0u64);
                    loop {
                        let finished = done.load(Ordering::SeqCst);
                        let mut got_any = false;
                        while let Some(e) = sub.try_recv() {
                            got_any = true;
                            match e.payload {
                                SubtitlePayload::SessionStarted { .. } => {}
                                SubtitlePayload::Snapshot { .. } => last_seq = e.seq,
                                _ => {
                                    assert_eq!(e.seq, last_seq + 1, "gap or duplicate after the snapshot");
                                    last_seq = e.seq;
                                }
                            }
                            c.apply(&e);
                        }
                        if finished && !got_any {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_micros(100));
                    }
                    c
                })
            })
            .collect();
        publisher.join().unwrap();
        let mut truth = Client::default();
        let mut s = h.subscribe();
        while let Some(e) = s.try_recv() {
            truth.apply(&e);
        }
        assert_eq!(truth.0.len(), 400);
        for j in joiners {
            assert_eq!(j.join().unwrap(), truth);
        }
    }

    /// A random but valid sequence of word operations over a small key space.
    fn arb_ops() -> impl Strategy<Value = Vec<(u8, u8)>> {
        proptest::collection::vec((0u8..4, 0u8..6), 0..60)
    }

    fn realise(ops: &[(u8, u8)]) -> Vec<SubtitlePayload> {
        let mut live: BTreeMap<u32, bool> = BTreeMap::new(); // index -> committed
        let mut out = vec![];
        for (kind, idx) in ops {
            let i = *idx as u32;
            match (kind, live.get(&i).copied()) {
                (0, None) => {
                    live.insert(i, false);
                    out.push(word(WordOp::Add, 1, i, Some("w")));
                }
                (1, Some(false)) => out.push(word(WordOp::Replace, 1, i, Some("r"))),
                (2, Some(false)) => {
                    live.insert(i, true);
                    out.push(word(WordOp::Commit, 1, i, Some("C")));
                }
                (3, Some(false)) => {
                    live.remove(&i);
                    out.push(word(WordOp::Remove, 1, i, None));
                }
                _ => {}
            }
        }
        out
    }

    proptest! {
        #[test]
        fn snapshot_plus_stream_equals_full_stream(ops in arb_ops(), join_at in 0usize..61) {
            let payloads = realise(&ops);
            let split = join_at.min(payloads.len());
            let mut big = cfg();
            big.display_ms = u32::MAX / 4;
            big.max_words = 10_000;

            let (h, _) = hub(1024);
            h.begin_session("s".into(), big);
            let mut from_start = h.subscribe();
            let mut late: Option<Subscription> = None;
            for (i, p) in payloads.iter().enumerate() {
                if i == split { late = Some(h.subscribe()); }
                h.publish(p.clone());
            }
            let mut late = late.unwrap_or_else(|| h.subscribe());

            let (mut a, mut b) = (Client::default(), Client::default());
            for e in drain(&mut from_start) { a.apply(&e); }
            for e in drain(&mut late) { b.apply(&e); }
            prop_assert_eq!(a, b);
        }

        #[test]
        fn reset_matches_fresh_instance(ops in arb_ops()) {
            let payloads = realise(&ops);
            let run = |h: &Arc<EventHub>, clock: &ManualClock| {
                clock.set(1_000);
                h.begin_session("fixed".into(), cfg());
                let mut sub = h.subscribe();
                for p in &payloads {
                    clock.advance(7);
                    h.publish(p.clone());
                }
                drain(&mut sub)
            };
            let (used, c1) = hub(1024);
            c1.set(0);
            used.begin_session("previous".into(), cfg());
            used.publish(word(WordOp::Add, 9, 9, Some("ghost")));
            let after_reset = run(&used, &c1);

            let (fresh, c2) = hub(1024);
            let from_fresh = run(&fresh, &c2);
            prop_assert_eq!(after_reset, from_fresh);
        }
    }
}
