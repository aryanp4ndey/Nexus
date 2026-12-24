pub mod audio;
pub mod g2p;
pub mod stt;
pub mod tts;
pub mod types;
pub mod vad;

use audio::{
    AudioBackend, AudioHandle, CpalAudioBackend, StreamingAudioSink, MAX_BUFFER_SAMPLES,
    MAX_RECORD_SECONDS, TARGET_SAMPLE_RATE,
};
use g2p::{EspeakPhonemizer, Phonemizer, StreamingSpeechBuffer};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{self, SyncSender},
    Arc, Mutex,
};
use std::time::Instant;
use stt::{SttEngine, UnavailableSttEngine, WhisperCudaStt};
use tts::{KokoroTtsEngine, TtsEngine, KOKORO_SAMPLE_RATE};
use types::{
    SpeechSettings, TranscriptionResult, VoiceDeviceList, VoiceError, VoiceInfo, VoiceState,
    VoiceStatus,
};
use vad::{EnergyVad, SileroVad, VadDecision, VadEngine, VAD_FRAME_SAMPLES};

static ORT_ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();

pub(super) fn shared_ort_env() -> Result<&'static ort::environment::Environment, VoiceError> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let env = ort::init()
        .with_name("nexus-voice")
        .build()
        .map_err(|_| VoiceError::Internal)?;
    let _ = ORT_ENV.set(env);
    ORT_ENV.get().ok_or(VoiceError::Internal)
}

type SharedSinkSlot = Arc<Mutex<Option<Box<dyn StreamingAudioSink>>>>;

struct VoiceInternal {
    state: VoiceState,
    session_id: u64,
    thread_id: Option<String>,
    selected_input_id: Option<String>,
    selected_output_id: Option<String>,
    tts_enabled: bool,
    voice_id: String,
    speech_rate: f32,
    volume: f32,
    buffer_16k: Vec<f32>,
    vad_pending: Vec<f32>,
    input_level: f32,
    speech_detected: bool,
    error: Option<String>,
    capture_handle: Option<Box<dyn AudioHandle>>,
    playback_handle: Option<Box<dyn AudioHandle>>,
    streaming_sink: Option<SharedSinkSlot>,
    cancel_flag: Arc<AtomicBool>,
}

pub struct SpeechStreamHandle {
    buffer: StreamingSpeechBuffer,
    tx: Option<SyncSender<String>>,
    cancel: Arc<AtomicBool>,
}

impl SpeechStreamHandle {
    pub fn push_delta(&mut self, delta: &str) {
        if self.cancel.load(Ordering::Acquire) {
            return;
        }
        let Some(tx) = &self.tx else {
            return;
        };
        for clause in self.buffer.push_delta(delta) {
            if self.cancel.load(Ordering::Acquire) {
                break;
            }
            let _ = tx.try_send(clause);
        }
    }

    pub fn finish(mut self) {
        if !self.cancel.load(Ordering::Acquire) {
            if let Some(tail) = self.buffer.flush() {
                if let Some(tx) = &self.tx {
                    let _ = tx.try_send(tail);
                }
            }
        }
        self.tx.take();
    }

    pub fn cancel(mut self) {
        self.cancel.store(true, Ordering::Release);
        self.tx.take();
    }
}

pub struct VoiceEngine {
    backend: Arc<dyn AudioBackend>,
    vad: Arc<Mutex<Box<dyn VadEngine>>>,
    stt: Arc<dyn SttEngine>,
    phonemizer: Arc<dyn Phonemizer>,
    tts: Arc<dyn TtsEngine>,
    next_session_id: AtomicU64,
    inner: Arc<Mutex<VoiceInternal>>,
}

