//! Serves the built OBS page (run `pnpm build` first) and plays a scripted sentence, so the whole
//! chain (hub, WebSocket, animation engine, CSS) can be watched in a browser or in OBS without a microphone.
//!
//!   cargo run --example obs_demo -- [port] [obs_style] [rounds] [sessions]     then open http://127.0.0.1:<port>/
//!
//! `obs_style` is the look OBS gets (default "ael-run"; "same" draws the overlay's pop style). `rounds` repeats
//! the script (default 1) so a look can be inspected for a while. `sessions` stops and starts the session that many
//! times on the same server (default 1), the way the panel's Stop and Start do.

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
    let obs_style = std::env::args().nth(2).unwrap_or_else(|| "ael-run".into());
    let rounds: u32 = std::env::args().nth(3).and_then(|r| r.parse().ok()).unwrap_or(1);
    let sessions: u32 = std::env::args().nth(4).and_then(|r| r.parse().ok()).unwrap_or(1);
    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 1024);
    let server = LocalServer::start(port, hub.clone(), Arc::new(EmbeddedAssets)).expect("start server");
    println!("OBS page: http://{}/", server.local_addr());
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    wait(3000);
    let cfg = RenderConfig::preset("pop").expect("pop preset");
    hub.set_obs_config(if obs_style == "same" { None } else { Some(RenderConfig::preset(&obs_style).expect("known OBS style")) });
    for session in 0..sessions {
        hub.begin_session(format!("demo-{session}"), cfg.clone());
        for round in 0..rounds {
            play(&hub, 3 + round as u64 * 3, &wait);
        }
        wait(if session + 1 == sessions { 9000 } else { 2000 });
        hub.end_session(StopReason::User);
        wait(if session + 1 == sessions { 1000 } else { 2000 });
    }
}

fn play(hub: &EventHub, first_seg: u64, wait: &dyn Fn(u64)) {

    let (s1, s2, s3) = (first_seg, first_seg + 1, first_seg + 2);
    // Sentence 1: partials drift ("product" becomes "production"), then the final commits.
    for (i, w) in ["Deploy", "ke", "product"].iter().enumerate() {
        hub.publish(word(WordOp::Add, s1, i as u32, Some(w)));
        wait(350);
    }
    hub.publish(word(WordOp::Replace, s1, 2, Some("production")));
    wait(400);
    hub.publish(word(WordOp::Add, s1, 3, Some("sekarang")));
    wait(600);
    for (i, w) in ["Deploy", "ke", "production", "sekarang."].iter().enumerate() {
        hub.publish(word(WordOp::Commit, s1, i as u32, Some(w)));
    }
    wait(1500);
    // Sentence 2 starts while sentence 1 is still on screen.
    for (i, w) in ["Terima", "kasih", "semuanya"].iter().enumerate() {
        hub.publish(word(WordOp::Add, s2, i as u32, Some(w)));
        wait(300);
    }
    for (i, w) in ["Terima", "kasih", "semuanya."].iter().enumerate() {
        hub.publish(word(WordOp::Commit, s2, i as u32, Some(w)));
    }
    wait(1200);
    // Sentence 3 is long enough to fill two lines and turn the page.
    let long = "jadi kalian semua orang bisa bikin subtitle keren banget buat live streaming tanpa ribet sama sekali";
    let words: Vec<&str> = long.split(' ').collect();
    for (i, w) in words.iter().enumerate() {
        hub.publish(word(WordOp::Add, s3, i as u32, Some(w)));
        wait(320);
    }
    for (i, w) in words.iter().enumerate() {
        hub.publish(word(WordOp::Commit, s3, i as u32, Some(w)));
    }
    wait(1500);
}
