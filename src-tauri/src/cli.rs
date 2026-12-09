//! Command-line flags (design decision D6). Parsed by hand: five flags do not need a framework.
//!
//!   --source mic|system   --engine whisper   --model <path>   --mic <name>   --port <n>   --no-overlay   --check

use std::path::PathBuf;

use crate::speech::EngineKind;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SourceChoice {
    Mic,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliArgs {
    pub source: SourceChoice,
    pub engine: EngineKind,
    /// Whether `--engine` or config.json chose the engine. If not, the panel starts on Chrome's Web Speech.
    pub engine_set: bool,
    pub model: Option<PathBuf>,
    /// Input device name for the microphone source. `None` is the system default.
    pub mic: Option<String>,
    pub port: u16,
    pub no_overlay: bool,
    /// Print whether models and permissions are usable, then exit.
    pub check: bool,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self { source: SourceChoice::Mic, engine: EngineKind::Whisper, engine_set: false, model: None, mic: None, port: 8787, no_overlay: false, check: false }
    }
}

impl CliArgs {
    /// Whether a session should open the floating overlay (Requirement 11.5).
    pub fn wants_overlay(&self) -> bool {
        !self.no_overlay
    }
}

/// `args` excludes the program name. Unknown flags are errors so a typo never silently does nothing.
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<CliArgs, String> {
    parse_args_from(CliArgs::default(), args)
}

/// Like `parse_args`, but flags are applied on top of `base` (for example values read from `config.json`).
pub fn parse_args_from<I: IntoIterator<Item = String>>(base: CliArgs, args: I) -> Result<CliArgs, String> {
    let mut out = base;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = |flag: &str| it.next().ok_or_else(|| format!("{flag} needs a value"));
        match a.as_str() {
            "--source" => {
                out.source = match value("--source")?.as_str() {
                    "mic" => SourceChoice::Mic,
                    "system" => SourceChoice::System,
                    other => return Err(format!("--source must be mic or system, not {other}")),
                }
            }
            "--engine" => {
                out.engine_set = true;
                out.engine = match value("--engine")?.as_str() {
                    "whisper" => EngineKind::Whisper,
                    other => return Err(format!("--engine must be whisper, not {other}")),
                }
            }
            "--model" => out.model = Some(PathBuf::from(value("--model")?)),
            "--mic" => out.mic = Some(value("--mic")?),
            "--port" => {
                let v = value("--port")?;
                out.port = v.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(|| format!("--port must be 1 to 65535, not {v}"))?;
            }
            "--no-overlay" => out.no_overlay = true,
            "--check" => out.check = true,
            // The Tauri CLI and macOS add their own arguments (for example -psn_0_...).
            other if !other.starts_with("--") => {}
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<CliArgs, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults() {
        let a = p(&[]).unwrap();
        assert_eq!((a.source, a.engine, a.port, a.no_overlay), (SourceChoice::Mic, EngineKind::Whisper, 8787, false));
        assert!(a.wants_overlay());
    }

    #[test]
    fn no_overlay_flag_skips_window() {
        let a = p(&["--no-overlay"]).unwrap();
        assert!(a.no_overlay && !a.wants_overlay());
    }

    #[test]
    fn all_flags() {
        let a = p(&["--source", "system", "--engine", "whisper", "--model", "models/x", "--port", "9000"]).unwrap();
        assert_eq!((a.source, a.engine, a.port), (SourceChoice::System, EngineKind::Whisper, 9000));
        assert_eq!(a.model, Some(PathBuf::from("models/x")));
        assert_eq!(p(&["--mic", "Wireless microphone"]).unwrap().mic.as_deref(), Some("Wireless microphone"));
        assert!(p(&["--mic"]).unwrap_err().contains("needs a value"));
    }

    #[test]
    fn bad_input_names_the_problem() {
        assert!(p(&["--source", "radio"]).unwrap_err().contains("mic or system"));
        assert!(p(&["--engine"]).unwrap_err().contains("needs a value"));
        assert!(p(&["--port", "0"]).unwrap_err().contains("1 to 65535"));
        assert!(p(&["--port", "99999"]).unwrap_err().contains("1 to 65535"));
        assert!(p(&["--no-overlays"]).unwrap_err().contains("unknown flag"));
        assert!(p(&["-psn_0_1234"]).is_ok(), "launcher arguments are ignored");
    }
}
