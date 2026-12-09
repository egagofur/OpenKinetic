//! Online speech recognition through Google Chrome's Web Speech API (Requirement 18, design D21).
//!
//! Chrome opens `speech.html` from the local server. The page runs `webkitSpeechRecognition` (Chrome sends the
//! audio to Google) and posts each interim and final result back over `/ws/speech`. Results go through the same
//! `Reconciler` and `EventHub` as the local engines, so the overlay and OBS behave the same.
//!
//! Opt-in only: audio leaves the device, which the local engines never do (Requirement 13.1). Nothing in this
//! module makes a network request itself; Chrome does.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};
use serde::Deserialize;

use crate::error::AppError;
use crate::events::hub::EventHub;
use crate::events::schema::{ErrorPayload, RenderConfig, StopReason, SubtitlePayload};
use crate::events::word_event_to_payload;
use crate::speech::reconciler::{Reconciler, ReconcilerConfig};
use crate::speech::{Hypothesis, SegmentId, TimestampQuality, Token};

/// Longest transcript accepted from the page for one result.
pub const MAX_TEXT_CHARS: usize = 4000;
const MAX_WORDS: usize = 200;
/// The same error is reported at most once per this window, so a flapping connection does not flood the panel.
const ERROR_REPEAT: Duration = Duration::from_secs(10);

/// One message from the page. Unknown fields are ignored; unknown types are rejected by serde.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum PageMessage {
    /// One result of the recognizer. `seg` is the page's own counter; `rev` rises for every update of it.
    Hyp {
        seg: u32,
        rev: u32,
        #[serde(rename = "final")]
        is_final: bool,
        text: String,
        #[serde(default)]
        dur_ms: u32,
    },
    /// A `SpeechRecognitionErrorEvent.error` code such as "not-allowed" or "network".
    Error { code: String },
    Listening,
}

#[derive(Debug)]
pub enum Inbound {
    Connected { conn: u64 },
    Message { conn: u64, msg: PageMessage },
    Disconnected { conn: u64 },
    Stop,
}

struct Target {
    token: String,
    tx: Sender<Inbound>,
    next_conn: u64,
}

/// Where the server delivers page messages. Holds at most one session; the token in the page URL selects it.
#[derive(Default)]
pub struct SpeechInlet {
    target: Mutex<Option<Target>>,
}

/// A page connection accepted by `SpeechInlet::connect`.
pub struct Connection {
    pub conn: u64,
    token: String,
    tx: Sender<Inbound>,
}

impl Connection {
    /// Forwards a message. Returns false when the session is gone and the socket should close.
    pub fn send(&self, inlet: &SpeechInlet, msg: PageMessage) -> bool {
        inlet.is_current(&self.token) && self.tx.send(Inbound::Message { conn: self.conn, msg }).is_ok()
    }

    pub fn is_current(&self, inlet: &SpeechInlet) -> bool {
        inlet.is_current(&self.token)
    }

    pub fn close(self) {
        let _ = self.tx.send(Inbound::Disconnected { conn: self.conn });
    }
}

impl SpeechInlet {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Target>> {
        self.target.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens the inlet for a session. Any previous session's pages are cut off.
    pub fn attach(&self, token: String) -> Receiver<Inbound> {
        let (tx, rx) = unbounded();
        *self.lock() = Some(Target { token, tx, next_conn: 1 });
        rx
    }

    pub fn detach(&self) {
        if let Some(t) = self.lock().take() {
            let _ = t.tx.send(Inbound::Stop);
        }
    }

    fn is_current(&self, token: &str) -> bool {
        self.lock().as_ref().is_some_and(|t| t.token == token)
    }

