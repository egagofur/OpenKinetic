//! The OBS server end to end: real sockets on 127.0.0.1, real WebSocket clients, fake assets.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use openkinetic_lib::events::hub::EventHub;
use openkinetic_lib::events::schema::{RenderConfig, SubtitleEnvelope, SubtitlePayload, TimestampQualityWire, WordOp, WordPayload};
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::server::assets::AssetSource;
use openkinetic_lib::server::{LocalServer, ServerError};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

struct Fake(HashMap<&'static str, (&'static str, &'static str)>);
impl AssetSource for Fake {
    fn get(&self, path: &str) -> Option<(Vec<u8>, &'static str)> {
        self.0.get(path).map(|(body, ct)| (body.as_bytes().to_vec(), *ct))
    }
}

fn assets() -> Arc<dyn AssetSource> {
    Arc::new(Fake(HashMap::from([
        ("obs.html", ("<!doctype html><title>OpenKinetic OBS</title>", "text/html; charset=utf-8")),
        ("assets/app.js", ("console.log(1)", "application/javascript; charset=utf-8")),
    ])))
}

fn hub() -> Arc<EventHub> {
    EventHub::new(Arc::new(RealMonoClock::new()), 1024)
}

fn start(hub: &Arc<EventHub>) -> LocalServer {
    LocalServer::start(0, hub.clone(), assets()).expect("server starts")
}

fn word(op: WordOp, idx: u32, text: &str) -> SubtitlePayload {
    SubtitlePayload::Word(WordPayload {
        op,
        segment_id: 1,
        index: idx,
        text: Some(text.into()),
        start_ms: 0,
        end_ms: 10,
        revision: 1,
        timestamp_quality: TimestampQualityWire::Word,
    })
}

/// Minimal HTTP/1.1 GET over a raw socket. Returns status line and the whole response text.
fn http_get(port: u16, path: &str, host: &str) -> (u16, String) {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let status = out.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (status, out)
}

async fn connect(port: u16, origin: Option<&str>) -> Result<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>, tokio_tungstenite::tungstenite::Error> {
    let mut req = format!("ws://127.0.0.1:{port}/ws").into_client_request().unwrap();
    if let Some(o) = origin {
        req.headers_mut().insert("Origin", o.parse().unwrap());
    }
    tokio_tungstenite::connect_async(req).await.map(|(s, _)| s)
}

async fn next_env<S>(ws: &mut S) -> SubtitleEnvelope
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("timed out").expect("stream ended").expect("ws error");
        if let Message::Text(t) = msg {
            return serde_json::from_str(&t).expect("valid envelope json");
        }
    }
}

#[test]
fn binds_loopback_only() {
    let h = hub();
    let s = start(&h);
    let a = s.local_addr();
    assert!(a.ip().is_loopback() && !a.ip().is_unspecified(), "{a}");
    assert_eq!(a.ip(), std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
}

#[test]
fn serves_obs_page_on_root() {
    let h = hub();
    let s = start(&h);
    let port = s.local_addr().port();
    let (status, body) = http_get(port, "/", &format!("127.0.0.1:{port}"));
    assert_eq!(status, 200);
    assert!(body.contains("text/html") && body.contains("OpenKinetic OBS"), "{body}");
    let (status, body) = http_get(port, "/assets/app.js", &format!("localhost:{port}"));
    assert_eq!(status, 200);
    assert!(body.contains("application/javascript"));
    assert_eq!(http_get(port, "/nope.js", &format!("127.0.0.1:{port}")).0, 404);
    assert_eq!(http_get(port, "/assets/../secret", &format!("127.0.0.1:{port}")).0, 400, "path traversal is refused");
}

#[test]
fn port_in_use_reports_port_and_session_not_started() {
    let busy = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = busy.local_addr().unwrap().port();
    let h = hub();
    let err = LocalServer::start(port, h, assets()).err().expect("must fail");
    assert_eq!(err, ServerError::PortInUse { port });
    let app: openkinetic_lib::error::AppError = err.into();
    let p = openkinetic_lib::error::to_payload(&app);
    assert!(p.message.contains(&port.to_string()) && p.component == "server", "12.6");
}

#[test]
fn shutdown_frees_the_port() {
    let h = hub();
    let mut s = start(&h);
    let port = s.local_addr().port();
    s.shutdown();
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok(), "the port can be reused");
}

#[test]
fn rejects_foreign_origin_and_host() {
    let h = hub();
    let s = start(&h);
    let port = s.local_addr().port();
    assert_eq!(http_get(port, "/", "evil.example").0, 403, "DNS rebinding: wrong Host");
    assert_eq!(http_get(port, "/", &format!("evil.example:{port}")).0, 403);
    assert_eq!(http_get(port, "/", &format!("127.0.0.1:{}", port.wrapping_add(1))).0, 403, "wrong port in Host");
    assert_eq!(http_get(port, "/", &format!("127.0.0.1:{port}")).0, 200);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = connect(port, Some("http://evil.example")).await.err().expect("foreign origin refused");
        assert!(err.to_string().contains("403"), "{err}");
        assert!(connect(port, Some(&format!("http://127.0.0.1:{port}"))).await.is_ok());
        assert!(connect(port, Some(&format!("http://localhost:{port}"))).await.is_ok());
        assert!(connect(port, None).await.is_ok(), "non-browser clients send no Origin");
        let err = connect(port, Some("http://127.0.0.1:1")).await.err().expect("same host, other port");
        assert!(err.to_string().contains("403"));
    });
}

