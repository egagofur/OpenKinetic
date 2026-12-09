//! `okbench`: compares the STT backends on a dataset (Requirement 8).
//!
//! okbench --dataset <dir> [--whisper <model.bin>] [--sherpa <model-dir>] [--lang id] [--no-trim] [--beam N] [--prompt TEXT] [--context] [--out <dir>]

use std::path::PathBuf;

use openkinetic_lib::bench::{run_benchmark, EngineSpec, RealClock};
use openkinetic_lib::speech::{EngineConfig, EngineKind};

fn usage() -> ! {
    eprintln!("usage: okbench --dataset <dir> [--whisper <model.bin>] [--sherpa <model-dir>] [--lang id] [--out <dir>]");
    std::process::exit(2)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut dataset, mut whisper, mut sherpa, mut out) = (None, None, None, PathBuf::from("."));
    let mut lang = "id".to_string();
    let mut no_trim = false;
    let mut decode = openkinetic_lib::speech::whisper::DecodeOptions::default();
    while let Some(a) = args.next() {
        let mut next = || args.next().unwrap_or_else(|| usage());
        match a.as_str() {
            "--dataset" => dataset = Some(PathBuf::from(next())),
            "--whisper" => whisper = Some(PathBuf::from(next())),
            "--sherpa" => sherpa = Some(PathBuf::from(next())),
            "--lang" => lang = next(),
            "--no-trim" => no_trim = true,
            "--beam" => decode.final_beam = next().parse().unwrap_or_else(|_| usage()),
            "--prompt" => decode.base_prompt = next(),
            "--context" => decode.carry_context = true,
            "--out" => out = PathBuf::from(next()),
            _ => usage(),
        }
    }
    let Some(dataset) = dataset else { usage() };
    if whisper.is_none() && sherpa.is_none() {
        usage();
    }

    let mut specs = Vec::new();
    for (name, kind, model) in [("whisper", EngineKind::Whisper, whisper), ("sherpa", EngineKind::Sherpa, sherpa)] {
        if let Some(model) = model {
            let mut cfg = EngineConfig::new(kind, model);
            cfg.language = lang.clone();
            cfg.trim_encoder = !no_trim;
            if kind == EngineKind::Whisper {
                let engine = openkinetic_lib::speech::whisper::new_backend_with(&cfg, decode.clone())
                    .map(|e| Box::new(e) as Box<dyn openkinetic_lib::speech::SpeechEngine>);
                specs.push(EngineSpec { name: name.into(), model: cfg.model_path.clone(), engine });
            } else {
                specs.push(EngineSpec::from_config(name, &cfg));
            }
        }
    }
    let report = run_benchmark(&dataset, &lang, specs, &RealClock::new());
    if let Err(e) = std::fs::create_dir_all(&out) {
        eprintln!("cannot create {}: {e}", out.display());
        std::process::exit(1);
    }
    let stem = format!("okbench-{}", report.unix_time);
    let (json, txt) = (out.join(format!("{stem}.json")), out.join(format!("{stem}.txt")));
    let table = report.to_table();
    if let Err(e) = std::fs::write(&json, report.to_json()).and_then(|_| std::fs::write(&txt, &table)) {
        eprintln!("cannot write results: {e}");
        std::process::exit(1);
    }
    println!("{table}\nwrote {} and {}", json.display(), txt.display());
}
