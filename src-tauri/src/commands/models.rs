//! Finds model files on disk. Models are placed by hand (docs/setup-models.md); nothing is downloaded.

use std::path::{Path, PathBuf};

use crate::speech::EngineKind;

/// First existing directory among the usual places, so the same build works from `cargo run` in `src-tauri`,
/// from the repository root, and from an installed `.app`.
pub fn find_models_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_dir()).cloned()
}

/// Where models live for an installed app, and where errors tell the user to put them.
pub fn app_support_models_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/dev.openkinetic.desktop/models"))
}

pub fn default_models_dir_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("OPENKINETIC_MODELS") {
        v.push(PathBuf::from(p));
    }
    v.extend(app_support_models_dir());
    if let Ok(cwd) = std::env::current_dir() {
        v.push(cwd.join("models"));
        v.push(cwd.join("../models"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("../Resources/models"));
            v.push(dir.join("models"));
        }
    }
    v
}

/// Whisper models in the order they are preferred for live captions. Larger models (medium, large) are more
/// accurate but cannot keep up with speech on a laptop (large-v3-turbo-q5_0 ran at 10x real time on an M1), so
/// they are used only when asked for with `--model`.
const WHISPER_PREFERENCE: [&str; 3] = ["small", "base", "tiny"];

/// `--model` wins. Otherwise Whisper takes the best live-capable `ggml-*.bin` and Sherpa the first folder under
/// `sherpa/`, in name order so the choice is stable.
pub fn resolve_model(kind: EngineKind, explicit: Option<&Path>, models_dir: &Path) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    let first = |dir: &Path, keep: &dyn Fn(&Path) -> bool| -> Option<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| keep(p)).collect();
        v.sort();
        v.into_iter().next()
    };
    match kind {
        EngineKind::Whisper => {
            let is_ggml = |p: &Path| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("ggml-") && n.ends_with(".bin"));
            WHISPER_PREFERENCE
                .iter()
                .find_map(|size| first(models_dir, &|p| is_ggml(p) && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&format!("ggml-{size}")))))
                .unwrap_or_else(|| models_dir.join("ggml-small.bin"))
        }
        EngineKind::Sherpa => first(&models_dir.join("sherpa"), &|p| p.is_dir()).unwrap_or_else(|| models_dir.join("sherpa")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ok-models-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn explicit_model_wins() {
        let d = tmp("explicit");
        assert_eq!(resolve_model(EngineKind::Whisper, Some(Path::new("/x/y.bin")), &d), PathBuf::from("/x/y.bin"));
    }

    #[test]
    fn whisper_prefers_small_then_base_then_tiny_and_skips_large_models() {
        let d = tmp("whisper");
        for f in ["silero_vad.onnx", "ggml-large-v3-turbo-q5_0.bin", "ggml-tiny.bin", "notes.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        assert_eq!(resolve_model(EngineKind::Whisper, None, &d), d.join("ggml-tiny.bin"));
        std::fs::write(d.join("ggml-base.bin"), b"x").unwrap();
        assert_eq!(resolve_model(EngineKind::Whisper, None, &d), d.join("ggml-base.bin"));
        std::fs::write(d.join("ggml-small.bin"), b"x").unwrap();
        assert_eq!(resolve_model(EngineKind::Whisper, None, &d), d.join("ggml-small.bin"));
        assert_eq!(resolve_model(EngineKind::Whisper, Some(&d.join("ggml-large-v3-turbo-q5_0.bin")), &d), d.join("ggml-large-v3-turbo-q5_0.bin"));
    }

    #[test]
    fn only_large_models_present_falls_back_to_the_expected_small_path() {
        let d = tmp("onlylarge");
        std::fs::write(d.join("ggml-large-v3-turbo-q5_0.bin"), b"x").unwrap();
        assert_eq!(resolve_model(EngineKind::Whisper, None, &d), d.join("ggml-small.bin"));
    }

    #[test]
    fn missing_models_point_at_the_expected_path_so_the_error_names_it() {
        let d = tmp("none");
        assert_eq!(resolve_model(EngineKind::Whisper, None, &d), d.join("ggml-small.bin"));
        assert_eq!(resolve_model(EngineKind::Sherpa, None, &d), d.join("sherpa"));
    }

    #[test]
    fn sherpa_picks_the_first_directory() {
        let d = tmp("sherpa");
        std::fs::create_dir_all(d.join("sherpa/b-model")).unwrap();
        std::fs::create_dir_all(d.join("sherpa/a-model")).unwrap();
        std::fs::write(d.join("sherpa/readme.txt"), b"x").unwrap();
        assert_eq!(resolve_model(EngineKind::Sherpa, None, &d), d.join("sherpa/a-model"));
    }

    #[test]
    fn models_dir_search_takes_the_first_existing_candidate() {
        let d = tmp("search");
        let found = find_models_dir(&[d.join("nope"), d.clone(), PathBuf::from("/")]);
        assert_eq!(found, Some(d));
        assert_eq!(find_models_dir(&[PathBuf::from("/definitely/not/here")]), None);
    }
}
