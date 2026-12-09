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

/// What the manager needs from a running session, whichever engine feeds it.
pub trait RunningSession: Send {
    fn session_id(&self) -> &str;
    fn stop(&self);
    fn is_finished(&self) -> bool;
}

impl RunningSession for SessionHandle {
    fn session_id(&self) -> &str {
        SessionHandle::session_id(self)
    }
    fn stop(&self) {
        SessionHandle::stop(self)
    }
    fn is_finished(&self) -> bool {
        SessionHandle::is_finished(self)
    }
}

impl RunningSession for crate::webspeech::WebSpeechSession {
    fn session_id(&self) -> &str {
        crate::webspeech::WebSpeechSession::session_id(self)
    }
    fn stop(&self) {
        crate::webspeech::WebSpeechSession::stop(self)
    }
    fn is_finished(&self) -> bool {
        crate::webspeech::WebSpeechSession::is_finished(self)
    }
}

struct Running {
    handle: Box<dyn RunningSession>,
    server: Box<dyn ServerGuard>,
    /// Set for Web Speech sessions: the page Chrome must load.
    speech_url: Option<String>,
}

pub struct SessionManager {
    pub hub: Arc<EventHub>,
    pub probe: Arc<LatencyProbe>,
    overlay: Box<dyn Overlay>,
    servers: Box<dyn ServerStarter>,
    current: Mutex<Option<Running>>,
    inlet: Arc<crate::webspeech::SpeechInlet>,
}

impl SessionManager {
    pub fn new(hub: Arc<EventHub>, probe: Arc<LatencyProbe>, overlay: Box<dyn Overlay>, servers: Box<dyn ServerStarter>) -> Self {
        Self { hub, probe, overlay, servers, current: Mutex::new(None), inlet: crate::webspeech::SpeechInlet::new() }
    }

    /// Shares the inlet the server delivers Web Speech results to. Must be the same one the server was given.
    pub fn with_inlet(mut self, inlet: Arc<crate::webspeech::SpeechInlet>) -> Self {
        self.inlet = inlet;
        self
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
        let (w, h) = crate::overlay::window::overlay_stage_size(&opts.render_config);
        crate::overlay::window::set_text_room_below(crate::overlay::window::text_room_below(&opts.render_config));
        // The server comes first: if its port is taken the session never starts and no audio thread exists
        // (Requirement 12.6).
        let server = self.servers.start(self.hub.clone())?;
        let handle = Pipeline::start(opts, self.hub.clone(), self.probe.clone())?;
        let id = handle.session_id().to_string();
        self.show_overlay(cli, w, h);
        *cur = Some(Running { handle: Box::new(handle), server, speech_url: None });
        Ok(id)
    }

    fn show_overlay(&self, cli: &CliArgs, w: u32, h: u32) {
        if cli.wants_overlay() {
            if let Err(e) = self.overlay.show(w, h) {
                // A missing overlay must not take the session down: OBS may be all the user needs.
                self.hub.publish(crate::events::schema::SubtitlePayload::Error(crate::error::to_payload(&e)));
            }
        }
    }

    /// Starts a session fed by Chrome's Web Speech API (Requirement 18). Returns the session id and the page URL
    /// Chrome must open. No audio is captured by this app in this mode.
    pub fn start_webspeech(&self, cli: &CliArgs, language: &str, config: crate::events::schema::RenderConfig) -> Result<(String, String), AppError> {
        let mut cur = self.lock();
        if let Some(old) = cur.take() {
            old.handle.stop();
            drop(old.server);
            self.overlay.close();
        }
        let server = self.servers.start(self.hub.clone())?;
        let port = server.addr().map_or(cli.port, |a| a.port());
        let token = uuid::Uuid::new_v4().simple().to_string();
        let url = format!("http://127.0.0.1:{port}/speech.html?token={token}&lang={}", crate::webspeech::chrome_language(language));
        let rx = self.inlet.attach(token);
        let (w, h) = crate::overlay::window::overlay_stage_size(&config);
        crate::overlay::window::set_text_room_below(crate::overlay::window::text_room_below(&config));
        let session_id = uuid::Uuid::new_v4().to_string();
        let handle = crate::webspeech::WebSpeechSession::start(session_id.clone(), rx, self.inlet.clone(), self.hub.clone(), config);
        self.show_overlay(cli, w, h);
        *cur = Some(Running { handle: Box::new(handle), server, speech_url: Some(url.clone()) });
        Ok((session_id, url))
    }

