//! Starts and stops sessions and keeps the overlay in step with them (Requirement 11.4, 11.5, 14.3).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use crate::cli::CliArgs;
use crate::error::AppError;
use crate::events::hub::EventHub;
use crate::metrics::LatencyProbe;
use crate::overlay::Overlay;
use crate::pipeline::{Pipeline, PipelineOpts, SessionHandle};

/// A running local server. Dropping it shuts the server down.
pub trait ServerGuard: Send {
    fn addr(&self) -> Option<SocketAddr>;
}

/// Starts the server a session serves OBS from. Faked in tests.
pub trait ServerStarter: Send + Sync {
    fn start(&self, hub: Arc<EventHub>) -> Result<Box<dyn ServerGuard>, AppError>;
}

/// For sessions that need no server (tests, or a build without OBS output).
pub struct NoServer;

struct NoGuard;
impl ServerGuard for NoGuard {
    fn addr(&self) -> Option<SocketAddr> {
        None
    }
}

impl ServerStarter for NoServer {
    fn start(&self, _: Arc<EventHub>) -> Result<Box<dyn ServerGuard>, AppError> {
        Ok(Box::new(NoGuard))
    }
}

struct Running {
    handle: SessionHandle,
    server: Box<dyn ServerGuard>,
}

pub struct SessionManager {
    pub hub: Arc<EventHub>,
    pub probe: Arc<LatencyProbe>,
    overlay: Box<dyn Overlay>,
    servers: Box<dyn ServerStarter>,
    current: Mutex<Option<Running>>,
}

impl SessionManager {
    pub fn new(hub: Arc<EventHub>, probe: Arc<LatencyProbe>, overlay: Box<dyn Overlay>, servers: Box<dyn ServerStarter>) -> Self {
        Self { hub, probe, overlay, servers, current: Mutex::new(None) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_running(&self) -> bool {
        self.lock().as_ref().is_some_and(|r| !r.handle.is_finished())
    }

    /// Starts a session. A session that is still running, or one that stopped by itself, is cleaned up first so
    /// the new one begins with no state from the old one.
    pub fn start(&self, opts: PipelineOpts, cli: &CliArgs) -> Result<String, AppError> {
        let mut cur = self.lock();
        if let Some(old) = cur.take() {
            old.handle.stop();
            drop(old.server);
            self.overlay.close();
        }
        let (w, h) = (opts.render_config.max_width_px, opts.render_config.max_height_px);
        // The server comes first: if its port is taken the session never starts and no audio thread exists
        // (Requirement 12.6).
        let server = self.servers.start(self.hub.clone())?;
        let handle = Pipeline::start(opts, self.hub.clone(), self.probe.clone())?;
        let id = handle.session_id().to_string();
        if cli.wants_overlay() {
            if let Err(e) = self.overlay.show(w, h) {
                // A missing overlay must not take the session down: OBS may be all the user needs.
                crate::events::hub::EventHub::publish(&self.hub, crate::events::schema::SubtitlePayload::Error(crate::error::to_payload(&e)));
            }
        }
        *cur = Some(Running { handle, server });
        Ok(id)
    }

    pub fn stop(&self) {
        let running = self.lock().take();
        if let Some(r) = running {
            r.handle.stop();
            drop(r.server);
        }
        self.overlay.close();
    }

    /// Address the OBS Browser Source should load, while a session runs.
    pub fn server_addr(&self) -> Option<SocketAddr> {
        self.lock().as_ref().and_then(|r| r.server.addr())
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
        (SessionManager::new(hub, Arc::new(LatencyProbe::new()), Box::new(Rec(calls.clone())), Box::new(NoServer)), calls)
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

    struct Busy;
    impl ServerStarter for Busy {
        fn start(&self, _: Arc<EventHub>) -> Result<Box<dyn ServerGuard>, AppError> {
            Err(AppError::PortInUse { port: 8787 })
        }
    }

    #[test]
    fn port_in_use_reports_port_and_session_not_started() {
        let calls = Arc::new(Calls::default());
        let hub = EventHub::new(Arc::new(RealMonoClock::new()), 64);
        let m = SessionManager::new(hub.clone(), Arc::new(LatencyProbe::new()), Box::new(Rec(calls.clone())), Box::new(Busy));
        let h = SourceHandle::default();
        let mut sub = hub.subscribe();
        let err = m.start(opts(&h), &CliArgs::default()).unwrap_err();
        let p = crate::error::to_payload(&err);
        assert_eq!((p.code.as_str(), p.component.as_str()), ("PortInUse", "server"));
        assert!(p.message.contains("8787"));
        assert!(!m.is_running());
        assert!(h.producer.lock().unwrap().is_none(), "the audio source was never started");
        assert_eq!(calls.shown.load(Ordering::SeqCst), 0, "no overlay either");
        assert!(sub.try_recv().is_none(), "no session_started was published");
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