impl VoiceEngine {
    pub fn new() -> Self {
        let vad: Box<dyn VadEngine> = std::env::var_os("LOCALAPPDATA")
            .map(|root| {
                std::path::PathBuf::from(root)
                    .join("dev.nexus.workspace")
                    .join("models")
                    .join("silero")
                    .join("silero_vad.onnx")
            })
            .and_then(|p| {
                if p.exists() {
                    SileroVad::load(&p)
                        .ok()
                        .map(|v| Box::new(v) as Box<dyn VadEngine>)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| Box::new(EnergyVad::default()));
        let stt: Arc<dyn SttEngine> = match WhisperCudaStt::discover_default() {
            Some(w) if w.is_available() => Arc::new(w),
            _ => Arc::new(UnavailableSttEngine::new("whisper_cuda_runtime_missing")),
        };
        let phonemizer: Arc<dyn Phonemizer> = match EspeakPhonemizer::discover_default() {
            Some(p) => Arc::new(p),
            None => Arc::new(EspeakPhonemizer::new(
                std::path::PathBuf::new(),
                std::path::PathBuf::new(),
            )),
        };
        let tts: Arc<dyn TtsEngine> = match KokoroTtsEngine::discover_default() {
            Some(t) => Arc::new(t),
            None => Arc::new(UnavailableTtsEngine),
        };
        Self::with_engines(Arc::new(CpalAudioBackend), vad, stt, phonemizer, tts)
    }

    #[cfg(test)]
    pub fn with_adapters(backend: Arc<dyn AudioBackend>, vad: Box<dyn VadEngine>) -> Self {
        Self::with_all(
            backend,
            vad,
            Arc::new(UnavailableSttEngine::new("mock_unavailable")),
        )
    }

    #[cfg(test)]
    pub fn with_all(
        backend: Arc<dyn AudioBackend>,
        vad: Box<dyn VadEngine>,
        stt: Arc<dyn SttEngine>,
    ) -> Self {
        Self::with_engines(
            backend,
            vad,
            stt,
            Arc::new(EspeakPhonemizer::new(
                std::path::PathBuf::new(),
                std::path::PathBuf::new(),
            )),
            Arc::new(UnavailableTtsEngine),
        )
    }

    pub fn with_engines(
        backend: Arc<dyn AudioBackend>,
        vad: Box<dyn VadEngine>,
        stt: Arc<dyn SttEngine>,
        phonemizer: Arc<dyn Phonemizer>,
        tts: Arc<dyn TtsEngine>,
    ) -> Self {
        Self {
            backend,
            vad: Arc::new(Mutex::new(vad)),
            stt,
            phonemizer,
            tts,
            next_session_id: AtomicU64::new(1),
            inner: Arc::new(Mutex::new(VoiceInternal {
                state: VoiceState::Idle,
                session_id: 0,
                thread_id: None,
                selected_input_id: None,
                selected_output_id: None,
                tts_enabled: false,
                voice_id: "bm_george".into(),
                speech_rate: 1.0,
                volume: 0.9,
                buffer_16k: Vec::new(),
                vad_pending: Vec::new(),
                input_level: 0.0,
                speech_detected: false,
                error: None,
                capture_handle: None,
                playback_handle: None,
                streaming_sink: None,
                cancel_flag: Arc::new(AtomicBool::new(false)),
            })),
        }
    }

    pub fn list_voices(&self) -> Vec<VoiceInfo> {
        self.tts.list_voices()
    }

    pub fn set_speech_settings(&self, settings: SpeechSettings) -> Result<VoiceStatus, VoiceError> {
        let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        guard.tts_enabled = settings.enabled;
        if !settings.voice_id.trim().is_empty() {
            guard.voice_id = settings.voice_id;
        }
        guard.speech_rate = settings.rate.clamp(0.5, 2.0);
        guard.volume = settings.volume.clamp(0.0, 1.0);
        Ok(Self::snapshot_locked(&guard))
    }

    pub fn begin_speech_stream(&self, thread_id: Option<String>) -> Option<SpeechStreamHandle> {
        let (voice_id, rate, volume, output_id, cancel, sink_slot) = {
            let mut guard = self.inner.lock().ok()?;
            if !guard.tts_enabled || guard.state == VoiceState::Recording {
                return None;
            }
            guard.cancel_flag.store(true, Ordering::Release);
            if let Some(pb) = guard.playback_handle.take() {
                pb.stop();
            }
            if let Some(old_slot) = guard.streaming_sink.take() {
                if let Ok(mut s) = old_slot.lock() {
                    if let Some(sink) = s.take() {
                        sink.stop();
                    }
                }
            }
            let session_id = self.next_session_id.fetch_add(1, Ordering::AcqRel);
            guard.session_id = session_id;
            guard.thread_id = thread_id;
            guard.cancel_flag = Arc::new(AtomicBool::new(false));
            guard.state = VoiceState::Speaking;
            let sink_slot = Arc::new(Mutex::new(None));
            guard.streaming_sink = Some(Arc::clone(&sink_slot));
            (
                guard.voice_id.clone(),
                guard.speech_rate,
                guard.volume,
                guard.selected_output_id.clone(),
                Arc::clone(&guard.cancel_flag),
                sink_slot,
            )
        };

        let sink = match self.backend.start_streaming_playback(output_id.as_deref()) {
            Ok(s) => s,
            Err(_) => {
                if let Ok(mut st) = self.inner.lock() {
                    st.state = VoiceState::Idle;
                }
                return None;
            }
        };
        if let Ok(mut slot) = sink_slot.lock() {
            *slot = Some(sink);
        }

        let (tx, rx) = mpsc::sync_channel::<String>(16);
        let tts = Arc::clone(&self.tts);
        let phon = Arc::clone(&self.phonemizer);
        let inner = Arc::clone(&self.inner);
        let cancel_worker = Arc::clone(&cancel);

        std::thread::Builder::new()
            .name("nexus-tts-stream".into())
            .spawn(move || {
                while let Ok(clause) = rx.recv() {
                    if cancel_worker.load(Ordering::Acquire) {
                        break;
                    }
                    match tts.synthesize(&clause, &voice_id, rate, phon.as_ref(), &cancel_worker) {
                        Ok(mut pcm) => {
                            if cancel_worker.load(Ordering::Acquire) {
                                break;
                            }
                            for s in &mut pcm {
                                *s = (*s * volume).clamp(-1.0, 1.0);
                            }
                            eprintln!("[nexus-tts] synthesized {} samples", pcm.len());
                            let pushed = if let Ok(slot) = sink_slot.lock() {
                                if let Some(sink) = slot.as_ref() {
                                    let r = sink.push_pcm(pcm, KOKORO_SAMPLE_RATE);
                                    if let Err(ref e) = r {
                                        eprintln!("[nexus-tts] push_pcm err: {e:?}");
                                    }
                                    r.is_ok()
                                } else {
                                    eprintln!("[nexus-tts] sink_slot empty");
                                    false
                                }
                            } else {
                                false
                            };
                            if !pushed {
                                break;
                            }
                        }
                        Err(err) => {
                            eprintln!("[nexus-tts] synth err: {err:?}");
                        }
                    }
                }
                if let Ok(mut st) = inner.lock() {
                    if st.state == VoiceState::Speaking {
                        st.state = VoiceState::Idle;
                    }
                }
            })
            .ok()?;

        Some(SpeechStreamHandle {
            buffer: StreamingSpeechBuffer::new(),
            tx: Some(tx),
            cancel,
        })
    }

    #[allow(dead_code)]
    pub fn speak_if_enabled(&self, thread_id: Option<String>, text: &str) {
        let (enabled, voice_id, rate, volume, output_id, cancel) = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            if !guard.tts_enabled || guard.state == VoiceState::Recording {
                return;
            }
            if let Some(pb) = guard.playback_handle.take() {
                pb.stop();
            }
            let session_id = self.next_session_id.fetch_add(1, Ordering::AcqRel);
            guard.session_id = session_id;
            guard.thread_id = thread_id;
            guard.cancel_flag = Arc::new(AtomicBool::new(false));
            guard.state = VoiceState::Speaking;
            (
                guard.tts_enabled,
                guard.voice_id.clone(),
                guard.speech_rate,
                guard.volume,
                guard.selected_output_id.clone(),
                Arc::clone(&guard.cancel_flag),
            )
        };
        if !enabled {
            return;
        }
        let tts = Arc::clone(&self.tts);
        let phon = Arc::clone(&self.phonemizer);
        let backend = Arc::clone(&self.backend);
        let inner = Arc::clone(&self.inner);
        let text_owned = text.to_string();
        std::thread::Builder::new()
            .name("nexus-tts-speak".into())
            .spawn(move || {
                let synth = tts.synthesize(&text_owned, &voice_id, rate, phon.as_ref(), &cancel);
                if cancel.load(Ordering::Acquire) {
                    if let Ok(mut st) = inner.lock() {
                        if st.state == VoiceState::Speaking {
                            st.state = VoiceState::Idle;
                        }
                    }
                    return;
                }
                match synth {
                    Ok(mut pcm) => {
                        for s in &mut pcm {
                            *s = (*s * volume).clamp(-1.0, 1.0);
                        }
                        if let Ok(pb) =
                            backend.play_samples(output_id.as_deref(), pcm, KOKORO_SAMPLE_RATE)
                        {
                            if let Ok(mut st) = inner.lock() {
                                if !cancel.load(Ordering::Acquire) {
                                    st.playback_handle = Some(pb);
                                } else {
                                    pb.stop();
                                    st.state = VoiceState::Stopped;
                                }
                            }
                        } else if let Ok(mut st) = inner.lock() {
                            st.state = VoiceState::Idle;
                        }
                    }
                    Err(_) => {
                        if let Ok(mut st) = inner.lock() {
                            st.state = VoiceState::Idle;
                        }
                    }
                }
            })
            .ok();
    }

    pub fn test_tts_voice(&self) -> Result<VoiceStatus, VoiceError> {
        let (voice_id, rate, volume, output_id, cancel) = {
            let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
            if guard.state == VoiceState::Recording {
                return Err(VoiceError::Busy);
            }
            if let Some(pb) = guard.playback_handle.take() {
                pb.stop();
            }
            guard.cancel_flag = Arc::new(AtomicBool::new(false));
            guard.state = VoiceState::Speaking;
            (
                guard.voice_id.clone(),
                guard.speech_rate,
                guard.volume,
                guard.selected_output_id.clone(),
                Arc::clone(&guard.cancel_flag),
            )
        };
        let mut pcm = self.tts.synthesize(
            "NEXUS voice systems are online and ready.",
            &voice_id,
            rate,
            self.phonemizer.as_ref(),
            &cancel,
        )?;
        for s in &mut pcm {
            *s = (*s * volume).clamp(-1.0, 1.0);
        }
        let pb = self
            .backend
            .play_samples(output_id.as_deref(), pcm, KOKORO_SAMPLE_RATE)?;
        let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        guard.playback_handle = Some(pb);
        Ok(Self::snapshot_locked(&guard))
    }

    pub fn list_devices(&self) -> Result<VoiceDeviceList, VoiceError> {
        let (inputs, outputs) = self.backend.list_devices()?;
        let guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        Ok(VoiceDeviceList {
            inputs,
            outputs,
            selected_input_id: guard.selected_input_id.clone(),
            selected_output_id: guard.selected_output_id.clone(),
        })
    }

    pub fn set_devices(
        &self,
        input_id: Option<String>,
        output_id: Option<String>,
    ) -> Result<VoiceStatus, VoiceError> {
        let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        if guard.state == VoiceState::Recording {
            return Err(VoiceError::Busy);
        }
        guard.selected_input_id = input_id;
        guard.selected_output_id = output_id;
        Ok(Self::snapshot_locked(&guard))
    }

    pub fn status(&self) -> Result<VoiceStatus, VoiceError> {
        let guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        Ok(Self::snapshot_locked(&guard))
    }

    pub fn start_recording(&self, thread_id: Option<String>) -> Result<VoiceStatus, VoiceError> {
        let (pb, stream_slot) = {
            let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
            if guard.state == VoiceState::Recording {
                return Err(VoiceError::Busy);
            }
            guard.cancel_flag.store(true, Ordering::Release);
            let pb = guard.playback_handle.take();
            let stream_slot = guard.streaming_sink.take();
            (pb, stream_slot)
        };
        if let Some(h) = pb {
            h.stop();
        }
        if let Some(slot) = stream_slot {
            if let Ok(mut s) = slot.lock() {
                if let Some(sink) = s.take() {
                    sink.stop();
                }
            }
        }
        let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        if guard.state == VoiceState::Recording {
            return Err(VoiceError::Busy);
        }
        guard.buffer_16k.clear();
        guard.vad_pending.clear();
        guard.input_level = 0.0;
        guard.speech_detected = false;
        guard.error = None;
        let session_id = self.next_session_id.fetch_add(1, Ordering::AcqRel);
        guard.session_id = session_id;
        guard.thread_id = thread_id.clone();
        guard.cancel_flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut vad) = self.vad.lock() {
            vad.reset();
        }

        let input_id = guard.selected_input_id.clone();
        let inner_chunk = Arc::clone(&self.inner);
        let vad_chunk = Arc::clone(&self.vad);
        let inner_err = Arc::clone(&self.inner);

        let handle = self.backend.start_capture(
            input_id.as_deref(),
            Box::new(move |samples, rms| {
                let Ok(mut st) = inner_chunk.lock() else {
                    return;
                };
                if st.state != VoiceState::Recording
                    || st.session_id != session_id
                    || st.thread_id != thread_id
                {
                    return;
                }
                st.input_level = rms;
                let remaining = MAX_BUFFER_SAMPLES.saturating_sub(st.buffer_16k.len());
                if remaining == 0 {
                    st.state = VoiceState::Error;
                    st.error = Some("Recording reached 30-second buffer limit.".into());
                    if let Some(h) = st.capture_handle.take() {
                        drop(st);
                        h.stop();
                    }
                    return;
                }
                let take = samples.len().min(remaining);
                st.buffer_16k.extend_from_slice(&samples[..take]);
                st.vad_pending.extend_from_slice(&samples[..take]);
                while st.vad_pending.len() >= VAD_FRAME_SAMPLES {
                    let frame: Vec<f32> = st.vad_pending.drain(..VAD_FRAME_SAMPLES).collect();
                    if let Ok(mut vad) = vad_chunk.lock() {
                        if matches!(
                            vad.assess_frame(&frame),
                            VadDecision::Speech | VadDecision::Endpoint
                        ) {
                            st.speech_detected = true;
                        }
                    }
                }
            }),
            Box::new(move |err| {
                if let Ok(mut st) = inner_err.lock() {
                    st.state = VoiceState::Error;
                    st.error = Some(match err {
                        VoiceError::PermissionDenied => "Microphone permission denied.".into(),
                        VoiceError::DeviceUnavailable => "Audio device disconnected.".into(),
                        _ => "Audio capture failed.".into(),
                    });
                    st.buffer_16k.clear();
                    st.vad_pending.clear();
                }
            }),
        )?;

        guard.state = VoiceState::Recording;
        guard.capture_handle = Some(handle);
        Ok(Self::snapshot_locked(&guard))
    }

