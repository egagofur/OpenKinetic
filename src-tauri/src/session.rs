//! Starts and stops sessions and keeps the overlay in step with them (Requirement 11.4, 11.5, 14.3).

use std::sync::{Arc, Mutex};

use crate::cli::CliArgs;
use crate::error::AppError;
use crate::events::hub::EventHub;
use crate::metrics::LatencyProbe;
use crate::overlay::Overlay;
use crate::pipeline::{Pipeline, PipelineOpts, SessionHandle};

pub struct SessionManager {
    pub hub: Arc<EventHub>,
    pub probe: Arc<LatencyProbe>,
    overlay: Box<dyn Overlay>,
    current: Mutex<Option<SessionHandle>>,
}

impl SessionManager {
    pub fn new(hub: Arc<EventHub>, probe: Arc<LatencyProbe>, overlay: Box<dyn Overlay>) -> Self {
        Self { hub, probe, overlay, current: Mutex::new(None) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<SessionHandle>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_running(&self) -> bool {
        self.lock().as_ref().is_some_and(|s| !s.is_finished())
    }

    /// Starts a session. A session that is still running, or one that stopped by itself, is cleaned up first so
    /// the new one begins with no state from the old one.
    pub fn start(&self, opts: PipelineOpts, cli: &CliArgs) -> Result<String, AppError> {
        let mut cur = self.lock();
        if let Some(old) = cur.take() {
            old.stop();
            self.overlay.close();
        }
        let (w, h) = (opts.render_config.max_width_px, opts.render_config.max_height_px);
        let handle = Pipeline::start(opts, self.hub.clone(), self.probe.clone())?;
        let id = handle.session_id().to_string();
        if cli.wants_overlay() {
            if let Err(e) = self.overlay.show(w, h) {
                // A missing overlay must not take the session down: OBS may be all the user needs.
                crate::events::hub::EventHub::publish(&self.hub, crate::events::schema::SubtitlePayload::Error(crate::error::to_payload(&e)));
            }
        }
        *cur = Some(handle);
        Ok(id)
    }

    pub fn stop(&self) {
        let handle = self.lock().take();
        if let Some(h) = handle {
            h.stop();
        }
        self.overlay.close();
    }

    pub fn latency_samples_ms(&self) -> Vec<f64> {
        self.probe.samples().iter().map(|d| d.as_secs_f64() * 1000.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::schema::{StopReason, SubtitlePayload};
    use crate::events::RealMonoClock;
    use crate::speech::mock::{deploy_script, MockEngine};
    use crate::testing::{tone, AmplitudeVad, FakeSource, SourceHandle};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct Calls {
        shown: AtomicUsize,
        closed: AtomicUsize,
        fail_show: std::sync::atomic::AtomicBool,
    }
    struct Rec(Arc<Calls>);
    impl Overlay for Rec {
        fn show(&self, _: u32, _: u32) -> Result<(), AppError> {
            self.0.shown.fetch_add(1, Ordering::SeqCst);
            if self.0.fail_show.load(Ordering::SeqCst) {
                return Err(AppError::OverlayFailed { detail: "no display".into() });
            }
            Ok(())
        }
        fn close(&self) {
            self.0.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn manager() -> (SessionManager, Arc<Calls>) {
        let calls = Arc::new(Calls::default());
        let hub = EventHub::new(Arc::new(RealMonoClock::new()), 1024);
        (SessionManager::new(hub, Arc::new(LatencyProbe::new()), Box::new(Rec(calls.clone()))), calls)
    }

    fn opts(h: &SourceHandle) -> PipelineOpts {
        PipelineOpts::new(Box::new(FakeSource(h.clone())), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)))
    }

    #[test]
    fn no_overlay_flag_skips_window() {
        let (m, calls) = manager();
        let cli = CliArgs { no_overlay: true, ..CliArgs::default() };
        m.start(opts(&SourceHandle::default()), &cli).unwrap();
        assert!(m.is_running());
        assert_eq!(calls.shown.load(Ordering::SeqCst), 0, "11.5");
        m.stop();
    }

    #[test]
    fn stop_closes_overlay_and_clears_text() {
        let (m, calls) = manager();
        let h = SourceHandle::default();
        let mut sub = m.hub.subscribe();
        m.start(opts(&h), &CliArgs::default()).unwrap();
        assert_eq!(calls.shown.load(Ordering::SeqCst), 1, "11.1: the overlay opens with the session");
        h.push(&tone(40));
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut saw_word = false;
        while Instant::now() < deadline && !saw_word {
            match sub.try_recv() {
                Some(e) => saw_word = matches!(e.payload, SubtitlePayload::Word(_)),
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        assert!(saw_word);
        m.stop();
        assert!(calls.closed.load(Ordering::SeqCst) >= 1, "11.4: the window is closed");
        assert!(!m.is_running());
        let mut last = None;
        while let Some(e) = sub.try_recv() {
            last = Some(e);
        }
        assert!(matches!(last.unwrap().payload, SubtitlePayload::SessionStopped { reason: StopReason::User }), "the renderer is told to clear");
        m.stop(); // idempotent
    }

    #[test]
    fn restart_after_failure_begins_clean() {
        let (m, _) = manager();
        let h1 = SourceHandle::default();
        m.start(opts(&h1), &CliArgs::default()).unwrap();
        h1.lose_device.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        while m.is_running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!m.is_running(), "the session stopped by itself");
        let mut sub = m.hub.subscribe();
        assert!(sub.try_recv().is_none(), "nothing is replayed from the failed session");
        let id2 = m.start(opts(&SourceHandle::default()), &CliArgs::default()).unwrap();
        let first = sub.try_recv().unwrap();
        assert!(matches!(first.payload, SubtitlePayload::SessionStarted { .. }));
        assert_eq!((first.seq, first.session_id.as_str()), (1, id2.as_str()));
        m.stop();
    }

    #[test]
    fn a_failing_overlay_does_not_stop_the_session_but_is_reported() {
        let (m, calls) = manager();
        calls.fail_show.store(true, Ordering::SeqCst);
        let mut sub = m.hub.subscribe();
        m.start(opts(&SourceHandle::default()), &CliArgs::default()).unwrap();
        assert!(m.is_running());
        std::thread::sleep(Duration::from_millis(50));
        let mut codes = vec![];
        while let Some(e) = sub.try_recv() {
            if let SubtitlePayload::Error(p) = e.payload {
                codes.push((p.code, p.fatal));
            }
        }
        assert_eq!(codes, vec![("OverlayFailed".to_string(), false)]);
        m.stop();
    }

    #[test]
    fn start_failure_leaves_nothing_running() {
        use crate::audio::{AudioError, AudioSource, DeviceFormat, Permission, RawProducer, SourceKind};
        struct Denied;
        impl AudioSource for Denied {
            fn kind(&self) -> SourceKind {
                SourceKind::System
            }
            fn start(&mut self, _: RawProducer) -> Result<DeviceFormat, AudioError> {
                Err(AudioError::PermissionDenied { permission: Permission::ScreenRecording })
            }
            fn stop(&mut self) {}
        }
        let (m, calls) = manager();
        let o = PipelineOpts::new(Box::new(Denied), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)));
        let err = m.start(o, &CliArgs::default()).unwrap_err();
        assert!(matches!(err, AppError::PermissionDenied { .. }));
        assert!(!m.is_running());
        assert_eq!(calls.shown.load(Ordering::SeqCst), 0);
    }
}