    /// Accepts a page that presents the current session's token.
    pub fn connect(&self, token: &str) -> Option<Connection> {
        let mut g = self.lock();
        let t = g.as_mut().filter(|t| !t.token.is_empty() && constant_time_eq(t.token.as_bytes(), token.as_bytes()))?;
        let conn = t.next_conn;
        t.next_conn += 1;
        let _ = t.tx.send(Inbound::Connected { conn });
        Some(Connection { conn, token: t.token.clone(), tx: t.tx.clone() })
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Words of `text` with times spread evenly over `dur_ms` in proportion to their length. Web Speech gives no
/// timing, so the result is `Approximate` (same rule as Requirement 7.4).
pub fn words_from_text(text: &str, dur_ms: u32) -> Vec<Token> {
    let text: String = text.chars().take(MAX_TEXT_CHARS).collect();
    let words: Vec<&str> = text.split_whitespace().take(MAX_WORDS).collect();
    let total: usize = words.iter().map(|w| w.chars().count()).sum::<usize>().max(1);
    let mut acc = 0usize;
    words
        .iter()
        .map(|w| {
            let start = (dur_ms as u64 * acc as u64 / total as u64) as u32;
            acc += w.chars().count();
            let end = (dur_ms as u64 * acc as u64 / total as u64) as u32;
            Token::new(w, start, end.max(start))
        })
        .collect()
}

/// User-facing payload for a Web Speech error code, or `None` for codes that are part of normal operation.
/// The code comes from the page and is never echoed unless it is one we know.
pub fn error_payload(code: &str) -> Option<ErrorPayload> {
    let (code_out, message, hint): (&str, &str, &str) = match code {
        "no-speech" | "aborted" => return None,
        "not-allowed" | "service-not-allowed" => (
            "WebSpeechPermission",
            "Chrome tidak diizinkan memakai mikrofon.",
            "Di tab Chrome, klik ikon di kiri alamat, izinkan Microphone untuk 127.0.0.1, lalu muat ulang tab.",
        ),
        "audio-capture" => (
            "WebSpeechNoMic",
            "Chrome tidak menemukan mikrofon.",
            "Pilih mikrofon di chrome://settings/content/microphone, lalu muat ulang tab.",
        ),
        "network" => (
            "WebSpeechNetwork",
            "Chrome tidak bisa menghubungi layanan suara Google.",
            "Periksa koneksi internet. Mode ini butuh internet; mesin Whisper bekerja tanpa internet.",
        ),
        "language-not-supported" => (
            "WebSpeechLanguage",
            "Bahasa tidak didukung oleh layanan suara Chrome.",
            "Pakai id-ID atau en-US.",
        ),
        _ => ("WebSpeechError", "Pengenal suara Chrome berhenti karena kesalahan.", "Muat ulang tab Chrome. Jika berulang, pakai mesin Whisper."),
    };
    Some(ErrorPayload { component: "speech".into(), code: code_out.into(), message: message.into(), hint: hint.into(), fatal: false })
}

pub struct WebSpeechSession {
    session_id: String,
    stop: Arc<AtomicBool>,
    inlet: Arc<SpeechInlet>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl WebSpeechSession {
    /// Starts a session on `hub` fed by `rx` (from `SpeechInlet::attach`).
    pub fn start(session_id: String, rx: Receiver<Inbound>, inlet: Arc<SpeechInlet>, hub: Arc<EventHub>, config: RenderConfig) -> Self {
        hub.begin_session(session_id.clone(), config);
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("openkinetic-webspeech".into())
                .spawn(move || run(rx, &hub, &stop))
                .expect("spawn web speech thread")
        };
        Self { session_id, stop, inlet, thread: Mutex::new(Some(thread)) }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.inlet.detach();
        if let Some(t) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = t.join();
        }
    }

    pub fn is_finished(&self) -> bool {
        self.thread.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(true, |t| t.is_finished())
    }
}

impl Drop for WebSpeechSession {
    fn drop(&mut self) {
        self.stop();
    }
}

fn publish_events(hub: &EventHub, events: Vec<crate::speech::reconciler::WordEvent>) {
    for e in events {
        hub.publish(SubtitlePayload::Word(word_event_to_payload(&e)));
    }
}

fn run(rx: Receiver<Inbound>, hub: &EventHub, stop: &AtomicBool) {
    // Chrome's interim text is already its best guess, and a word that leaves it has usually moved to the next
    // result. Keeping it for a few revisions (the Whisper setting) would show it twice.
    let mut rec = Reconciler::new(ReconcilerConfig { max_missing_revisions: 0, ..ReconcilerConfig::default() });
    // Page segment numbers restart when the page reloads, so each connection gets its own id space.
    let mut ids: HashMap<(u64, u32), SegmentId> = HashMap::new();
    let mut open: HashMap<u64, HashSet<SegmentId>> = HashMap::new();
    let mut next_id = 1u64;
    let mut last_error: HashMap<String, Instant> = HashMap::new();
    let mut report = |hub: &EventHub, p: ErrorPayload| {
        let now = Instant::now();
        if last_error.get(&p.code).is_some_and(|t| now.duration_since(*t) < ERROR_REPEAT) {
            return;
        }
        last_error.insert(p.code.clone(), now);
        hub.publish(SubtitlePayload::Error(p));
    };

    loop {
        let msg = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) if !stop.load(Ordering::SeqCst) => continue,
            Err(_) => break,
        };
        match msg {
            Inbound::Stop => break,
            Inbound::Connected { conn } => {
                open.entry(conn).or_default();
            }
            Inbound::Disconnected { conn } => {
                for id in open.remove(&conn).unwrap_or_default() {
                    publish_events(hub, rec.abort_segment(id));
                }
                if !stop.load(Ordering::SeqCst) {
                    report(
                        hub,
                        ErrorPayload {
                            component: "speech".into(),
                            code: "WebSpeechDisconnected".into(),
                            message: "Tab pengenal suara di Chrome tertutup atau terputus.".into(),
                            hint: "Klik \"Buka di Chrome\" di panel untuk membukanya lagi.".into(),
                            fatal: false,
                        },
                    );
                }
            }
            Inbound::Message { conn, msg } => match msg {
                PageMessage::Listening => {}
                PageMessage::Error { code } => {
                    if let Some(p) = error_payload(&code) {
                        report(hub, p);
                    }
                }
                PageMessage::Hyp { seg, rev, is_final, text, dur_ms } => {
                    let id = *ids.entry((conn, seg)).or_insert_with(|| {
                        let id = SegmentId(next_id);
                        next_id += 1;
                        id
                    });
                    let set = open.entry(conn).or_default();
                    if is_final {
                        set.remove(&id);
                    } else {
                        set.insert(id);
                    }
                    let h = Hypothesis {
                        segment_id: id,
                        revision: rev,
                        is_final,
                        tokens: words_from_text(&text, dur_ms),
                        timestamp_quality: TimestampQuality::Approximate,
                    };
                    publish_events(hub, rec.ingest(h));
                }
            },
        }
    }
    // Words still tentative when the session ends are committed, as with the local engines.
    for id in rec.open_segments() {
        publish_events(hub, rec.abort_segment(id));
    }
    hub.end_session(StopReason::User);
}