    pub fn stop(&self) -> Result<VoiceStatus, VoiceError> {
        let (cap, pb, stream_slot, snap) = {
            let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
            guard.cancel_flag.store(true, Ordering::Release);
            let cap = guard.capture_handle.take();
            let pb = guard.playback_handle.take();
            let stream_slot = guard.streaming_sink.take();
            guard.state = VoiceState::Stopped;
            guard.buffer_16k.clear();
            guard.vad_pending.clear();
            guard.input_level = 0.0;
            guard.thread_id = None;
            (cap, pb, stream_slot, Self::snapshot_locked(&guard))
        };
        if let Some(h) = cap {
            h.stop();
        }
        if let Some(h) = pb {
            h.stop();
        }
        if let Some(slot) = stream_slot {
            if let Ok(mut s) = slot.lock() {
                if let Some(sink) = s.take() {
                    sink.stop();
                }
            }
        }
        Ok(snap)
    }

    pub fn stop_and_transcribe(
        &self,
        expected_thread_id: Option<String>,
    ) -> Result<TranscriptionResult, VoiceError> {
        let (cap, samples, speech_detected, session_id, thread_id, cancel) = {
            let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
            if guard.thread_id != expected_thread_id {
                return Err(VoiceError::Cancelled);
            }
            let cap = guard.capture_handle.take();
            let samples = std::mem::take(&mut guard.buffer_16k);
            let speech_detected = guard.speech_detected;
            guard.vad_pending.clear();
            guard.input_level = 0.0;
            guard.state = VoiceState::Stopped;
            (
                cap,
                samples,
                speech_detected,
                guard.session_id,
                guard.thread_id.clone(),
                Arc::clone(&guard.cancel_flag),
            )
        };
        if let Some(h) = cap {
            h.stop();
        }
        if samples.is_empty() || !speech_detected {
            return Err(VoiceError::InvalidInput);
        }
        if !self.stt.is_available() {
            return Err(VoiceError::ModelUnavailable);
        }
        let started = Instant::now();
        let out = self.stt.transcribe(&samples, &cancel)?;
        if cancel.load(Ordering::Acquire) {
            return Err(VoiceError::Cancelled);
        }
        let guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        if guard.session_id != session_id || guard.thread_id != thread_id {
            return Err(VoiceError::Cancelled);
        }
        let audio_duration_ms = (samples.len() as u64 * 1000 / TARGET_SAMPLE_RATE as u64) as u32;
        Ok(TranscriptionResult {
            session_id,
            thread_id,
            text: out.text,
            detected_language: out.detected_language,
            script: out.script,
            audio_duration_ms,
            processing_ms: started.elapsed().as_millis() as u32,
            backend: out.backend,
        })
    }