    /// Switches the running session to another caption style: the overlay and OBS redraw their words in the new
    /// look, and the overlay window is resized to fit it. Returns false when no session runs.
    pub fn change_style(&self, config: crate::events::schema::RenderConfig, cli: &CliArgs) -> bool {
        if !self.is_running() {
            return false;
        }
        let (w, h) = crate::overlay::window::overlay_stage_size(&config);
        crate::overlay::window::set_text_room_below(crate::overlay::window::text_room_below(&config));
        if self.hub.change_style(config).is_none() {
            return false;
        }
        if cli.wants_overlay() {
            self.overlay.resize(w, h);
        }
        true
    }

    /// The page Chrome must load, while a Web Speech session runs.
    pub fn speech_url(&self) -> Option<String> {
        self.lock().as_ref().and_then(|r| r.speech_url.clone())
    }

    pub fn stop(&self) {
        let running = self.lock().take();
        if let Some(r) = running {
            r.handle.stop();
            drop(r.server);
        }
        self.inlet.detach();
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
        resized: std::sync::Mutex<Vec<(u32, u32)>>,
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
        fn resize(&self, w: u32, h: u32) {
            self.0.resized.lock().unwrap().push((w, h));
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
    fn style_change_mid_session_restyles_and_resizes_the_overlay() {
        use crate::events::schema::RenderConfig;
        let (m, calls) = manager();
        let neon = RenderConfig::preset("neon").unwrap();
        assert!(!m.change_style(neon.clone(), &CliArgs::default()), "nothing runs yet");
        let mut sub = m.hub.subscribe();
        m.start(opts(&SourceHandle::default()), &CliArgs::default()).unwrap();
        assert!(m.change_style(neon.clone(), &CliArgs::default()));
        assert_eq!(*calls.resized.lock().unwrap(), vec![crate::overlay::window::overlay_stage_size(&neon)]);
        let mut saw = false;
        while let Some(e) = sub.try_recv() {
            saw |= matches!(e.payload, SubtitlePayload::StyleChanged { ref config, .. } if config.style == "neon");
        }
        assert!(saw, "clients hear about the new look");
        // Without an overlay only the clients change.
        assert!(m.change_style(RenderConfig::preset("card").unwrap(), &CliArgs { no_overlay: true, ..CliArgs::default() }));
        assert_eq!(calls.resized.lock().unwrap().len(), 1);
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
    fn web_speech_session_gives_a_tokenised_url_and_stops_cleanly() {
        let (m, calls) = manager();
        let mut sub = m.hub.subscribe();
        let (id, url) = m.start_webspeech(&CliArgs::default(), "id", crate::events::schema::RenderConfig::default_preset()).unwrap();
        assert!(url.starts_with("http://127.0.0.1:8787/speech.html?token=") && url.ends_with("&lang=id-ID"), "{url}");
        let token = url.split("token=").nth(1).unwrap().split('&').next().unwrap();
        assert!(token.len() >= 32, "an unguessable token");
        assert_eq!(m.speech_url().as_deref(), Some(url.as_str()));
        assert!(m.is_running());
        assert_eq!(calls.shown.load(Ordering::SeqCst), 1, "the overlay opens as for any session");
        let first = sub.try_recv().unwrap();
        assert_eq!(first.session_id, id);
        m.stop();
        assert!(!m.is_running() && m.speech_url().is_none());
        let mut last = None;
        while let Some(e) = sub.try_recv() {
            last = Some(e);
        }
        assert!(matches!(last.unwrap().payload, SubtitlePayload::SessionStopped { .. }));
        // A second start replaces the token, so a tab from the first session cannot feed the second.
        let (_, url2) = m.start_webspeech(&CliArgs::default(), "id", crate::events::schema::RenderConfig::default_preset()).unwrap();
        assert_ne!(url, url2);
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
