//! Starts the local server and a Web Speech session, prints the page URL, and prints captions as the hub
//! publishes them. For trying the Chrome engine without the desktop app (run `pnpm build` first).
//!
//!   cargo run --example webspeech_demo -- [seconds] [port]

use std::sync::Arc;
use std::time::{Duration, Instant};

use openkinetic_lib::events::hub::EventHub;
use openkinetic_lib::events::schema::{RenderConfig, SubtitlePayload, WordOp};
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::server::assets::EmbeddedAssets;
use openkinetic_lib::server::LocalServer;
use openkinetic_lib::webspeech::{SpeechInlet, WebSpeechSession};

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(40);
    let port: u16 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(8795);
    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 4096);
    let inlet = SpeechInlet::new();
    let server = LocalServer::start_with_inlet(port, hub.clone(), Arc::new(EmbeddedAssets), inlet.clone()).expect("server");
    let token = "demo-token-0123456789abcdef0123";
    let rx = inlet.attach(token.into());
    let mut sub = hub.subscribe();
    let session = WebSpeechSession::start("demo".into(), rx, inlet, hub, RenderConfig::default_preset());
    println!("URL http://{}/speech.html?token={token}&lang=id-ID", server.local_addr());
    let mut screen: std::collections::BTreeMap<(u64, u32), (String, bool)> = Default::default();
    let t0 = Instant::now();
    let mut last = String::new();
    while t0.elapsed() < Duration::from_secs(secs) {
        while let Some(e) = sub.try_recv() {
            match e.payload {
                SubtitlePayload::Word(w) => {
                    let k = (w.segment_id, w.index);
                    match w.op {
                        WordOp::Add | WordOp::Replace => {
                            screen.insert(k, (w.text.unwrap_or_default(), false));
                        }
                        WordOp::Commit => {
                            screen.insert(k, (w.text.unwrap_or_default(), true));
                        }
                        WordOp::Remove => {
                            screen.remove(&k);
                        }
                    }
                    let now: String = screen.values().map(|(t, c)| if *c { t.clone() } else { format!("~{t}") }).collect::<Vec<_>>().join(" ");
                    if now != last {
                        println!("[{:5.1}s] {now}", t0.elapsed().as_secs_f64());
                        last = now;
                    }
                }
                SubtitlePayload::Error(p) => println!("[{:5.1}s] ERROR {} {}", t0.elapsed().as_secs_f64(), p.code, p.message),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    session.stop();
}