    pub fn play_test_tone(&self) -> Result<VoiceStatus, VoiceError> {
        let mut guard = self.inner.lock().map_err(|_| VoiceError::Busy)?;
        if guard.state == VoiceState::Recording {
            return Err(VoiceError::Busy);
        }
        if let Some(pb) = guard.playback_handle.take() {
            pb.stop();
        }
        // Short 220 ms 440 Hz chime at low amplitude for output device verification.
        let len = (TARGET_SAMPLE_RATE as usize) * 22 / 100;
        let samples: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / TARGET_SAMPLE_RATE as f32;
                let env = (1.0 - (i as f32 / len as f32)).max(0.0);
                (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.12 * env
            })
            .collect();
        let pb = self.backend.play_samples(
            guard.selected_output_id.as_deref(),
            samples,
            TARGET_SAMPLE_RATE,
        )?;
        guard.playback_handle = Some(pb);
        Ok(Self::snapshot_locked(&guard))
    }

    pub fn shutdown(&self) {
        let _ = self.stop();
    }

    fn snapshot_locked(guard: &VoiceInternal) -> VoiceStatus {
        let buffered = guard.buffer_16k.len() as u32;
        let elapsed_ms = (buffered as u64 * 1000 / TARGET_SAMPLE_RATE as u64) as u32;
        VoiceStatus {
            state: guard.state,
            thread_id: guard.thread_id.clone(),
            input_level: guard.input_level,
            elapsed_ms,
            max_duration_ms: (MAX_RECORD_SECONDS * 1000) as u32,
            buffered_samples: buffered,
            speech_detected: guard.speech_detected,
            selected_input_id: guard.selected_input_id.clone(),
            selected_output_id: guard.selected_output_id.clone(),
            tts_enabled: guard.tts_enabled,
            voice_id: guard.voice_id.clone(),
            speech_rate: guard.speech_rate,
            volume: guard.volume,
            error: guard.error.clone(),
        }
    }
}

