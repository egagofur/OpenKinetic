//! Read-only `config.json` (Requirement 17.3 to 17.5). The app never writes it: saving settings from the UI is a
//! later spec. Precedence, lowest first: built-in defaults, the file, command-line flags.
//!
//! ```json
//! { "source": "mic", "engine": "whisper", "model": "models/ggml-small.bin", "mic": "Wireless microphone", "port": 8787 }
//! ```

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cli::{CliArgs, SourceChoice};
use crate::error::AppError;
use crate::speech::EngineKind;

const KEYS: [&str; 5] = ["source", "engine", "model", "mic", "port"];

/// Bundle identifier; the per-user folders are named after it, the same as Tauri's app dirs.
const APP_ID: &str = "dev.openkinetic.desktop";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

fn non_empty(env: &dyn Fn(&str) -> Option<std::ffi::OsString>, key: &str) -> Option<PathBuf> {
    env(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Per-user data folder (models live in its `models` subfolder), computed from an environment lookup.
pub fn data_dir_for(os: Os, env: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let base = match os {
        Os::MacOs => non_empty(env, "HOME")?.join("Library/Application Support"),
        Os::Windows => non_empty(env, "APPDATA")?,
        Os::Linux => non_empty(env, "XDG_DATA_HOME").or_else(|| non_empty(env, "HOME").map(|h| h.join(".local/share")))?,
    };
    Some(base.join(APP_ID))
}

/// Per-user config folder. Same as the data folder except on Linux.
pub fn config_dir_for(os: Os, env: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    match os {
        Os::Linux => {
            let base = non_empty(env, "XDG_CONFIG_HOME").or_else(|| non_empty(env, "HOME").map(|h| h.join(".config")))?;
            Some(base.join(APP_ID))
        }
        _ => data_dir_for(os, env),
    }
}

pub fn data_dir() -> Option<PathBuf> {
    data_dir_for(Os::current(), &|k| std::env::var_os(k))
}

/// Where the file lives for an installed app.
pub fn default_config_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OPENKINETIC_CONFIG") {
        return Some(PathBuf::from(p));
    }
    Some(config_dir_for(Os::current(), &|k| std::env::var_os(k))?.join("config.json"))
}

fn invalid(path: &Path, detail: impl Into<String>) -> AppError {
    AppError::ConfigInvalid { path: path.display().to_string(), detail: detail.into() }
}

/// Applies the file to `base`. A missing file is fine. An invalid file changes nothing and is reported, with
/// the path and the key that is wrong (Requirement 17.4).
pub fn apply_config_file(base: CliArgs, path: &Path) -> (CliArgs, Option<AppError>) {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (base, None),
        Err(e) => return (base, Some(invalid(path, format!("tidak bisa dibaca: {e}")))),
    };
    match parse(&base, &text) {
        Ok(cfg) => (cfg, None),
        Err(detail) => (base, Some(invalid(path, detail))),
    }
}

