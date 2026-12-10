//! Whole-session tests: fake audio, stub VAD, scripted engine, real hub, real server, real WebSocket client.
//! The browser half is covered by `cargo run --example obs_demo` and the renderer tests.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use openkinetic_lib::cli::CliArgs;
use openkinetic_lib::events::hub::EventHub;
use openkinetic_lib::events::schema::{StopReason, SubtitleEnvelope, SubtitlePayload, WordOp};
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::metrics::LatencyProbe;
use openkinetic_lib::overlay::Overlay;
use openkinetic_lib::pipeline::PipelineOpts;
use openkinetic_lib::server::assets::AssetSource;
use openkinetic_lib::server::RealServerStarter;
use openkinetic_lib::session::SessionManager;
use openkinetic_lib::speech::mock::{deploy_script, MockEngine};
use openkinetic_lib::testing::{tone, AmplitudeVad, FakeSource, SourceHandle};
use tokio_tungstenite::tungstenite::Message;

struct NoAssets;
impl AssetSource for NoAssets {
    fn get(&self, _: &str) -> Option<(Vec<u8>, &'static str)> {
        None
    }
}

struct NoOverlay;
impl Overlay for NoOverlay {
    fn show(&self, _: u32, _: u32) -> Result<(), openkinetic_lib::error::AppError> {
        Ok(())
    }
    fn close(&self) {}
}

fn manager() -> SessionManager {
    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 4096);
    let servers = RealServerStarter { port: 0, assets: Arc::new(NoAssets), inlet: openkinetic_lib::webspeech::SpeechInlet::new() };
    SessionManager::new(hub, Arc::new(LatencyProbe::new()), Box::new(NoOverlay), Box::new(servers))
}

fn opts(h: &SourceHandle) -> PipelineOpts {
    PipelineOpts::new(Box::new(FakeSource(h.clone())), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)))
}

async fn read_until_stopped<S>(ws: &mut S) -> Vec<SubtitleEnvelope>
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let mut out = vec![];
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("timed out").expect("stream ended").expect("ws error");
        if let Message::Text(t) = msg {
            let env: SubtitleEnvelope = serde_json::from_str(&t).unwrap();
            let stop = matches!(env.payload, SubtitlePayload::SessionStopped { .. });
            out.push(env);
            if stop {
                return out;
            }
        }
    }
}

/// Starts a session on a real port, connects a WebSocket client at once, speaks, stops, returns what arrived.
fn run_once(m: &SessionManager) -> Vec<SubtitleEnvelope> {
    let h = SourceHandle::default();
    m.start(opts(&h), &CliArgs::default()).expect("start");
    let addr = m.server_addr().expect("server address");
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await.expect("connect");
        h.push(&tone(60));
        h.push(&vec![0.0; 20 * 512]);
        // Wait for the final word, then stop.
        let mut seen = vec![];
        while !seen.iter().any(|e: &SubtitleEnvelope| matches!(&e.payload, SubtitlePayload::Word(w) if w.op == WordOp::Commit && w.index == 3)) {
            let msg = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("timed out").unwrap().unwrap();
            if let Message::Text(t) = msg {
                seen.push(serde_json::from_str(&t).unwrap());
            }
        }
        m.stop();
        seen.extend(read_until_stopped(&mut ws).await);
        seen
    })
}

#[test]
fn session_end_to_end_with_mock_audio() {
    let m = manager();
    let got = run_once(&m);
    assert!(matches!(got[0].payload, SubtitlePayload::SessionStarted { .. }));
    assert!(matches!(got.last().unwrap().payload, SubtitlePayload::SessionStopped { reason: StopReason::User }));
    let words: Vec<(WordOp, u32)> = got
        .iter()
        .filter_map(|e| match &e.payload {
            SubtitlePayload::Word(w) => Some((w.op, w.index)),
            _ => None,
        })
        .collect();
    assert!(words.contains(&(WordOp::Add, 0)) && words.contains(&(WordOp::Replace, 2)) && words.contains(&(WordOp::Commit, 3)), "{words:?}");
    assert!(got.windows(2).all(|p| p[1].seq == p[0].seq + 1 || matches!(p[1].payload, SubtitlePayload::Snapshot { .. })), "gapless over the wire");
    assert!(got.iter().all(|e| e.session_id == got[0].session_id));
    assert!(!m.is_running());
    assert!(m.server_addr().is_none(), "the server stops with the session");
}

/// What a session looks like with ids and times removed.
fn shape(env: &[SubtitleEnvelope]) -> Vec<String> {
    env.iter()
        .map(|e| match &e.payload {
            SubtitlePayload::SessionStarted { .. } => format!("{} started", e.seq),
            SubtitlePayload::Snapshot { words } => format!("{} snapshot {}", e.seq, words.len()),
            SubtitlePayload::Word(w) => format!("{} {:?} {}:{} {:?}", e.seq, w.op, w.segment_id, w.index, w.text),
            SubtitlePayload::SessionStopped { reason } => format!("{} stopped {reason:?}", e.seq),
            SubtitlePayload::StyleChanged { config, obs_config } => format!("{} style {} obs={}", e.seq, config.style, obs_config.is_some()),
            SubtitlePayload::Error(p) => format!("{} error {}", e.seq, p.code),
        })
        .collect()
}

#[test]
fn reset_after_stop_matches_fresh_session() {
    // The same manager runs two sessions in a row; the second must look exactly like a first session.
    let reused = manager();
    let first = run_once(&reused);
    let second = run_once(&reused);
    let fresh = run_once(&manager());
    assert_eq!(shape(&second), shape(&fresh));
    assert_eq!(shape(&first), shape(&fresh));
    assert_ne!(first[0].session_id, second[0].session_id, "each session gets its own id");
}