/// Opens `url` in Google Chrome. Other browsers either lack the API or block Google's speech service.
pub fn open_in_chrome(url: &str) -> Result<(), AppError> {
    let status = std::process::Command::new("open").args(["-a", "Google Chrome", url]).status();
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err(AppError::ChromeNotFound { url: url.to_string() }),
    }
}

/// BCP-47 tag Chrome expects for an app language code.
pub fn chrome_language(lang: &str) -> &'static str {
    match lang {
        "en" => "en-US",
        _ => "id-ID",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::schema::{SubtitleEnvelope, WordOp};
    use crate::events::ManualClock;

    fn hub() -> Arc<EventHub> {
        EventHub::new(Arc::new(ManualClock::default()), 1024)
    }

    fn hyp(seg: u32, rev: u32, fin: bool, text: &str) -> PageMessage {
        PageMessage::Hyp { seg, rev, is_final: fin, text: text.into(), dur_ms: 1000 }
    }

    fn words(env: &[SubtitleEnvelope]) -> Vec<(WordOp, u64, u32, Option<String>)> {
        env.iter()
            .filter_map(|e| match &e.payload {
                SubtitlePayload::Word(w) => Some((w.op, w.segment_id, w.index, w.text.clone())),
                _ => None,
            })
            .collect()
    }

    fn drain(sub: &mut crate::events::hub::Subscription) -> Vec<SubtitleEnvelope> {
        std::iter::from_fn(|| sub.try_recv()).collect()
    }

    /// Starts a session, runs `f` with a connected page, stops, returns everything the hub published.
    fn session(f: impl FnOnce(&SpeechInlet, &Connection)) -> Vec<SubtitleEnvelope> {
        let (h, inlet) = (hub(), SpeechInlet::new());
        let mut sub = h.subscribe();
        let rx = inlet.attach("tok".into());
        let s = WebSpeechSession::start("s1".into(), rx, inlet.clone(), h.clone(), RenderConfig::default_preset());
        let page = inlet.connect("tok").expect("token accepted");
        f(&inlet, &page);
        std::thread::sleep(Duration::from_millis(100));
        s.stop();
        drain(&mut sub)
    }

    #[test]
    fn page_results_become_word_events_and_the_final_commits() {
        let got = session(|inlet, page| {
            assert!(page.send(inlet, hyp(0, 1, false, "tolong deploy")));
            assert!(page.send(inlet, hyp(0, 2, false, "tolong deploy ke produk")));
            assert!(page.send(inlet, hyp(0, 3, true, "Tolong deploy ke production sekarang")));
        });
        let w = words(&got);
        assert!(w.contains(&(WordOp::Add, 1, 0, Some("tolong".into()))), "{w:?}");
        assert!(w.contains(&(WordOp::Replace, 1, 3, Some("production".into()))), "{w:?}");
        assert!(w.contains(&(WordOp::Commit, 1, 4, Some("sekarang".into()))), "{w:?}");
        assert!(matches!(got[0].payload, SubtitlePayload::SessionStarted { .. }));
        assert!(matches!(got.last().unwrap().payload, SubtitlePayload::SessionStopped { reason: StopReason::User }));
    }

    #[test]
    fn a_word_that_leaves_the_interim_text_is_removed_at_once() {
        let got = session(|inlet, page| {
            page.send(inlet, hyp(0, 1, false, "hello guys"));
            page.send(inlet, hyp(0, 2, false, "hello"));
            page.send(inlet, hyp(1, 1, false, "guys"));
        });
        let w = words(&got);
        let i_remove = w.iter().position(|x| *x == (WordOp::Remove, 1, 1, None)).expect("removed");
        let i_add = w.iter().position(|x| *x == (WordOp::Add, 2, 0, Some("guys".into()))).expect("added");
        assert!(i_remove < i_add, "never on screen twice: {w:?}");
    }

    #[test]
    fn a_reloaded_page_gets_fresh_segment_ids() {
        let (h, inlet) = (hub(), SpeechInlet::new());
        let mut sub = h.subscribe();
        let rx = inlet.attach("tok".into());
        let s = WebSpeechSession::start("s".into(), rx, inlet.clone(), h.clone(), RenderConfig::default_preset());
        let first = inlet.connect("tok").unwrap();
        first.send(&inlet, hyp(0, 1, true, "satu"));
        first.close();
        // After a reload the page counts from 0 again; its words must not be swallowed by segment 1's tombstone.
        let second = inlet.connect("tok").unwrap();
        assert_ne!(first_conn(&second), 1);
        second.send(&inlet, hyp(0, 1, true, "dua"));
        std::thread::sleep(Duration::from_millis(100));
        s.stop();
        let w = words(&drain(&mut sub));
        assert!(w.contains(&(WordOp::Commit, 1, 0, Some("satu".into()))));
        assert!(w.contains(&(WordOp::Commit, 2, 0, Some("dua".into()))), "{w:?}");
    }

    fn first_conn(c: &Connection) -> u64 {
        c.conn
    }

    #[test]
    fn a_closed_tab_commits_what_was_shown_and_is_reported_once() {
        let got = session(|inlet, page| {
            page.send(inlet, hyp(0, 1, false, "halo semua"));
            std::thread::sleep(Duration::from_millis(50));
            let again = inlet.connect("tok").unwrap();
            // Two disconnects in a row produce one notice.
            Connection { conn: page.conn, token: "tok".into(), tx: page.tx.clone() }.close();
            again.close();
        });
        let w = words(&got);
        assert!(w.iter().filter(|x| x.0 == WordOp::Commit).count() == 2, "{w:?}");
        let notices: Vec<_> = got
            .iter()
            .filter_map(|e| match &e.payload {
                SubtitlePayload::Error(p) => Some(p.code.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(notices, vec!["WebSpeechDisconnected"]);
    }

    #[test]
    fn wrong_or_stale_tokens_are_refused() {
        let inlet = SpeechInlet::new();
        assert!(inlet.connect("x").is_none(), "no session");
        let _rx = inlet.attach("right".into());
        assert!(inlet.connect("wrong").is_none());
        assert!(inlet.connect("").is_none());
        let c = inlet.connect("right").unwrap();
        let _rx2 = inlet.attach("next".into());
        assert!(!c.send(&inlet, hyp(0, 1, true, "x")), "a page from the previous session is cut off");
        inlet.detach();
        assert!(inlet.connect("next").is_none());
    }

    #[test]
    fn error_codes_map_to_hints_and_normal_codes_are_silent() {
        assert!(error_payload("no-speech").is_none());
        assert!(error_payload("aborted").is_none());
        let p = error_payload("not-allowed").unwrap();
        assert_eq!((p.component.as_str(), p.code.as_str(), p.fatal), ("speech", "WebSpeechPermission", false));
        assert!(p.hint.contains("Microphone"));
        assert!(error_payload("network").unwrap().hint.contains("internet"));
        let unknown = error_payload("<script>alert(1)</script>").unwrap();
        assert!(!unknown.message.contains("script") && !unknown.hint.contains("script"), "page text is never echoed");
    }

    #[test]
    fn repeated_errors_are_rate_limited() {
        let got = session(|inlet, page| {
            for _ in 0..5 {
                page.send(inlet, PageMessage::Error { code: "network".into() });
            }
        });
        let n = got.iter().filter(|e| matches!(&e.payload, SubtitlePayload::Error(p) if p.code == "WebSpeechNetwork")).count();
        assert_eq!(n, 1);
    }

    #[test]
    fn words_are_split_with_even_approximate_times_and_capped() {
        let w = words_from_text("  satu dua  tiga ", 1200);
        let got: Vec<(String, u32, u32)> = w.iter().map(|t| (t.text.expose().clone(), t.start_ms, t.end_ms)).collect();
        // 11 characters over 1200 ms: 4, 3 and 4 of them.
        assert_eq!(got, vec![("satu".into(), 0, 436), ("dua".into(), 436, 763), ("tiga".into(), 763, 1200)]);
        assert!(words_from_text("", 100).is_empty());
        assert_eq!(words_from_text(&"a ".repeat(1000), 10).len(), MAX_WORDS);
        assert!(words_from_text(&"x".repeat(10_000), 10)[0].text.expose().chars().count() <= MAX_TEXT_CHARS);
    }

    #[test]
    fn page_messages_parse_and_reject_unknown_types() {
        let m: PageMessage = serde_json::from_str(r#"{"t":"hyp","seg":2,"rev":5,"final":true,"text":"halo","dur_ms":800,"extra":1}"#).unwrap();
        assert_eq!(m, PageMessage::Hyp { seg: 2, rev: 5, is_final: true, text: "halo".into(), dur_ms: 800 });
        assert!(serde_json::from_str::<PageMessage>(r#"{"t":"exec","cmd":"rm"}"#).is_err());
        assert_eq!(serde_json::from_str::<PageMessage>(r#"{"t":"listening"}"#).unwrap(), PageMessage::Listening);
    }

    #[test]
    fn chrome_language_tags() {
        assert_eq!((chrome_language("id"), chrome_language("en"), chrome_language("xx")), ("id-ID", "en-US", "id-ID"));
    }
}
