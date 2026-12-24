use super::g2p::{normalize_romanized_hindi_for_g2p, segment_for_speech, Phonemizer};
use super::shared_ort_env;
use super::types::{VoiceError, VoiceInfo};
use ort::{session::Session, value::TensorRef};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub const KOKORO_SAMPLE_RATE: u32 = 24_000;
const STYLE_DIM: usize = 256;
const MAX_TOKENS_PER_CHUNK: usize = 400;

pub trait TtsEngine: Send + Sync {
    #[allow(dead_code)]
    fn backend_name(&self) -> &'static str;
    #[allow(dead_code)]
    fn is_available(&self) -> bool;
    fn list_voices(&self) -> Vec<VoiceInfo>;
    fn synthesize(
        &self,
        text: &str,
        voice_id: &str,
        speed: f32,
        phonemizer: &dyn Phonemizer,
        cancel: &AtomicBool,
    ) -> Result<Vec<f32>, VoiceError>;
}

struct LoadedKokoro {
    session: Session,
    vocab: HashMap<char, i64>,
    voices: HashMap<String, Vec<f32>>,
}

pub struct KokoroTtsEngine {
    model_path: PathBuf,
    tokenizer_path: PathBuf,
    voices_dir: PathBuf,
    loaded: Mutex<Option<LoadedKokoro>>,
}

impl KokoroTtsEngine {
    pub fn discover_default() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("dev.nexus.workspace")
            .join("models")
            .join("kokoro");
        Some(Self {
            model_path: dir.join("model_quantized.onnx"),
            tokenizer_path: dir.join("tokenizer.json"),
            voices_dir: dir.join("voices"),
            loaded: Mutex::new(None),
        })
    }

    fn known_voices() -> [(&'static str, &'static str, &'static str, &'static str); 7] {
        [
            ("bm_george", "George (British Male)", "male", "en-gb"),
            ("bm_daniel", "Daniel (British Male)", "male", "en-gb"),
            ("bm_lewis", "Lewis (British Male)", "male", "en-gb"),
            ("hm_omega", "Omega (Hindi Male)", "male", "hi"),
            ("hm_psi", "Psi (Hindi Male)", "male", "hi"),
            ("af_heart", "Heart (US Female)", "female", "en-us"),
            ("hf_alpha", "Alpha (Hindi Female)", "female", "hi"),
        ]
    }

    fn ensure_loaded<'a>(
        &self,
        guard: &'a mut Option<LoadedKokoro>,
    ) -> Result<&'a mut LoadedKokoro, VoiceError> {
        if guard.is_none() {
            if !self.model_path.is_file() || !self.tokenizer_path.is_file() {
                return Err(VoiceError::ModelUnavailable);
            }
            let tok_raw = std::fs::read_to_string(&self.tokenizer_path)
                .map_err(|_| VoiceError::ModelUnavailable)?;
            let tok_json: serde_json::Value =
                serde_json::from_str(&tok_raw).map_err(|_| VoiceError::ModelUnavailable)?;
            let vocab_obj = tok_json
                .get("model")
                .and_then(|m| m.get("vocab"))
                .and_then(|v| v.as_object())
                .ok_or(VoiceError::ModelUnavailable)?;
            let mut vocab = HashMap::new();
            for (k, v) in vocab_obj {
                let mut chars = k.chars();
                if let (Some(ch), None, Some(id)) = (chars.next(), chars.next(), v.as_i64()) {
                    vocab.insert(ch, id);
                }
            }

            let env = shared_ort_env()?;
            let session = Session::builder(env)
                .map_err(|_| VoiceError::Internal)?
                .with_intra_threads(4)
                .map_err(|_| VoiceError::Internal)?
                .commit_from_file(&self.model_path)
                .map_err(|_| VoiceError::ModelUnavailable)?;

            *guard = Some(LoadedKokoro {
                session,
                vocab,
                voices: HashMap::new(),
            });
        }
        Ok(guard.as_mut().expect("loaded kokoro"))
    }

    fn load_voice_vec<'a>(
        voices_dir: &Path,
        cache: &'a mut HashMap<String, Vec<f32>>,
        voice_id: &str,
    ) -> Result<&'a Vec<f32>, VoiceError> {
        if !cache.contains_key(voice_id) {
            let safe_id: String = voice_id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let path = voices_dir.join(format!("{safe_id}.bin"));
            let bytes = std::fs::read(&path).map_err(|_| VoiceError::ModelUnavailable)?;
            if bytes.len() < STYLE_DIM * 4 {
                return Err(VoiceError::ModelUnavailable);
            }
            let floats: Vec<f32> = bytes
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            cache.insert(voice_id.to_string(), floats);
        }
        Ok(&cache[voice_id])
    }

    pub fn unload(&self) {
        if let Ok(mut guard) = self.loaded.lock() {
            *guard = None;
        }
    }
}

