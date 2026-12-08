//! Benchmark results. Contains numbers only: no audio and no transcripts (Requirement 13.4).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Percentiles {
    pub p50: f64,
    pub p95: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SubsetResult {
    pub subset: String,
    pub clips: usize,
    pub wer: f64,
    pub cer: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EngineReport {
    pub engine: String,
    /// Model file or directory name and its total size in bytes.
    pub model: String,
    pub model_bytes: u64,
    /// Set when the engine could not be created. Other fields are then empty.
    pub error: Option<String>,
    pub clips: usize,
    pub wer: f64,
    pub cer: f64,
    pub subsets: Vec<SubsetResult>,
    /// Milliseconds of audio time until the first partial, plus the time the model needed to produce it.
    pub first_partial_ms: Percentiles,
    /// Milliseconds the model needs after the segment closes to return the final hypothesis.
    pub final_ms: Percentiles,
    /// Compute time divided by audio duration, per clip.
    pub real_time_factor: Percentiles,
    /// Replace and Remove events per segment after reconciliation (Requirement 8.4).
    pub revisions_per_segment: Percentiles,
    /// Replace and Remove events per final word, averaged over all clips.
    pub revisions_per_word: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SkippedFile {
    pub file: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BenchReport {
    pub tool_version: String,
    pub unix_time: u64,
    /// CPU, OS version and core count of the machine that produced the numbers (Requirement 15.2).
    pub machine: String,
    pub language: String,
    pub dataset: String,
    pub engines: Vec<EngineReport>,
    pub skipped: Vec<SkippedFile>,
}

impl BenchReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("report serialises")
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }

    /// Plain-text summary table (Requirement 8.6).
    pub fn to_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("OpenKinetic benchmark ({})\nmachine: {}\nlanguage: {}\ndataset: {}\n\n", self.tool_version, self.machine, self.language, self.dataset));
        out.push_str(&format!(
            "{:<10} {:>6} {:>7} {:>7} {:>16} {:>14} {:>12} {:>12} {:>9}\n",
            "engine", "clips", "WER", "CER", "1st partial ms", "final ms", "RTF", "rev/segment", "rev/word"
        ));
        out.push_str(&format!("{:<10} {:>6} {:>7} {:>7} {:>16} {:>14} {:>12} {:>12} {:>9}\n", "", "", "", "", "p50 / p95", "p50 / p95", "p50 / p95", "p50 / p95", "avg"));
        for e in &self.engines {
            if let Some(err) = &e.error {
                out.push_str(&format!("{:<10} unavailable: {err}\n", e.engine));
                continue;
            }
            let pp = |p: &Percentiles, d: usize| format!("{:.d$} / {:.d$}", p.p50, p.p95, d = d);
            out.push_str(&format!(
                "{:<10} {:>6} {:>6.1}% {:>6.1}% {:>16} {:>14} {:>12} {:>12} {:>9.2}\n",
                e.engine,
                e.clips,
                e.wer * 100.0,
                e.cer * 100.0,
                pp(&e.first_partial_ms, 0),
                pp(&e.final_ms, 0),
                pp(&e.real_time_factor, 2),
                pp(&e.revisions_per_segment, 1),
                e.revisions_per_word
            ));
            for s in &e.subsets {
                out.push_str(&format!("  {:<16} {:>4} clips  WER {:>5.1}%  CER {:>5.1}%\n", s.subset, s.clips, s.wer * 100.0, s.cer * 100.0));
            }
        }
        if !self.skipped.is_empty() {
            out.push_str("\nskipped:\n");
            for s in &self.skipped {
                out.push_str(&format!("  {}  ({})\n", s.file, s.reason));
            }
        }
        out
    }
}
