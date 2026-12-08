//! Benchmark harness (`okbench`, Requirement 8). Runs each STT backend over a dataset of
//! `<subset>/<name>.wav` plus `<name>.txt` reference transcripts and reports accuracy, latency and stability.
//!
//! Each clip is fed as one segment, frame by frame, through the real engine and the real `Reconciler`.
//! Audio arrives on a simulated clock (32 ms per frame, no sleeping); model time is measured on the injected
//! `Clock`. The dataset directory is only read (Requirement 13.5).

pub mod metrics;
pub mod report;

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::audio::{AudioFrame, FRAME_SAMPLES, SAMPLE_RATE};
use crate::speech::reconciler::{Reconciler, ReconcilerConfig, WordOp};
use crate::speech::{create_engine, EngineConfig, SegmentId, SpeechEngine, SpeechError};
use metrics::{cer, percentile, wer};
use report::{BenchReport, EngineReport, Percentiles, SkippedFile, SubsetResult};

pub trait Clock {
    fn now_ns(&self) -> u64;
}

pub struct RealClock(Instant);

impl RealClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for RealClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for RealClock {
    fn now_ns(&self) -> u64 {
        self.0.elapsed().as_nanos() as u64
    }
}

pub struct EngineSpec {
    pub name: String,
    pub model: PathBuf,
    pub engine: Result<Box<dyn SpeechEngine>, SpeechError>,
}

impl EngineSpec {
    pub fn from_config(name: &str, cfg: &EngineConfig) -> Self {
        Self { name: name.to_string(), model: cfg.model_path.clone(), engine: create_engine(cfg) }
    }
}

struct Clip {
    subset: String,
    file: String,
    samples: Vec<f32>,
    reference: String,
}

/// Reads a 16 kHz mono 16-bit PCM WAV.
pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let (mut fmt_ok, mut data) = (false, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let body = &b[(i + 8).min(b.len())..(i + 8 + len).min(b.len())];
        if id == b"fmt " && body.len() >= 16 {
            let format = u16::from_le_bytes([body[0], body[1]]);
            let channels = u16::from_le_bytes([body[2], body[3]]);
            let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            // 1 = PCM, 0xFFFE = extensible (still PCM when 16-bit).
            if !(format == 1 || format == 0xFFFE) || channels != 1 || rate != SAMPLE_RATE || bits != 16 {
                return Err(format!("need 16 kHz mono 16-bit PCM, found {rate} Hz, {channels} ch, {bits}-bit"));
            }
            fmt_ok = true;
        } else if id == b"data" {
            data = Some(body);
        }
        i += 8 + len + (len & 1);
    }
    match (fmt_ok, data) {
        (true, Some(d)) => Ok(d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()),
        (false, _) => Err("missing fmt chunk".into()),
        (_, None) => Err("missing data chunk".into()),
    }
}

fn load_dataset(dir: &Path) -> (Vec<Clip>, Vec<SkippedFile>) {
    let mut clips = Vec::new();
    let mut skipped = Vec::new();
    let mut subsets: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for d in dirs {
            subsets.push((d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), d));
        }
    }
    subsets.push(("root".into(), dir.to_path_buf()));
    for (name, d) in subsets {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut wavs: Vec<PathBuf> =
            rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav"))).collect();
        wavs.sort();
        for wav in wavs {
            let file = format!("{}/{}", name, wav.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            let Ok(reference) = std::fs::read_to_string(wav.with_extension("txt")) else {
                skipped.push(SkippedFile { file, reason: "no reference transcript (.txt)".into() });
                continue;
            };
            match read_wav(&wav) {
                Ok(samples) => clips.push(Clip { subset: name.clone(), file, samples, reference }),
                Err(reason) => skipped.push(SkippedFile { file, reason }),
            }
        }
    }
    (clips, skipped)
}

fn dir_size(p: &Path) -> u64 {
    match std::fs::metadata(p) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => std::fs::read_dir(p).map(|rd| rd.filter_map(|e| e.ok()).map(|e| dir_size(&e.path())).sum()).unwrap_or(0),
        _ => 0,
    }
}

