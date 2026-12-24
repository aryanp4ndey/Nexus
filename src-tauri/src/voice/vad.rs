use super::shared_ort_env;
use ort::{session::Session, value::TensorRef};
use std::path::Path;

/// 32 ms at 16 kHz mono, matching Silero VAD v5 frame layout.
pub const VAD_FRAME_SAMPLES: usize = 512;
const SILERO_CONTEXT_SAMPLES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VadDecision {
    Silence,
    Speech,
    Endpoint,
}

pub trait VadEngine: Send + Sync {
    #[cfg_attr(not(test), allow(dead_code))]
    fn backend_name(&self) -> &'static str;
    fn assess_frame(&mut self, frame_16k: &[f32]) -> VadDecision;
    fn reset(&mut self);
}

/// Production Silero VAD v5 ONNX engine via `ort`.
pub struct SileroVad {
    session: Session,
    state: Vec<f32>,
    context: Vec<f32>,
    threshold: f32,
    hangover_frames: u32,
    speech_active: bool,
    silence_streak: u32,
}

impl SileroVad {
    pub fn load(model_path: &Path) -> Result<Self, String> {
        let env = shared_ort_env().map_err(|e| format!("ort env: {e:?}"))?;
        let session = Session::builder(env)
            .map_err(|e| format!("ort builder: {e}"))?
            .with_intra_threads(1)
            .map_err(|e| format!("ort threads: {e}"))?
            .commit_from_file(model_path)
            .map_err(|e| format!("ort load {}: {e}", model_path.display()))?;
        Ok(Self {
            session,
            state: vec![0.0f32; 2 * 128],
            context: vec![0.0f32; SILERO_CONTEXT_SAMPLES],
            threshold: 0.45,
            hangover_frames: 15,
            speech_active: false,
            silence_streak: 0,
        })
    }

    pub fn last_probability(&mut self, frame_16k: &[f32]) -> Result<f32, String> {
        if frame_16k.len() != VAD_FRAME_SAMPLES {
            return Err("expected 512 samples".into());
        }
        let mut window = Vec::with_capacity(SILERO_CONTEXT_SAMPLES + VAD_FRAME_SAMPLES);
        window.extend_from_slice(&self.context);
        window.extend_from_slice(frame_16k);
        self.context
            .copy_from_slice(&frame_16k[VAD_FRAME_SAMPLES - SILERO_CONTEXT_SAMPLES..]);

        let sr = [16_000i64];
        let input_t = TensorRef::from_array_view((
            [1usize, SILERO_CONTEXT_SAMPLES + VAD_FRAME_SAMPLES],
            window.as_slice(),
        ))
        .map_err(|e| e.to_string())?;
        let state_t = TensorRef::from_array_view(([2usize, 1, 128], self.state.as_slice()))
            .map_err(|e| e.to_string())?;
        let sr_t =
            TensorRef::from_array_view(([1usize], sr.as_slice())).map_err(|e| e.to_string())?;

        let outputs = self
            .session
            .run(ort::inputs![
                "input" => input_t,
                "state" => state_t,
                "sr" => sr_t,
            ])
            .map_err(|e| e.to_string())?;

        let (_, prob_data) = outputs["output"]
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        let prob = prob_data.first().copied().unwrap_or(0.0);

        let (_, next_state) = outputs["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        if next_state.len() == self.state.len() {
            self.state.copy_from_slice(next_state);
        }
        Ok(prob)
    }
}

impl VadEngine for SileroVad {
    fn backend_name(&self) -> &'static str {
        "silero_vad_v5_onnx"
    }

    fn assess_frame(&mut self, frame_16k: &[f32]) -> VadDecision {
        let prob = self.last_probability(frame_16k).unwrap_or(0.0);
        if prob >= self.threshold {
            self.speech_active = true;
            self.silence_streak = 0;
            VadDecision::Speech
        } else if self.speech_active {
            self.silence_streak = self.silence_streak.saturating_add(1);
            if self.silence_streak >= self.hangover_frames {
                self.speech_active = false;
                self.silence_streak = 0;
                VadDecision::Endpoint
            } else {
                VadDecision::Speech
            }
        } else {
            VadDecision::Silence
        }
    }

    fn reset(&mut self) {
        self.state.fill(0.0);
        self.context.fill(0.0);
        self.speech_active = false;
        self.silence_streak = 0;
    }
}

/// Stage 1 deterministic energy + hangover VAD fallback/test adapter.
pub struct EnergyVad {
    threshold_rms: f32,
    hangover_frames: u32,
    speech_active: bool,
    silence_streak: u32,
}

impl Default for EnergyVad {
    fn default() -> Self {
        Self::new(0.015, 15)
    }
}

impl EnergyVad {
    pub fn new(threshold_rms: f32, hangover_frames: u32) -> Self {
        Self {
            threshold_rms,
            hangover_frames,
            speech_active: false,
            silence_streak: 0,
        }
    }
}

impl VadEngine for EnergyVad {
    fn backend_name(&self) -> &'static str {
        "energy_vad_fallback"
    }

    fn assess_frame(&mut self, frame_16k: &[f32]) -> VadDecision {
        if frame_16k.is_empty() {
            return VadDecision::Silence;
        }
        let sum_sq: f32 = frame_16k.iter().map(|s| s * s).sum();
        let rms = (sum_sq / frame_16k.len() as f32).sqrt();
        if rms >= self.threshold_rms {
            self.speech_active = true;
            self.silence_streak = 0;
            VadDecision::Speech
        } else if self.speech_active {
            self.silence_streak = self.silence_streak.saturating_add(1);
            if self.silence_streak >= self.hangover_frames {
                self.speech_active = false;
                self.silence_streak = 0;
                VadDecision::Endpoint
            } else {
                VadDecision::Speech
            }
        } else {
            VadDecision::Silence
        }
    }

    fn reset(&mut self) {
        self.speech_active = false;
        self.silence_streak = 0;
    }
}
