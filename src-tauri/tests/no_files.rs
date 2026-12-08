//! Requirement 13.2: a session writes nothing to disk. Own test binary because it changes the working
//! directory and TMPDIR for the whole process.

use std::sync::Arc;
use std::time::{Duration, Instant};

use openkinetic_lib::events::hub::EventHub;
use openkinetic_lib::events::schema::SubtitlePayload;
use openkinetic_lib::events::RealMonoClock;
use openkinetic_lib::metrics::LatencyProbe;
use openkinetic_lib::pipeline::{Pipeline, PipelineOpts};
use openkinetic_lib::speech::mock::{deploy_script, MockEngine};
use openkinetic_lib::testing::{tone, AmplitudeVad, FakeSource, SourceHandle};

fn entries(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn no_files_written_during_session() {
    let sandbox = std::env::temp_dir().join(format!("ok-nofiles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&sandbox);
    let (cwd, tmp) = (sandbox.join("cwd"), sandbox.join("tmp"));
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_current_dir(&cwd).unwrap();
    std::env::set_var("TMPDIR", &tmp);

    let hub = EventHub::new(Arc::new(RealMonoClock::new()), 1024);
    let handle = SourceHandle::default();
    let opts = PipelineOpts::new(Box::new(FakeSource(handle.clone())), Box::new(AmplitudeVad), Box::new(MockEngine::new(deploy_script(), 16)));
    let session = Pipeline::start(opts, hub.clone(), Arc::new(LatencyProbe::new())).unwrap();
    let mut sub = hub.subscribe();
    handle.push(&tone(60));
    handle.push(&vec![0.0; 20 * 512]);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut words = 0;
    while Instant::now() < deadline && words < 8 {
        match sub.try_recv() {
            Some(e) if matches!(e.payload, SubtitlePayload::Word(_)) => words += 1,
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    assert!(words >= 8, "the session produced words");
    session.stop();

    assert_eq!(entries(&cwd), Vec::<String>::new(), "nothing in the working directory");
    assert_eq!(entries(&tmp), Vec::<String>::new(), "nothing in TMPDIR");
    let _ = std::fs::remove_dir_all(&sandbox);
}