struct UnavailableTtsEngine;
impl TtsEngine for UnavailableTtsEngine {
    fn backend_name(&self) -> &'static str {
        "tts_unavailable"
    }
    fn is_available(&self) -> bool {
        false
    }
    fn list_voices(&self) -> Vec<VoiceInfo> {
        Vec::new()
    }
    fn synthesize(
        &self,
        _text: &str,
        _voice_id: &str,
        _speed: f32,
        _phonemizer: &dyn Phonemizer,
        _cancel: &AtomicBool,
    ) -> Result<Vec<f32>, VoiceError> {
        Err(VoiceError::ModelUnavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use audio::resample_to_16k_mono;
    use std::sync::atomic::{AtomicBool, Ordering};
    use types::{AudioDeviceInfo, AudioDirection};

    struct FakeHandle(Arc<AtomicBool>);
    impl AudioHandle for FakeHandle {
        fn stop(self: Box<Self>) {
            self.0.store(true, Ordering::Release);
        }
    }

    struct FakeBackend {
        fail_permission: bool,
        stopped_flag: Arc<AtomicBool>,
        chunk_tx: Mutex<Option<audio::ChunkCallback>>,
        err_tx: Mutex<Option<audio::ErrorCallback>>,
    }

    impl FakeBackend {
        fn new(fail_permission: bool) -> Self {
            Self {
                fail_permission,
                stopped_flag: Arc::new(AtomicBool::new(false)),
                chunk_tx: Mutex::new(None),
                err_tx: Mutex::new(None),
            }
        }

        fn push_chunk(&self, samples: &[f32], rms: f32) {
            if let Some(cb) = self.chunk_tx.lock().unwrap().as_mut() {
                cb(samples, rms);
            }
        }

        fn trigger_error(&self, err: VoiceError) {
            if let Some(cb) = self.err_tx.lock().unwrap().as_mut() {
                cb(err);
            }
        }
    }

    impl AudioBackend for FakeBackend {
        fn list_devices(&self) -> Result<(Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>), VoiceError> {
            Ok((
                vec![AudioDeviceInfo {
                    id: "mic-1".into(),
                    name: "Mock Mic".into(),
                    is_default: true,
                    direction: AudioDirection::Input,
                }],
                vec![AudioDeviceInfo {
                    id: "spk-1".into(),
                    name: "Mock Speaker".into(),
                    is_default: true,
                    direction: AudioDirection::Output,
                }],
            ))
        }

        fn start_capture(
            &self,
            _device_id: Option<&str>,
            on_chunk: audio::ChunkCallback,
            on_error: audio::ErrorCallback,
        ) -> Result<Box<dyn AudioHandle>, VoiceError> {
            if self.fail_permission {
                return Err(VoiceError::PermissionDenied);
            }
            *self.chunk_tx.lock().unwrap() = Some(on_chunk);
            *self.err_tx.lock().unwrap() = Some(on_error);
            Ok(Box::new(FakeHandle(Arc::clone(&self.stopped_flag))))
        }

        fn play_samples(
            &self,
            _device_id: Option<&str>,
            _samples: Vec<f32>,
            _sample_rate: u32,
        ) -> Result<Box<dyn AudioHandle>, VoiceError> {
            Ok(Box::new(FakeHandle(Arc::clone(&self.stopped_flag))))
        }

        fn start_streaming_playback(
            &self,
            _device_id: Option<&str>,
        ) -> Result<Box<dyn StreamingAudioSink>, VoiceError> {
            Ok(Box::new(FakeStreamingSink(Arc::clone(&self.stopped_flag))))
        }
    }

    struct FakeStreamingSink(Arc<AtomicBool>);
    impl StreamingAudioSink for FakeStreamingSink {
        fn push_pcm(&self, _samples: Vec<f32>, _sample_rate: u32) -> Result<(), VoiceError> {
            if self.0.load(Ordering::Acquire) {
                Err(VoiceError::Cancelled)
            } else {
                Ok(())
            }
        }
        fn stop(self: Box<Self>) {
            self.0.store(true, Ordering::Release);
        }
    }

    #[test]
    fn bounded_buffer_caps_at_max_samples_and_stop_releases_device() {
        let backend = Arc::new(FakeBackend::new(false));
        let engine = VoiceEngine::with_adapters(backend.clone(), Box::new(EnergyVad::default()));
        let st = engine.start_recording(Some("t1".into())).unwrap();
        assert_eq!(st.state, VoiceState::Recording);

        let loud = vec![0.25f32; 1024];
        backend.push_chunk(&loud, 0.25);
        let mid = engine.status().unwrap();
        assert_eq!(mid.buffered_samples, 1024);
        assert!(mid.speech_detected);

        let huge = vec![0.1f32; MAX_BUFFER_SAMPLES];
        backend.push_chunk(&huge, 0.1);
        let capped = engine.status().unwrap();
        assert_eq!(capped.buffered_samples as usize, MAX_BUFFER_SAMPLES);

        // Next chunk triggers bounded limit error and releases handle.
        backend.push_chunk(&loud, 0.1);
        assert_eq!(engine.status().unwrap().state, VoiceState::Error);
        assert!(backend.stopped_flag.load(Ordering::Acquire));

        let stopped = engine.stop().unwrap();
        assert_eq!(stopped.state, VoiceState::Stopped);
        assert_eq!(stopped.buffered_samples, 0);
        assert!(stopped.thread_id.is_none());
    }

    #[test]
    fn permission_denied_and_disconnect_errors_preserve_stability() {
        let denied_backend = Arc::new(FakeBackend::new(true));
        let denied_engine =
            VoiceEngine::with_adapters(denied_backend, Box::new(EnergyVad::default()));
        assert_eq!(
            denied_engine.start_recording(Some("t1".into())),
            Err(VoiceError::PermissionDenied)
        );

        let live_backend = Arc::new(FakeBackend::new(false));
        let engine =
            VoiceEngine::with_adapters(live_backend.clone(), Box::new(EnergyVad::default()));
        engine.start_recording(Some("t1".into())).unwrap();
        live_backend.trigger_error(VoiceError::DeviceUnavailable);
        let st = engine.status().unwrap();
        assert_eq!(st.state, VoiceState::Error);
        assert_eq!(st.error.as_deref(), Some("Audio device disconnected."));
        assert_eq!(st.buffered_samples, 0);
    }

    #[test]
    fn energy_vad_detects_speech_and_hangover_endpoint() {
        let mut vad = EnergyVad::new(0.02, 2);
        let quiet = vec![0.0f32; VAD_FRAME_SAMPLES];
        let loud = vec![0.1f32; VAD_FRAME_SAMPLES];
        assert_eq!(vad.assess_frame(&quiet), VadDecision::Silence);
        assert_eq!(vad.assess_frame(&loud), VadDecision::Speech);
        assert_eq!(vad.assess_frame(&quiet), VadDecision::Speech);
        assert_eq!(vad.assess_frame(&quiet), VadDecision::Endpoint);
        assert_eq!(vad.assess_frame(&quiet), VadDecision::Silence);
    }

    #[test]
    fn rubato_resamples_48k_stereo_to_16k_mono() {
        let stereo_48k: Vec<f32> = (0..4800 * 2)
            .map(|i| (i as f32 * 0.01).sin() * 0.2)
            .collect();
        let out = resample_to_16k_mono(&stereo_48k, 2, 48_000).unwrap();
        assert!((out.len() as isize - 1600).abs() <= 64);
    }

    struct MockStt;
    impl SttEngine for MockStt {
        fn backend_name(&self) -> &'static str {
            "mock_stt"
        }
        fn is_available(&self) -> bool {
            true
        }
        fn transcribe(
            &self,
            _audio_16k: &[f32],
            cancel: &AtomicBool,
        ) -> Result<stt::SttOutput, VoiceError> {
            if cancel.load(Ordering::Acquire) {
                return Err(VoiceError::Cancelled);
            }
            let text = "NEXUS, Calculator kholo".to_string();
            Ok(stt::SttOutput {
                script: stt::detect_script(&text),
                text,
                detected_language: "hi-en".into(),
                backend: "mock_stt".into(),
            })
        }
    }

    #[test]
    fn stt_session_isolation_and_cancellation() {
        let backend = Arc::new(FakeBackend::new(false));
        let engine = VoiceEngine::with_all(
            backend.clone(),
            Box::new(EnergyVad::default()),
            Arc::new(MockStt),
        );

        engine.start_recording(Some("t1".into())).unwrap();
        backend.push_chunk(&vec![0.2f32; 1600], 0.2);

        // Wrong thread_id is rejected as cancelled without leaking transcript.
        assert_eq!(
            engine.stop_and_transcribe(Some("t2".into())),
            Err(VoiceError::Cancelled)
        );

        // Matching thread_id returns transcript with session metadata.
        let res = engine.stop_and_transcribe(Some("t1".into())).unwrap();
        assert_eq!(res.thread_id.as_deref(), Some("t1"));
        assert_eq!(res.text, "NEXUS, Calculator kholo");
        assert_eq!(res.script, types::TranscriptScript::Latin);

        // Calling stop() cancels recording and clears buffer.
        engine.start_recording(Some("t1".into())).unwrap();
        backend.push_chunk(&vec![0.2f32; 1600], 0.2);
        engine.stop().unwrap();
        assert_eq!(
            engine.stop_and_transcribe(Some("t1".into())),
            Err(VoiceError::Cancelled)
        );
    }

    #[test]
    fn detect_script_distinguishes_latin_devanagari_and_mixed() {
        assert_eq!(
            stt::detect_script("Open Calculator"),
            types::TranscriptScript::Latin
        );
        assert_eq!(
            stt::detect_script("कैलकुलेटर खोलो"),
            types::TranscriptScript::Devanagari
        );
        assert_eq!(
            stt::detect_script("NEXUS, कैलकुलेटर kholo"),
            types::TranscriptScript::Mixed
        );
    }

    #[test]
    fn silero_vad_onnx_executes_and_silence_only_is_rejected() {
        let model_path = std::env::var_os("LOCALAPPDATA").map(|root| {
            std::path::PathBuf::from(root)
                .join("dev.nexus.workspace")
                .join("models")
                .join("silero")
                .join("silero_vad.onnx")
        });
        if let Some(path) = model_path.filter(|p| p.exists()) {
            let mut vad = SileroVad::load(&path).expect("silero_vad.onnx should load");
            assert_eq!(vad.backend_name(), "silero_vad_v5_onnx");
            let silence = vec![0.0f32; VAD_FRAME_SAMPLES];
            let prob_silence = vad.last_probability(&silence).unwrap();
            assert!(
                prob_silence < 0.25,
                "silence probability too high: {prob_silence}"
            );
            vad.reset();
        }

        // Silence-only recording must be rejected without invoking STT.
        let backend = Arc::new(FakeBackend::new(false));
        let engine = VoiceEngine::with_all(
            backend.clone(),
            Box::new(EnergyVad::default()),
            Arc::new(MockStt),
        );
        engine.start_recording(Some("t1".into())).unwrap();
        backend.push_chunk(&vec![0.0f32; VAD_FRAME_SAMPLES * 2], 0.0);
        assert_eq!(
            engine.stop_and_transcribe(Some("t1".into())),
            Err(VoiceError::InvalidInput)
        );
    }

    #[test]
    fn missing_or_corrupted_model_returns_model_unavailable() {
        let missing = WhisperCudaStt::new(
            std::path::PathBuf::from("C:\\nonexistent\\whisper.dll"),
            std::path::PathBuf::from("C:\\nonexistent\\model.bin"),
        );
        assert!(!missing.is_available());
        let cancel = AtomicBool::new(false);
        assert_eq!(
            missing.transcribe(&vec![0.1f32; 1600], &cancel),
            Err(VoiceError::ModelUnavailable)
        );
    }

    #[test]
    fn whisper_ffi_abi_and_kokoro_onnx_schema_check() {
        // 1. Verify Whisper C ABI struct alignment & null-safe abort callback.
        assert!(!unsafe { stt::test_abort_callback(std::ptr::null_mut()) });
        let cancel = AtomicBool::new(true);
        assert!(unsafe { stt::test_abort_callback((&cancel as *const AtomicBool) as *mut _) });

        // 2. Inspect actual downloaded Kokoro-82M quantized ONNX input/output schema.
        let kokoro_path = std::env::var_os("LOCALAPPDATA").map(|root| {
            std::path::PathBuf::from(root)
                .join("dev.nexus.workspace")
                .join("models")
                .join("kokoro")
                .join("model_quantized.onnx")
        });
        if let Some(path) = kokoro_path.filter(|p| p.exists()) {
            let env = shared_ort_env().unwrap();
            let session = ort::session::Session::builder(env)
                .unwrap()
                .with_intra_threads(1)
                .unwrap()
                .commit_from_file(&path)
                .expect("kokoro model_quantized.onnx should load");
            let inputs: Vec<String> = session
                .inputs()
                .iter()
                .map(|i| i.name().to_string())
                .collect();
            let outputs: Vec<String> = session
                .outputs()
                .iter()
                .map(|o| o.name().to_string())
                .collect();
            assert!(
                inputs.contains(&"input_ids".to_string()) || inputs.contains(&"tokens".to_string())
            );
            assert!(!outputs.is_empty());
            println!("KOKORO_INPUTS={inputs:?} | KOKORO_OUTPUTS={outputs:?}");
        }
    }

    #[test]
    #[ignore = "live GPU Whisper CUDA + Silero VAD benchmark"]
    fn live_whisper_cuda_and_silero_eval() {
        let stt = WhisperCudaStt::discover_default().expect("AppData models dir");
        assert!(stt.is_available(), "CUDA runtime or model missing");

        // Load optional synthetic WAV fixture from NEXUS_EVAL_WAV if provided, else 2s tone+speech check.
        let wav_path = std::env::var("NEXUS_EVAL_WAV").ok();
        let samples: Vec<f32> = if let Some(path) = wav_path {
            let bytes = std::fs::read(&path).expect("read eval wav");
            // Parse 16-bit PCM WAV payload after 'data' chunk
            let pos = bytes
                .windows(4)
                .position(|w| w == b"data")
                .expect("wav data chunk");
            let pcm_bytes = &bytes[pos + 8..];
            pcm_bytes
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                .collect()
        } else {
            vec![0.0f32; 16_000]
        };

        let cancel = AtomicBool::new(false);
        let t0 = Instant::now();
        let cold = stt.transcribe(&samples, &cancel).unwrap();
        let cold_ms = t0.elapsed().as_millis();
        println!(
            "COLD | ms={cold_ms} | lang={} | script={:?} | backend={} | text={}",
            cold.detected_language, cold.script, cold.backend, cold.text
        );

        let t1 = Instant::now();
        let warm = stt.transcribe(&samples, &cancel).unwrap();
        let warm_ms = t1.elapsed().as_millis();
        let dur_ms = (samples.len() as f64 / 16.0).max(1.0);
        let rtf = warm_ms as f64 / dur_ms;
        println!(
            "WARM | ms={warm_ms} | rtf={rtf:.3} | lang={} | script={:?} | text={}",
            warm.detected_language, warm.script, warm.text
        );
    }

    #[test]
    fn speech_normalization_and_multilingual_segmentation() {
        let md = "Here is the Rust fix:\n```rust\nfn main() {\n  println!(\"hi\");\n}\n```\nSee https://example.com/docs for details.";
        let norm = g2p::normalize_for_speech(md);
        assert!(norm.contains("Code block omitted."));
        assert!(norm.contains("link"));
        assert!(!norm.contains("println!"));
        assert!(!norm.contains("https://"));

        let segs = g2p::segment_for_speech(
            "Open Calculator. कैलकुलेटर खोलो। Nexus, Calculator kholo aur status batao.",
        );
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].lang_code, "en-gb");
        assert_eq!(segs[1].lang_code, "hi");
        assert_eq!(segs[2].lang_code, "hi");
    }

    #[test]
    #[ignore = "live 3-model workload (gemma4:12b + Whisper CUDA + Kokoro-82M + eSpeak NG)"]
    fn live_kokoro_tts_and_three_model_eval() {
        let phon = EspeakPhonemizer::discover_default().expect("eSpeak NG path");
        assert!(phon.is_available(), "eSpeak NG missing");
        let tts = KokoroTtsEngine::discover_default().expect("Kokoro model path");
        assert!(tts.is_available(), "Kokoro ONNX missing");
        let cancel = AtomicBool::new(false);

        let samples = [
            (
                "en_conv",
                "bm_george",
                "Good morning. NEXUS voice systems are online and ready.",
            ),
            (
                "en_tech",
                "bm_george",
                "Open Calculator and check the Rust tokio async runtime for December 24, 2026.",
            ),
            (
                "en_daniel",
                "bm_daniel",
                "NEXUS is ready to assist with your local workspace.",
            ),
            (
                "en_lewis",
                "bm_lewis",
                "NEXUS is ready to assist with your local workspace.",
            ),
            (
                "hi_devanagari",
                "hm_omega",
                "नमस्ते, मैं नेक्सस हूँ। कैलकुलेटर खोलो और सिस्टम की स्थिति बताओ।",
            ),
            (
                "hi_psi",
                "hm_psi",
                "नमस्ते, मैं नेक्सस हूँ। आज की तारीख २४ दिसंबर २०२६ है।",
            ),
            (
                "hinglish_mix",
                "bm_george",
                "Nexus, Calculator kholo aur Rust build status batao.",
            ),
            (
                "hi_with_en_tech",
                "hm_omega",
                "कैलकुलेटर खोलो और Rust tokio runtime की जांच करो।",
            ),
        ];

        for (i, (label, voice, text)) in samples.iter().enumerate() {
            let t0 = Instant::now();
            let pcm = tts.synthesize(text, voice, 1.0, &phon, &cancel).unwrap();
            let ms = t0.elapsed().as_millis();
            let audio_ms = (pcm.len() as f64 * 1000.0) / KOKORO_SAMPLE_RATE as f64;
            let rtf = ms as f64 / audio_ms.max(1.0);
            println!(
                "TTS_EVAL[{i}] {label} | voice={voice} | synth_ms={ms} | audio_ms={audio_ms:.0} | rtf={rtf:.3} | samples={}",
                pcm.len()
            );
            assert!(!pcm.is_empty());
        }
    }

    #[test]
    fn streaming_speech_buffer_handles_split_code_fences_and_clauses() {
        let mut buf = StreamingSpeechBuffer::new();
        assert!(buf.push_delta("Hello NEXUS, ").is_empty());
        let first = buf.push_delta("systems are online. ``");
        assert_eq!(first, vec!["Hello NEXUS, systems are online."]);
        assert!(buf
            .push_delta("`rust\nfn main() {\n  println!(\"hi\");\n}\n``")
            .is_empty());
        let after = buf.push_delta("` Done checking.");
        assert!(after.iter().any(|s| s.contains("Code block omitted.")));
        assert_eq!(buf.flush(), None);
    }

    #[test]
    fn romanized_hindi_g2p_normalization_preserves_english_tech_terms() {
        let out =
            g2p::normalize_romanized_hindi_for_g2p("Calculator kholo aur Rust tokio status batao");
        assert_eq!(out, "Calculator खोलो और Rust tokio status बताओ");
    }

    struct MockPhonemizer;
    impl Phonemizer for MockPhonemizer {
        fn backend_name(&self) -> &'static str {
            "mock_phon"
        }
        fn is_available(&self) -> bool {
            true
        }
        fn phonemize(&self, _text: &str, _lang_code: &str) -> Result<String, VoiceError> {
            Ok("həlˈəʊ".into())
        }
    }

    struct MockTts(Arc<AtomicU64>);
    impl TtsEngine for MockTts {
        fn backend_name(&self) -> &'static str {
            "mock_tts"
        }
        fn is_available(&self) -> bool {
            true
        }
        fn list_voices(&self) -> Vec<VoiceInfo> {
            Vec::new()
        }
        fn synthesize(
            &self,
            _text: &str,
            _voice_id: &str,
            _speed: f32,
            _phonemizer: &dyn Phonemizer,
            cancel: &AtomicBool,
        ) -> Result<Vec<f32>, VoiceError> {
            if cancel.load(Ordering::Acquire) {
                return Err(VoiceError::Cancelled);
            }
            self.0.fetch_add(1, Ordering::AcqRel);
            Ok(vec![0.1f32; 4800])
        }
    }

    #[test]
    fn incremental_speech_stream_cancels_on_stop_and_blocks_half_duplex_while_recording() {
        let backend = Arc::new(FakeBackend::new(false));
        let synth_count = Arc::new(AtomicU64::new(0));
        let engine = VoiceEngine::with_engines(
            backend.clone(),
            Box::new(EnergyVad::default()),
            Arc::new(MockStt),
            Arc::new(MockPhonemizer),
            Arc::new(MockTts(Arc::clone(&synth_count))),
        );

        // TTS disabled by default.
        assert!(engine.begin_speech_stream(Some("t1".into())).is_none());

        // Enable TTS and verify half-duplex blocks speech while recording.
        engine
            .set_speech_settings(SpeechSettings {
                enabled: true,
                voice_id: "bm_george".into(),
                rate: 1.0,
                volume: 0.8,
            })
            .unwrap();
        engine.start_recording(Some("t1".into())).unwrap();
        assert!(engine.begin_speech_stream(Some("t1".into())).is_none());
        engine.stop().unwrap();

        // Now start incremental speech stream, push delta, then stop().
        backend.stopped_flag.store(false, Ordering::Release);
        let mut stream = engine.begin_speech_stream(Some("t1".into())).unwrap();
        stream.push_delta("NEXUS voice systems are ready. ");
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(synth_count.load(Ordering::Acquire) >= 1);
        engine.stop().unwrap();
        assert!(backend.stopped_flag.load(Ordering::Acquire));
        stream.cancel();
    }

    #[test]
    #[ignore = "live WASAPI output device and resampler probe"]
    fn live_audio_output_probe() {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let dev = host.default_output_device().expect("default output");
        let cfg: cpal::StreamConfig = dev.default_output_config().expect("output cfg").into();
        println!(
            "OUT_DEV={} | rate={} | channels={}",
            dev.description()
                .map(|d| d.name().to_string())
                .unwrap_or_default(),
            cfg.sample_rate,
            cfg.channels
        );
        let fft_res = rubato::Fft::<f32>::new(
            24_000,
            cfg.sample_rate as usize,
            1024,
            1,
            rubato::FixedSync::Input,
        );
        println!("FFT_24K_TO_OUT_OK={}", fft_res.is_ok());
        if let Err(e) = fft_res {
            println!("FFT_ERR={e:?}");
        }
    }

    #[test]
    #[ignore = "live streaming TTS playback probe"]
    fn live_streaming_tts_playback_probe() {
        let engine = VoiceEngine::new();
        engine
            .set_speech_settings(SpeechSettings {
                enabled: true,
                voice_id: "bm_george".into(),
                rate: 1.0,
                volume: 0.9,
            })
            .unwrap();
        let mut stream = engine
            .begin_speech_stream(Some("probe".into()))
            .expect("begin_speech_stream returned None");
        stream.push_delta("NEXUS voice systems are online and ready. ");
        stream.finish();
        std::thread::sleep(std::time::Duration::from_secs(4));
        engine.stop().unwrap();
    }
}
