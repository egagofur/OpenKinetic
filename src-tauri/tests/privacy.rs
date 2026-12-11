//! Privacy guarantees (Requirement 13): speech content never reaches a log and nothing goes to the network.

use std::path::{Path, PathBuf};
use std::process::Command;

use openkinetic_lib::redact::Redacted;
use openkinetic_lib::speech::reconciler::{Reconciler, ReconcilerConfig};
use openkinetic_lib::speech::{Hypothesis, SegmentId, TimestampQuality, Token};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn src_files() -> Vec<PathBuf> {
    let mut v = vec![];
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut v);
    v
}

/// Code lines only: comments and string-free doc lines are skipped so prose may mention the words.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().filter(|(_, l)| {
        let t = l.trim_start();
        !(t.starts_with("//") || t.starts_with("///") || t.starts_with("//!") || t.starts_with('*') || t.starts_with("/*"))
    })
}

#[test]
fn no_speech_text_in_any_log_output() {
    // Static half of Property 18: library code has no way to write a log line at all. The two places that print
    // (the benchmark binary and the command-line parse error) never see speech text.
    let allowed = ["bin/okbench.rs", "lib.rs"];
    let banned = ["println!", "eprintln!", "print!(", "eprint!(", "dbg!", "log::", "tracing::", "info!(", "warn!(", "debug!(", "error!(", "trace!("];
    let mut offences = vec![];
    for f in src_files() {
        let rel = f.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().display().to_string().replace('\\', "/");
        if allowed.contains(&rel.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        // Skip `#[cfg(test)]` modules: tests may print.
        let body = text.split("#[cfg(test)]").next().unwrap();
        for (n, l) in code_lines(body) {
            if banned.iter().any(|b| l.contains(b)) {
                offences.push(format!("{rel}:{}: {}", n + 1, l.trim()));
            }
        }
    }
    assert!(offences.is_empty(), "log statements in library code:\n{}", offences.join("\n"));

    // lib.rs may only print the CLI error, the diagnose report, the tray-build warning, or the
    // activation-policy warning.
    let lib = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")).unwrap();
    let prints: Vec<&str> = lib.lines().filter(|l| l.contains("eprintln!") || l.contains("println!")).collect();
    assert_eq!(prints.len(), 4, "{prints:?}");
    // The CLI parse error prints a flag message; `--check` prints the diagnose report (paths and
    // permissions only); the tray warning prints the platform error from `build_tray`; the
    // activation-policy warning prints the platform error from `set_activation_policy` — never speech.
    assert!(
        prints.iter().all(|l| l.contains("message") || l.contains("report") || l.contains("tray") || l.contains("activation policy")),
        "{prints:?}"
    );
}

#[test]
fn speech_types_never_print_their_text() {
    let secret = "rahasia-ucapan-pengguna";
    let tok = Token::new(secret, 0, 10);
    let hyp = Hypothesis { segment_id: SegmentId(1), revision: 1, is_final: true, tokens: vec![tok.clone()], timestamp_quality: TimestampQuality::Word };
    let mut r = Reconciler::new(ReconcilerConfig::default());
    let events = r.ingest(hyp.clone());
    assert!(!events.is_empty());
    for dump in [format!("{tok:?}"), format!("{tok:#?}"), format!("{hyp:?}"), format!("{events:?}"), format!("{:#?}", events), format!("{}", Redacted::new(secret))] {
        assert!(!dump.contains(secret), "leaked: {dump}");
    }
    // Errors built from speech failures name the segment, never the words.
    let e = openkinetic_lib::speech::SpeechError::InferenceFailed { segment_id: SegmentId(3), reason: "boom".into() };
    assert!(!format!("{e} {e:?}").contains(secret));
}

#[test]
fn no_network_client_code_in_the_library() {
    let banned = ["TcpStream::connect", "UdpSocket", "connect_async", "reqwest", "ureq", "https://", "http://"];
    let mut offences = vec![];
    for f in src_files() {
        let rel = f.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().display().to_string().replace('\\', "/");
        let text = std::fs::read_to_string(&f).unwrap();
        let body = text.split("#[cfg(test)]").next().unwrap();
        for (n, l) in code_lines(body) {
            // Our own loopback address is the only URL the code may mention.
            let l = l.replace("http://127.0.0.1", "").replace("http://localhost", "");
            if banned.iter().any(|b| l.contains(b)) {
                offences.push(format!("{rel}:{}: {}", n + 1, l.trim()));
            }
        }
    }
    assert!(offences.is_empty(), "outbound network code:\n{}", offences.join("\n"));
}

#[test]
fn no_http_client_dependency() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--edges", "normal", "--prefix", "none", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run cargo tree");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let tree = String::from_utf8_lossy(&out.stdout);
    let crates: std::collections::BTreeSet<&str> = tree.lines().filter_map(|l| l.split_whitespace().next()).collect();
    // `hyper` itself is present for the local server; these are the crates that make outbound requests or TLS.
    let denied = [
        "reqwest", "ureq", "curl", "curl-sys", "isahc", "surf", "attohttpc", "minreq", "hyper-tls", "hyper-rustls", "native-tls", "tokio-native-tls", "tokio-rustls", "rustls",
        "openssl", "openssl-sys", "http-client", "awc",
    ];
    let found: Vec<&&str> = denied.iter().filter(|d| crates.contains(**d)).collect();
    assert!(found.is_empty(), "HTTP client or TLS crates in the runtime dependency tree: {found:?}");
}