fn sysctl(key: &str) -> Option<String> {
    let out = std::process::Command::new("sysctl").args(["-n", key]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// CPU, OS and core count of this machine (Requirement 15.2).
pub fn machine_description() -> String {
    let cpu = sysctl("machdep.cpu.brand_string").unwrap_or_else(|| "unknown CPU".into());
    let os = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .map_or_else(|| std::env::consts::OS.to_string(), |v| format!("macOS {v}"));
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    format!("{cpu}, {os}, {cores} cores")
}

struct ClipResult {
    wer: f64,
    cer: f64,
    first_partial_ms: Option<f64>,
    final_ms: f64,
    rtf: f64,
    revisions: usize,
    words: usize,
}

fn run_clip(engine: &mut dyn SpeechEngine, clip: &Clip, clock: &dyn Clock, seg: u64) -> Result<ClipResult, SpeechError> {
    let id = SegmentId(seg);
    let mut reconciler = Reconciler::new(ReconcilerConfig::default());
    let mut revisions = 0usize;
    let mut count = |events: Vec<crate::speech::reconciler::WordEvent>| {
        revisions += events.iter().filter(|e| matches!(e.op, WordOp::Replace | WordOp::Remove)).count();
    };
    let (mut compute_ns, mut first_partial_ms) = (0u64, None);
    engine.begin_segment(id)?;
    let frame_ms = FRAME_SAMPLES as f64 * 1000.0 / SAMPLE_RATE as f64;
    for (i, chunk) in clip.samples.chunks(FRAME_SAMPLES).enumerate() {
        let mut samples = [0.0f32; FRAME_SAMPLES];
        samples[..chunk.len()].copy_from_slice(chunk);
        let frame = AudioFrame { samples, seq: i as u64 + 1, captured_at: Instant::now() };
        let t0 = clock.now_ns();
        let partial = engine.push_frame(id, &frame);
        let dt = clock.now_ns().saturating_sub(t0);
        compute_ns += dt;
        if let Some(h) = partial? {
            if first_partial_ms.is_none() {
                first_partial_ms = Some((i as f64 + 1.0) * frame_ms + dt as f64 / 1e6);
            }
            count(reconciler.ingest(h));
        }
    }
    let t0 = clock.now_ns();
    let fin = engine.end_segment(id);
    let final_ns = clock.now_ns().saturating_sub(t0);
    compute_ns += final_ns;
    let fin = fin?;
    let hypothesis = fin.tokens.iter().map(|t| t.text.expose().as_str()).collect::<Vec<_>>().join(" ");
    let words = fin.tokens.len();
    count(reconciler.ingest(fin));
    let audio_s = clip.samples.len() as f64 / SAMPLE_RATE as f64;
    Ok(ClipResult {
        wer: wer(&clip.reference, &hypothesis),
        cer: cer(&clip.reference, &hypothesis),
        first_partial_ms,
        final_ms: final_ns as f64 / 1e6,
        rtf: if audio_s > 0.0 { compute_ns as f64 / 1e9 / audio_s } else { 0.0 },
        revisions,
        words,
    })
}

/// First inference on a model is slow (GPU shader compilation, allocator warm-up). One throwaway segment of
/// silence keeps that one-off cost out of the percentiles.
fn warm_up(engine: &mut dyn SpeechEngine) {
    let id = SegmentId(0);
    if engine.begin_segment(id).is_err() {
        return;
    }
    let frame = AudioFrame { samples: [0.0; FRAME_SAMPLES], seq: 0, captured_at: Instant::now() };
    let frames = vec![frame; 32];
    let _ = engine.push_frames(id, &frames);
    let _ = engine.end_segment(id);
    engine.abort_segment(id);
}

fn pct(v: &[f64]) -> Percentiles {
    Percentiles { p50: percentile(v, 50.0), p95: percentile(v, 95.0) }
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

pub fn run_benchmark(dataset: &Path, language: &str, specs: Vec<EngineSpec>, clock: &dyn Clock) -> BenchReport {
    let (clips, mut skipped) = load_dataset(dataset);
    let mut engines = Vec::new();
    for spec in specs {
        let model = spec.model.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let model_bytes = dir_size(&spec.model);
        let mut engine = match spec.engine {
            Ok(e) => e,
            Err(e) => {
                engines.push(EngineReport {
                    engine: spec.name,
                    model,
                    model_bytes,
                    error: Some(e.to_string()),
                    clips: 0,
                    wer: 0.0,
                    cer: 0.0,
                    subsets: vec![],
                    first_partial_ms: pct(&[]),
                    final_ms: pct(&[]),
                    real_time_factor: pct(&[]),
                    revisions_per_segment: pct(&[]),
                    revisions_per_word: 0.0,
                });
                continue;
            }
        };
        warm_up(engine.as_mut());
        let mut results: Vec<(&Clip, ClipResult)> = Vec::new();
        for (n, clip) in clips.iter().enumerate() {
            match run_clip(engine.as_mut(), clip, clock, n as u64 + 1) {
                Ok(r) => results.push((clip, r)),
                Err(e) => {
                    engine.abort_segment(SegmentId(n as u64 + 1));
                    skipped.push(SkippedFile { file: format!("{} [{}]", clip.file, spec.name), reason: e.to_string() });
                }
            }
        }
        let col = |f: fn(&ClipResult) -> f64| results.iter().map(|(_, r)| f(r)).collect::<Vec<f64>>();
        let firsts: Vec<f64> = results.iter().filter_map(|(_, r)| r.first_partial_ms).collect();
        let mut subset_names: Vec<&str> = results.iter().map(|(c, _)| c.subset.as_str()).collect();
        subset_names.sort();
        subset_names.dedup();
        let subsets = subset_names
            .into_iter()
            .map(|s| {
                let rs: Vec<&ClipResult> = results.iter().filter(|(c, _)| c.subset == s).map(|(_, r)| r).collect();
                SubsetResult {
                    subset: s.to_string(),
                    clips: rs.len(),
                    wer: mean(&rs.iter().map(|r| r.wer).collect::<Vec<_>>()),
                    cer: mean(&rs.iter().map(|r| r.cer).collect::<Vec<_>>()),
                }
            })
            .collect();
        let total_words: usize = results.iter().map(|(_, r)| r.words).sum();
        let total_revisions: usize = results.iter().map(|(_, r)| r.revisions).sum();
        engines.push(EngineReport {
            engine: spec.name,
            model,
            model_bytes,
            error: None,
            clips: results.len(),
            wer: mean(&col(|r| r.wer)),
            cer: mean(&col(|r| r.cer)),
            subsets,
            first_partial_ms: pct(&firsts),
            final_ms: pct(&col(|r| r.final_ms)),
            real_time_factor: pct(&col(|r| r.rtf)),
            revisions_per_segment: pct(&col(|r| r.revisions as f64)),
            revisions_per_word: if total_words == 0 { 0.0 } else { total_revisions as f64 / total_words as f64 },
        });
    }
    BenchReport {
        tool_version: format!("okbench {}", env!("CARGO_PKG_VERSION")),
        unix_time: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        machine: machine_description(),
        language: language.to_string(),
        dataset: dataset.display().to_string(),
        engines,
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::mock::{MockEngine, MockScript};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    pub fn write_wav(path: &Path, seconds: f32, rate: u32, channels: u16) {
        let n = (rate as f32 * seconds) as usize * channels as usize;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n as u32 * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2 * channels as u32).to_le_bytes());
        b.extend_from_slice(&(2 * channels).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n as u32 * 2).to_le_bytes());
        for i in 0..n {
            b.extend_from_slice(&(((i as f32 * 0.05).sin() * 8000.0) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn dataset() -> PathBuf {
        let d = std::env::temp_dir().join(format!("okbench-test-{}-{}", std::process::id(), std::thread::current().name().unwrap_or("t").replace("::", "_")));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("clean-id")).unwrap();
        std::fs::create_dir_all(d.join("mixed-id-en")).unwrap();
        d
    }

    fn tree(d: &Path) -> Vec<(String, u64)> {
        let mut v = vec![];
        for e in walk(d) {
            v.push((e.strip_prefix(d).unwrap().display().to_string(), std::fs::metadata(&e).unwrap().len()));
        }
        v.sort();
        v
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut out = vec![];
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out
    }

    /// Engine whose partial drifts once ("produksi" to "production") and then settles, on a fake clock.
    struct Drift {
        clock: Arc<AtomicU64>,
        inner: MockEngine,
        partial_cost_ns: u64,
        final_cost_ns: u64,
    }
    impl SpeechEngine for Drift {
        fn name(&self) -> &'static str {
            "drift"
        }
        fn begin_segment(&mut self, id: SegmentId) -> Result<(), SpeechError> {
            self.inner.begin_segment(id)
        }
        fn push_frame(&mut self, id: SegmentId, f: &AudioFrame) -> Result<Option<crate::speech::Hypothesis>, SpeechError> {
            let r = self.inner.push_frame(id, f)?;
            if r.is_some() {
                self.clock.fetch_add(self.partial_cost_ns, Ordering::SeqCst);
            }
            Ok(r)
        }
        fn end_segment(&mut self, id: SegmentId) -> Result<crate::speech::Hypothesis, SpeechError> {
            self.clock.fetch_add(self.final_cost_ns, Ordering::SeqCst);
            self.inner.end_segment(id)
        }
        fn abort_segment(&mut self, id: SegmentId) {
            self.inner.abort_segment(id)
        }
    }

    struct FakeClock(Arc<AtomicU64>);
    impl Clock for FakeClock {
        fn now_ns(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    fn drift_script() -> MockScript {
        MockScript {
            partials: vec![vec![("deploy", 0, 300), ("ke", 320, 400), ("produksi", 420, 900)], vec![("deploy", 0, 300), ("ke", 320, 400), ("production", 420, 900)]],
            final_words: vec![("deploy", 0, 300), ("ke", 320, 400), ("production", 420, 900), ("sekarang", 920, 1400)],
        }
    }

    #[test]
    fn revisions_per_segment_counted_from_events_and_timing_uses_the_clock() {
        let d = dataset();
        write_wav(&d.join("mixed-id-en/a.wav"), 2.0, 16_000, 1);
        std::fs::write(d.join("mixed-id-en/a.txt"), "Deploy ke production sekarang.").unwrap();
        let ticks = Arc::new(AtomicU64::new(0));
        let engine = Drift { clock: ticks.clone(), inner: MockEngine::new(drift_script(), 16), partial_cost_ns: 300_000_000, final_cost_ns: 700_000_000 };
        let spec = EngineSpec { name: "drift".into(), model: d.clone(), engine: Ok(Box::new(engine)) };
        let rep = run_benchmark(&d, "id", vec![spec], &FakeClock(ticks));
        let e = &rep.engines[0];
        assert_eq!(e.clips, 1);
        assert_eq!(e.wer, 0.0, "reference and hypothesis match after normalisation");
        // One Replace (produksi to production) across the whole segment.
        assert_eq!((e.revisions_per_segment.p50, e.revisions_per_segment.p95), (1.0, 1.0));
        assert!((e.revisions_per_word - 0.25).abs() < 1e-9, "1 revision over 4 final words");
        // First partial at frame 16 = 512 ms of audio, plus 300 ms of model time.
        assert!((e.first_partial_ms.p50 - 812.0).abs() < 1e-6, "{}", e.first_partial_ms.p50);
        assert!((e.final_ms.p50 - 700.0).abs() < 1e-6);
        // 2 partials x 300 ms + 700 ms final over 2 s of audio.
        assert!((e.real_time_factor.p50 - 0.65).abs() < 0.01, "{}", e.real_time_factor.p50);
        assert_eq!(e.subsets.len(), 1);
        assert_eq!(e.subsets[0].subset, "mixed-id-en");
    }

    #[test]
    fn missing_reference_is_skipped_and_reported() {
        let d = dataset();
        write_wav(&d.join("clean-id/has.wav"), 1.0, 16_000, 1);
        std::fs::write(d.join("clean-id/has.txt"), "halo").unwrap();
        write_wav(&d.join("clean-id/orphan.wav"), 1.0, 16_000, 1);
        write_wav(&d.join("clean-id/stereo.wav"), 1.0, 16_000, 2);
        std::fs::write(d.join("clean-id/stereo.txt"), "halo").unwrap();
        let engine = MockEngine::new(MockScript { partials: vec![], final_words: vec![("halo", 0, 100)] }, 16);
        let spec = EngineSpec { name: "mock".into(), model: d.clone(), engine: Ok(Box::new(engine)) };
        let rep = run_benchmark(&d, "id", vec![spec], &RealClock::new());
        assert_eq!(rep.engines[0].clips, 1);
        let reasons: Vec<(&str, &str)> = rep.skipped.iter().map(|s| (s.file.as_str(), s.reason.as_str())).collect();
        assert!(reasons.iter().any(|(f, r)| f.ends_with("orphan.wav") && r.contains("no reference")), "{reasons:?}");
        assert!(reasons.iter().any(|(f, r)| f.ends_with("stereo.wav") && r.contains("16 kHz mono")), "{reasons:?}");
        assert!(rep.to_table().contains("skipped:"));
    }

    #[test]
    fn engine_that_failed_to_load_is_reported_not_fatal() {
        let d = dataset();
        let failed = EngineSpec {
            name: "whisper".into(),
            model: PathBuf::from("models/missing.bin"),
            engine: Err(SpeechError::ModelLoadFailed { path: "models/missing.bin".into(), reason: "gone".into() }),
        };
        let rep = run_benchmark(&d, "id", vec![failed], &RealClock::new());
        assert!(rep.engines[0].error.as_deref().unwrap().contains("missing.bin"));
        assert!(rep.to_table().contains("unavailable"));
    }

    #[test]
    fn report_json_round_trips_and_has_machine_and_model_version() {
        let d = dataset();
        write_wav(&d.join("clean-id/a.wav"), 1.0, 16_000, 1);
        std::fs::write(d.join("clean-id/a.txt"), "halo").unwrap();
        let model = d.join("ggml-test.bin");
        std::fs::write(&model, vec![0u8; 1234]).unwrap();
        let engine = MockEngine::new(MockScript { partials: vec![], final_words: vec![("halo", 0, 100)] }, 16);
        let spec = EngineSpec { name: "mock".into(), model, engine: Ok(Box::new(engine)) };
        let rep = run_benchmark(&d, "id", vec![spec], &RealClock::new());
        let back = BenchReport::from_json(&rep.to_json()).unwrap();
        assert_eq!(back, rep);
        assert!(!rep.machine.is_empty() && rep.machine.contains("cores"));
        assert_eq!((rep.engines[0].model.as_str(), rep.engines[0].model_bytes), ("ggml-test.bin", 1234));
        assert!(rep.unix_time > 1_700_000_000);
        assert!(!rep.to_json().contains("halo"), "report holds numbers only, never transcripts");
    }

    #[test]
    fn harness_does_not_copy_dataset() {
        let d = dataset();
        write_wav(&d.join("clean-id/a.wav"), 1.0, 16_000, 1);
        std::fs::write(d.join("clean-id/a.txt"), "halo").unwrap();
        let before = tree(&d);
        let engine = MockEngine::new(MockScript { partials: vec![], final_words: vec![("halo", 0, 100)] }, 16);
        let spec = EngineSpec { name: "mock".into(), model: PathBuf::from("none"), engine: Ok(Box::new(engine)) };
        run_benchmark(&d, "id", vec![spec], &RealClock::new());
        assert_eq!(tree(&d), before, "dataset directory must be unchanged");
    }

    #[test]
    fn dataset_contains_mixed_id_en_subset() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio");
        let sub = root.join("mixed-id-en");
        let wavs: Vec<_> = std::fs::read_dir(&sub).expect("fixtures/audio/mixed-id-en exists").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wav")).collect();
        assert!(!wavs.is_empty(), "at least one clip");
        for w in &wavs {
            let txt = std::fs::read_to_string(w.with_extension("txt")).expect("reference transcript");
            assert!(!txt.trim().is_empty());
            assert!(read_wav(w).is_ok(), "{} must be 16 kHz mono 16-bit", w.display());
        }
        let all: String = wavs.iter().map(|w| std::fs::read_to_string(w.with_extension("txt")).unwrap().to_lowercase()).collect();
        assert!(["deploy", "production", "pull request", "merge", "staging", "log"].iter().any(|t| all.contains(t)), "needs English technical terms");
        assert!(root.join("clean-id").is_dir());
    }
}