#[test]
fn client_joining_mid_sentence_gets_snapshot_first() {
    let h = hub();
    h.begin_session("s1".into(), RenderConfig::default_preset());
    h.publish(word(WordOp::Add, 0, "deploy"));
    h.publish(word(WordOp::Add, 1, "ke"));
    h.publish(word(WordOp::Commit, 0, "Deploy"));
    let s = start(&h);
    let port = s.local_addr().port();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut ws = connect(port, Some(&format!("http://127.0.0.1:{port}"))).await.unwrap();
        let first = next_env(&mut ws).await;
        assert!(matches!(first.payload, SubtitlePayload::SessionStarted { .. }));
        let snap = next_env(&mut ws).await;
        let SubtitlePayload::Snapshot { words } = &snap.payload else { panic!("second message must be the snapshot") };
        assert_eq!(snap.seq, 4, "snapshot reflects everything published so far");
        assert_eq!(words.iter().map(|w| (w.index, w.text.as_str())).collect::<Vec<_>>(), vec![(0, "Deploy"), (1, "ke")]);
        h.publish(word(WordOp::Add, 2, "production"));
        let live = next_env(&mut ws).await;
        assert_eq!(live.seq, snap.seq + 1, "no gap and no duplicate after the snapshot");
    });
}

#[test]
fn closing_one_client_does_not_affect_another() {
    let h = hub();
    h.begin_session("s1".into(), RenderConfig::default_preset());
    let s = start(&h);
    let port = s.local_addr().port();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut a = connect(port, None).await.unwrap();
        let mut b = connect(port, None).await.unwrap();
        next_env(&mut a).await;
        next_env(&mut a).await;
        next_env(&mut b).await;
        next_env(&mut b).await;
        drop(b); // abrupt close, no handshake
        for i in 0..20 {
            h.publish(word(WordOp::Add, i, "w"));
        }
        for _ in 0..20 {
            assert!(matches!(next_env(&mut a).await.payload, SubtitlePayload::Word(_)));
        }
        let mut c = connect(port, None).await.expect("the server still accepts clients");
        assert!(matches!(next_env(&mut c).await.payload, SubtitlePayload::SessionStarted { .. }));
    });
}

#[test]
fn session_end_reaches_clients_and_a_new_session_restarts_the_sequence() {
    let h = hub();
    h.begin_session("one".into(), RenderConfig::default_preset());
    let s = start(&h);
    let port = s.local_addr().port();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut ws = connect(port, None).await.unwrap();
        next_env(&mut ws).await;
        next_env(&mut ws).await;
        h.end_session(openkinetic_lib::events::schema::StopReason::User);
        assert!(matches!(next_env(&mut ws).await.payload, SubtitlePayload::SessionStopped { .. }));
        h.begin_session("two".into(), RenderConfig::default_preset());
        let e = next_env(&mut ws).await;
        assert_eq!((e.seq, e.session_id.as_str()), (1, "two"));
    });
}

mod speech_input {
    use super::*;
    use futures_util::SinkExt;
    use openkinetic_lib::webspeech::{SpeechInlet, WebSpeechSession};

    async fn connect_speech(port: u16, token: &str, origin: Option<&str>) -> Result<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>, tokio_tungstenite::tungstenite::Error> {
        let mut req = format!("ws://127.0.0.1:{port}/ws/speech?token={token}").into_client_request().unwrap();
        if let Some(o) = origin {
            req.headers_mut().insert("Origin", o.parse().unwrap());
        }
        tokio_tungstenite::connect_async(req).await.map(|(s, _)| s)
    }

    #[test]
    fn chrome_page_results_reach_obs_clients_and_bad_callers_are_refused() {
        let h = hub();
        let inlet = SpeechInlet::new();
        let s = LocalServer::start_with_inlet(0, h.clone(), assets(), inlet.clone()).unwrap();
        let port = s.local_addr().port();
        let rx = inlet.attach("secret-token".into());
        let session = WebSpeechSession::start("ws1".into(), rx, inlet.clone(), h.clone(), RenderConfig::default_preset());
        let origin = format!("http://127.0.0.1:{port}");
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            assert!(connect_speech(port, "wrong", Some(&origin)).await.unwrap_err().to_string().contains("403"), "wrong token");
            assert!(connect_speech(port, "secret-token", Some("http://evil.example")).await.unwrap_err().to_string().contains("403"), "foreign page");
            assert!(connect_speech(port, "secret-token", None).await.unwrap_err().to_string().contains("403"), "no Origin: not our page");

            let mut obs = connect(port, None).await.unwrap();
            next_env(&mut obs).await; // session_started
            next_env(&mut obs).await; // snapshot
            let mut page = connect_speech(port, "secret-token", Some(&origin)).await.unwrap();
            page.send(Message::Text(r#"{"t":"hyp","seg":0,"rev":1,"final":false,"text":"halo","dur_ms":300}"#.into())).await.unwrap();
            page.send(Message::Text("not json".into())).await.unwrap();
            page.send(Message::Text(r#"{"t":"hyp","seg":0,"rev":2,"final":true,"text":"Halo semua","dur_ms":900}"#.into())).await.unwrap();
            let mut seen = vec![];
            while seen.len() < 4 {
                if let SubtitlePayload::Word(w) = next_env(&mut obs).await.payload {
                    seen.push((w.op, w.index, w.text));
                }
            }
            assert_eq!(seen[0], (WordOp::Add, 0, Some("halo".into())));
            assert!(seen.contains(&(WordOp::Commit, 1, Some("semua".into()))), "{seen:?}");

            // Stopping the session closes the page's socket.
            session.stop();
            let closed = tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    match page.next().await {
                        None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return true,
                        _ => {}
                    }
                }
            })
            .await
            .unwrap_or(false);
            assert!(closed, "the page is disconnected when the session ends");
            assert!(connect_speech(port, "secret-token", Some(&origin)).await.is_err(), "the old token no longer works");
        });
    }
}
