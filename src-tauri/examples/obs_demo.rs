//! Serves the built OBS page (run `pnpm build` first) and plays a scripted sentence, so the whole
//! chain (hub, WebSocket, animation engine, CSS) can be watched in a browser or in OBS without a microphone.
//!
//!   cargo run --example obs_demo -- [port]     then open http://127.0.0.1:<port>/

use std::sync::Arc;
use std::time::Duration;

use openkinetic_lib::events::hub::EventHub;
use openkinetic_lib::events::schema::{RenderConfig, StopReason, SubtitlePayload, TimestampQualityWire, WordOp, WordPayload};
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::server::assets::EmbeddedAssets;
use openkinetic_lib::server::LocalServer;

fn word(op: WordOp, seg: u64, idx: u32, text: Option<&str>) -> SubtitlePayload {
    SubtitlePayload::Word(WordPayload {
        op,
        segment_id: seg,
        index: idx,
        text: text.map(String::from),
        start_ms: 0,
        end_ms: 0,
        revision: 1,
        timestamp_quality: TimestampQualityWire::Word,
    })
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(8787);
    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 1024);
    let server = LocalServer::start(port, hub.clone(), Arc::new(EmbeddedAssets)).expect("start server");
    println!("OBS page: http://{}/", server.local_addr());
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    wait(3000);
    let mut cfg = RenderConfig::default_preset();
    cfg.max_width_px = 900;
    cfg.max_height_px = 200;
    hub.begin_session("demo".into(), cfg);

    // Sentence 1: partials drift ("product" becomes "production"), then the final commits.
    for (i, w) in ["Deploy", "ke", "product"].iter().enumerate() {
        hub.publish(word(WordOp::Add, 1, i as u32, Some(w)));
        wait(350);
    }
    hub.publish(word(WordOp::Replace, 1, 2, Some("production")));
    wait(400);
    hub.publish(word(WordOp::Add, 1, 3, Some("sekarang")));
    wait(600);
    for (i, w) in ["Deploy", "ke", "production", "sekarang."].iter().enumerate() {
        hub.publish(word(WordOp::Commit, 1, i as u32, Some(w)));
    }
    wait(1500);
    // Sentence 2 starts while sentence 1 is still on screen.
    for (i, w) in ["Terima", "kasih", "semuanya"].iter().enumerate() {
        hub.publish(word(WordOp::Add, 2, i as u32, Some(w)));
        wait(300);
    }
    for (i, w) in ["Terima", "kasih", "semuanya."].iter().enumerate() {
        hub.publish(word(WordOp::Commit, 2, i as u32, Some(w)));
    }
    wait(9000);
    hub.end_session(StopReason::User);
    wait(1000);
}