fn parse(base: &CliArgs, text: &str) -> Result<CliArgs, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("bukan JSON yang valid (baris {}, kolom {})", e.line(), e.column()))?;
    let obj = v.as_object().ok_or("isinya harus objek JSON")?;
    if let Some(k) = obj.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("kunci '{k}' tidak dikenal. Kunci yang valid: {}", KEYS.join(", ")));
    }
    let mut out = base.clone();
    let text_of = |k: &str, v: &Value| v.as_str().map(String::from).ok_or_else(|| format!("kunci '{k}' harus berupa teks"));
    for (k, v) in obj {
        match k.as_str() {
            "source" => {
                out.source = match text_of(k, v)?.as_str() {
                    "mic" => SourceChoice::Mic,
                    "system" => SourceChoice::System,
                    _ => return Err("kunci 'source' harus \"mic\" atau \"system\"".into()),
                }
            }
            "engine" => {
                out.engine_set = true;
                out.engine = match text_of(k, v)?.as_str() {
                    "whisper" => EngineKind::Whisper,
                    _ => return Err("kunci 'engine' harus \"whisper\"".into()),
                }
            }
            "model" => out.model = Some(PathBuf::from(text_of(k, v)?)),
            "mic" => out.mic = Some(text_of(k, v)?),
            "port" => {
                out.port = v
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|p| *p != 0)
                    .ok_or("kunci 'port' harus bilangan 1 sampai 65535")?
            }
            _ => unreachable!("keys were checked above"),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse_args_from;

    fn env_of(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> {
        let v: Vec<_> = pairs.to_vec();
        move |k| v.iter().find(|(n, _)| *n == k).map(|(_, x)| std::ffi::OsString::from(x))
    }

    #[test]
    fn data_dir_per_os() {
        let id = "dev.openkinetic.desktop";
        let mac = env_of(&[("HOME", "/Users/a")]);
        assert_eq!(data_dir_for(Os::MacOs, &mac), Some(PathBuf::from("/Users/a").join("Library/Application Support").join(id)));
        let win = env_of(&[("APPDATA", "C:\\Users\\a\\AppData\\Roaming")]);
        assert_eq!(data_dir_for(Os::Windows, &win), Some(PathBuf::from("C:\\Users\\a\\AppData\\Roaming").join(id)));
        let xdg = env_of(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/x/data")]);
        assert_eq!(data_dir_for(Os::Linux, &xdg), Some(PathBuf::from("/x/data").join(id)));
        let unset = env_of(&[("HOME", "/home/a")]);
        assert_eq!(data_dir_for(Os::Linux, &unset), Some(PathBuf::from("/home/a").join(".local/share").join(id)));
        let empty = env_of(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "")]);
        assert_eq!(data_dir_for(Os::Linux, &empty), Some(PathBuf::from("/home/a").join(".local/share").join(id)));
    }

    #[test]
    fn config_dir_per_os() {
        let id = "dev.openkinetic.desktop";
        assert_eq!(config_dir_for(Os::MacOs, &env_of(&[("HOME", "/Users/a")])), data_dir_for(Os::MacOs, &env_of(&[("HOME", "/Users/a")])));
        let win = env_of(&[("APPDATA", "C:\\A")]);
        assert_eq!(config_dir_for(Os::Windows, &win), data_dir_for(Os::Windows, &win));
        let xdg = env_of(&[("HOME", "/home/a"), ("XDG_CONFIG_HOME", "/x/cfg"), ("XDG_DATA_HOME", "/x/data")]);
        assert_eq!(config_dir_for(Os::Linux, &xdg), Some(PathBuf::from("/x/cfg").join(id)));
        let unset = env_of(&[("HOME", "/home/a")]);
        assert_eq!(config_dir_for(Os::Linux, &unset), Some(PathBuf::from("/home/a").join(".config").join(id)));
        let empty = env_of(&[("HOME", "/home/a"), ("XDG_CONFIG_HOME", "")]);
        assert_eq!(config_dir_for(Os::Linux, &empty), Some(PathBuf::from("/home/a").join(".config").join(id)));
    }

    #[test]
    fn missing_home_or_appdata_gives_none() {
        let none = env_of(&[]);
        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            assert_eq!(data_dir_for(os, &none), None);
            assert_eq!(config_dir_for(os, &none), None);
        }
        assert_eq!(data_dir_for(Os::Linux, &env_of(&[("HOME", "")])), None);
    }

    fn file(name: &str, text: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ok-config-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("config.json");
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn file_sets_values_and_cli_overrides_file() {
        let p = file("a", r#"{"source":"system","engine":"whisper","port":9001,"mic":"Wireless microphone","model":"m/x"}"#);
        let (cfg, err) = apply_config_file(CliArgs::default(), &p);
        assert!(err.is_none());
        assert_eq!((cfg.source, cfg.engine, cfg.port), (SourceChoice::System, EngineKind::Whisper, 9001));
        assert_eq!(cfg.mic.as_deref(), Some("Wireless microphone"));
        // Command-line flags are applied on top of the file.
        let merged = parse_args_from(cfg, ["--port", "9100", "--engine", "whisper"].map(String::from)).unwrap();
        assert_eq!((merged.port, merged.engine, merged.source), (9100, EngineKind::Whisper, SourceChoice::System));
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        let (cfg, err) = apply_config_file(CliArgs::default(), Path::new("/definitely/not/here/config.json"));
        assert!(err.is_none());
        assert_eq!(cfg, CliArgs::default());
    }

    #[test]
    fn invalid_file_reports_path_and_key_and_uses_defaults() {
        let cases = [
            (r#"{"port":0}"#, "port"),
            (r#"{"port":"8787"}"#, "port"),
            (r#"{"engine":"gpt"}"#, "engine"),
            (r#"{"source":3}"#, "source"),
            (r#"{"mic":["a"]}"#, "mic"),
            (r#"{"volume":1}"#, "volume"),
            (r#"{"port": 1,"#, "JSON"),
            (r#"[1,2]"#, "objek"),
        ];
        for (text, needle) in cases {
            let p = file("bad", text);
            let (cfg, err) = apply_config_file(CliArgs::default(), &p);
            assert_eq!(cfg, CliArgs::default(), "{text}: defaults are kept");
            let payload = crate::error::to_payload(&err.expect("must report"));
            assert!(payload.message.contains(&p.display().to_string()), "{text}: names the file");
            assert!(payload.message.contains(needle), "{text}: {}", payload.message);
            assert!(!payload.hint.is_empty());
            assert!(!payload.fatal, "a bad config does not stop the app");
        }
    }

    #[test]
    fn config_file_is_never_written() {
        let p = file("ro", r#"{"port":9001}"#);
        let bad = file("ro-bad", "{nope");
        let snapshot = |p: &Path| {
            let dir: Vec<String> = std::fs::read_dir(p.parent().unwrap()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            (std::fs::read(p).unwrap(), std::fs::metadata(p).unwrap().modified().unwrap(), dir)
        };
        let (a1, a2) = (snapshot(&p), snapshot(&bad));
        std::thread::sleep(std::time::Duration::from_millis(20));
        let _ = apply_config_file(CliArgs::default(), &p);
        let _ = apply_config_file(CliArgs::default(), &bad);
        assert_eq!(snapshot(&p), a1);
        assert_eq!(snapshot(&bad), a2, "an invalid file is left exactly as it was");
    }
}