impl Drop for KokoroTtsEngine {
    fn drop(&mut self) {
        self.unload();
    }
}

impl TtsEngine for KokoroTtsEngine {
    fn backend_name(&self) -> &'static str {
        "kokoro_82m_q8_onnx_cpu"
    }

    fn is_available(&self) -> bool {
        self.model_path.is_file() && self.tokenizer_path.is_file()
    }

    fn list_voices(&self) -> Vec<VoiceInfo> {
        Self::known_voices()
            .into_iter()
            .map(|(id, name, gender, lang)| VoiceInfo {
                id: id.into(),
                name: name.into(),
                gender: gender.into(),
                language: lang.into(),
                available: self.voices_dir.join(format!("{id}.bin")).is_file(),
            })
            .collect()
    }

    fn synthesize(
        &self,
        text: &str,
        voice_id: &str,
        speed: f32,
        phonemizer: &dyn Phonemizer,
        cancel: &AtomicBool,
    ) -> Result<Vec<f32>, VoiceError> {
        if text.trim().is_empty() {
            return Err(VoiceError::InvalidInput);
        }
        if !phonemizer.is_available() {
            return Err(VoiceError::ModelUnavailable);
        }
        let segments = segment_for_speech(text);
        if segments.is_empty() {
            return Err(VoiceError::InvalidInput);
        }

        let mut guard = self.loaded.lock().map_err(|_| VoiceError::Busy)?;
        let loaded = self.ensure_loaded(&mut guard)?;
        let speed_clamped = speed.clamp(0.5, 2.0);
        let mut pcm_out = Vec::new();

        for seg in segments {
            if cancel.load(Ordering::Acquire) {
                return Err(VoiceError::Cancelled);
            }
            let effective_voice = if seg.lang_code == "hi" && voice_id.starts_with("bm_") {
                if self.voices_dir.join("hm_omega.bin").is_file() {
                    "hm_omega"
                } else {
                    voice_id
                }
            } else {
                voice_id
            };
            let voice_floats =
                Self::load_voice_vec(&self.voices_dir, &mut loaded.voices, effective_voice)?;
            let text_for_g2p = if seg.lang_code == "hi" {
                normalize_romanized_hindi_for_g2p(&seg.text)
            } else {
                seg.text.clone()
            };
            let ipa = phonemizer.phonemize(&text_for_g2p, seg.lang_code)?;
            let mut tokens: Vec<i64> = ipa
                .chars()
                .filter_map(|c| loaded.vocab.get(&c).copied())
                .collect();
            if tokens.is_empty() {
                continue;
            }
            for chunk in tokens.chunks_mut(MAX_TOKENS_PER_CHUNK) {
                if cancel.load(Ordering::Acquire) {
                    return Err(VoiceError::Cancelled);
                }
                let style_idx = chunk.len().min(509);
                let style_offset = style_idx * STYLE_DIM;
                let style_slice = voice_floats
                    .get(style_offset..style_offset + STYLE_DIM)
                    .unwrap_or(&voice_floats[..STYLE_DIM]);

                let mut input_ids = Vec::with_capacity(chunk.len() + 2);
                input_ids.push(0i64);
                input_ids.extend_from_slice(chunk);
                input_ids.push(0i64);

                let ids_t =
                    TensorRef::from_array_view(([1usize, input_ids.len()], input_ids.as_slice()))
                        .map_err(|_| VoiceError::Internal)?;
                let style_t = TensorRef::from_array_view(([1usize, STYLE_DIM], style_slice))
                    .map_err(|_| VoiceError::Internal)?;
                let spd = [speed_clamped];
                let speed_t = TensorRef::from_array_view(([1usize], spd.as_slice()))
                    .map_err(|_| VoiceError::Internal)?;

                let outputs = loaded
                    .session
                    .run(ort::inputs![
                        "input_ids" => ids_t,
                        "style" => style_t,
                        "speed" => speed_t,
                    ])
                    .map_err(|_| VoiceError::Internal)?;

                let (_, wave) = outputs["waveform"]
                    .try_extract_tensor::<f32>()
                    .map_err(|_| VoiceError::Internal)?;
                pcm_out.extend_from_slice(wave);
            }
        }

        if pcm_out.is_empty() {
            return Err(VoiceError::InvalidInput);
        }
        Ok(pcm_out)
    }
}
