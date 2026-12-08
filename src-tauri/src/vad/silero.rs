//! Silero VAD v5 through ONNX Runtime. One call consumes exactly 512 samples at 16 kHz (Requirement 4.1).

use std::path::Path;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use super::{SpeechProbability, VadError};
use crate::audio::{AudioFrame, FRAME_SAMPLES, SAMPLE_RATE};

/// ONNX Runtime allows one environment per process, so every model shares this one. Creating a second while
/// the first is alive fails with "only one environment is allowed per process" (a second session start).
fn environment() -> Result<&'static Environment, String> {
    static ENV: std::sync::OnceLock<Result<Environment, String>> = std::sync::OnceLock::new();
    ENV.get_or_init(|| ort::init().build().map_err(|e| e.to_string())).as_ref().map_err(|e| e.clone())
}

const CONTEXT: usize = 64;
const STATE_LEN: usize = 2 * 128;

pub struct SileroModel {
    session: Session,
    state: Vec<f32>,
    context: [f32; CONTEXT],
}

impl SileroModel {
    pub fn load(path: &Path) -> Result<Self, VadError> {
        let load_err = |reason: String| VadError::ModelLoad { path: path.display().to_string(), reason };
        let env = environment().map_err(load_err)?;
        let session = Session::builder(env)
            .map_err(|e| load_err(e.to_string()))?
            .with_intra_threads(1)
            .map_err(|e| load_err(e.to_string()))?
            .commit_from_file(path)
            .map_err(|e| load_err(e.to_string()))?;
        Ok(Self { session, state: vec![0.0; STATE_LEN], context: [0.0; CONTEXT] })
    }

    /// Clears the recurrent state. Call at the start of every session.
    pub fn reset(&mut self) {
        self.state.iter_mut().for_each(|v| *v = 0.0);
        self.context = [0.0; CONTEXT];
    }
}

impl SpeechProbability for SileroModel {
    fn probability(&mut self, frame: &AudioFrame) -> Result<f32, VadError> {
        let infer = |e: ort::Error| VadError::Inference(e.to_string());
        let mut input = Vec::with_capacity(CONTEXT + FRAME_SAMPLES);
        input.extend_from_slice(&self.context);
        input.extend_from_slice(&frame.samples);

        let outputs = self
            .session
            .run(ort::inputs![
                "input" => Tensor::from_array((vec![1i64, (CONTEXT + FRAME_SAMPLES) as i64], input.clone())).map_err(infer)?,
                "state" => Tensor::from_array((vec![2i64, 1, 128], self.state.clone())).map_err(infer)?,
                "sr" => Tensor::from_array(((), vec![SAMPLE_RATE as i64])).map_err(infer)?,
            ])
            .map_err(infer)?;

        let (_, prob) = outputs["output"].try_extract_tensor::<f32>().map_err(infer)?;
        let p = *prob.first().ok_or_else(|| VadError::Inference("empty output".into()))?;
        let (_, new_state) = outputs["stateN"].try_extract_tensor::<f32>().map_err(infer)?;
        if new_state.len() != STATE_LEN {
            return Err(VadError::Inference(format!("unexpected state size {}", new_state.len())));
        }
        self.state.copy_from_slice(new_state);
        self.context.copy_from_slice(&input[input.len() - CONTEXT..]);
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Instant;

    fn model_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/silero_vad.onnx")
    }

    fn frame(f: impl Fn(usize) -> f32) -> AudioFrame {
        let mut samples = [0.0f32; FRAME_SAMPLES];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = f(i);
        }
        AudioFrame { samples, seq: 1, captured_at: Instant::now() }
    }

    #[test]
    fn missing_model_reports_its_path() {
        let err = SileroModel::load(Path::new("models/does-not-exist.onnx")).err().expect("must fail");
        assert!(matches!(&err, VadError::ModelLoad { path, .. } if path.contains("does-not-exist")));
        let app: crate::error::AppError = err.into();
        assert!(crate::error::to_payload(&app).message.contains("does-not-exist"));
    }

    #[test]
    #[ignore = "needs models/silero_vad.onnx (docs/setup-models.md)"]
    fn silero_returns_one_probability_per_512_samples() {
        let mut m = SileroModel::load(&model_path()).expect("load model");
        let silence = frame(|_| 0.0);
        for _ in 0..20 {
            let p = m.probability(&silence).expect("infer");
            assert!((0.0..=1.0).contains(&p), "probability {p}");
            assert!(p < 0.2, "silence scored {p}");
        }
    }

    #[test]
    #[ignore = "needs models/silero_vad.onnx (docs/setup-models.md)"]
    fn reset_restores_a_fresh_state() {
        let mut m = SileroModel::load(&model_path()).expect("load model");
        let noise = frame(|i| ((i * 7919) % 200) as f32 / 1000.0 - 0.1);
        let first: Vec<f32> = (0..5).map(|_| m.probability(&noise).unwrap()).collect();
        m.reset();
        let again: Vec<f32> = (0..5).map(|_| m.probability(&noise).unwrap()).collect();
        assert_eq!(first, again, "same input after reset must give identical output");
    }
}
