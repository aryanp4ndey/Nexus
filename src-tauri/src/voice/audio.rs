use super::types::{AudioDeviceInfo, AudioDirection, VoiceError};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, Stream, StreamConfig,
};
use rubato::{
    audioadapter::Adapter, audioadapter_buffers::direct::SequentialSliceOfVecs, Fft, FixedSync,
    Resampler,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, SyncSender},
    Arc,
};
use std::thread::JoinHandle;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const MAX_RECORD_SECONDS: usize = 30;
pub const MAX_BUFFER_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * MAX_RECORD_SECONDS;
const CAPTURE_QUEUE_CAPACITY: usize = 64;
const PLAYBACK_QUEUE_CAPACITY: usize = 8;

pub type ChunkCallback = Box<dyn FnMut(&[f32], f32) + Send + 'static>;
pub type ErrorCallback = Box<dyn FnMut(VoiceError) + Send + 'static>;

pub trait AudioHandle: Send {
    fn stop(self: Box<Self>);
}

pub trait StreamingAudioSink: Send {
    fn push_pcm(&self, samples: Vec<f32>, sample_rate: u32) -> Result<(), VoiceError>;
    fn stop(self: Box<Self>);
}

pub trait AudioBackend: Send + Sync {
    fn list_devices(&self) -> Result<(Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>), VoiceError>;
    fn start_capture(
        &self,
        device_id: Option<&str>,
        on_chunk: ChunkCallback,
        on_error: ErrorCallback,
    ) -> Result<Box<dyn AudioHandle>, VoiceError>;
    fn play_samples(
        &self,
        device_id: Option<&str>,
        samples: Vec<f32>,
        sample_rate: u32,
    ) -> Result<Box<dyn AudioHandle>, VoiceError>;
    fn start_streaming_playback(
        &self,
        device_id: Option<&str>,
    ) -> Result<Box<dyn StreamingAudioSink>, VoiceError>;
}

pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

pub fn resample_to_16k_mono(
    interleaved: &[f32],
    channels: u16,
    sample_rate: u32,
) -> Result<Vec<f32>, VoiceError> {
    if sample_rate == 0 || channels == 0 {
        return Err(VoiceError::InvalidInput);
    }
    let mono = downmix_to_mono(interleaved, channels as usize);
    if mono.is_empty() || sample_rate == TARGET_SAMPLE_RATE {
        return Ok(mono);
    }
    let input_len = mono.len();
    let input_data = vec![mono];
    let adapter =
        SequentialSliceOfVecs::new(&input_data, 1, input_len).map_err(|_| VoiceError::Internal)?;
    let chunk_size = 1024usize.min(input_len.max(64));
    let mut resampler = Fft::<f32>::new(
        sample_rate as usize,
        TARGET_SAMPLE_RATE as usize,
        chunk_size,
        1,
        FixedSync::Input,
    )
    .map_err(|_| VoiceError::Internal)?;
    let output = resampler
        .process_all(&adapter, input_len, None)
        .map_err(|_| VoiceError::Internal)?;
    let mut out = Vec::with_capacity(output.frames());
    for frame in 0..output.frames() {
        out.push(output.read_sample(0, frame).unwrap_or(0.0));
    }
    Ok(out)
}

pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt().clamp(0.0, 1.0)
}

struct CpalCaptureHandle {
    _stream: Stream,
    active: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

// SAFETY: Stream is dropped only on stop() when shutting down the audio session.
unsafe impl Send for CpalCaptureHandle {}

impl AudioHandle for CpalCaptureHandle {
    fn stop(mut self: Box<Self>) {
        self.active.store(false, Ordering::Release);
        drop(self._stream);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

struct CpalPlaybackHandle {
    _stream: Stream,
    active: Arc<AtomicBool>,
}

// SAFETY: Stream is dropped only on stop() when shutting down playback.
unsafe impl Send for CpalPlaybackHandle {}

impl AudioHandle for CpalPlaybackHandle {
    fn stop(self: Box<Self>) {
        self.active.store(false, Ordering::Release);
        drop(self._stream);
    }
}

pub struct CpalAudioBackend;

fn device_id_str(device: &Device, fallback_idx: usize, prefix: &str) -> String {
    device
        .id()
        .map(|id| format!("{id:?}"))
        .unwrap_or_else(|_| format!("{prefix}-{fallback_idx}"))
}

fn device_name_str(device: &Device, fallback_idx: usize, label: &str) -> String {
    device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| format!("{label} #{fallback_idx}"))
}

fn map_cpal_stream_err(err: impl std::fmt::Display) -> VoiceError {
    let msg = err.to_string().to_lowercase();
    if msg.contains("access") || msg.contains("denied") || msg.contains("permission") {
        VoiceError::PermissionDenied
    } else {
        VoiceError::DeviceUnavailable
    }
}

impl AudioBackend for CpalAudioBackend {
    fn list_devices(&self) -> Result<(Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>), VoiceError> {
        let host = cpal::default_host();
        let default_in = host
            .default_input_device()
            .and_then(|d| d.id().ok().map(|id| format!("{id:?}")));
        let default_out = host
            .default_output_device()
            .and_then(|d| d.id().ok().map(|id| format!("{id:?}")));

        let mut inputs = Vec::new();
        if let Ok(devs) = host.input_devices() {
            for (idx, dev) in devs.enumerate() {
                let id = device_id_str(&dev, idx, "in");
                let is_default = default_in.as_deref() == Some(id.as_str());
                inputs.push(AudioDeviceInfo {
                    id,
                    name: device_name_str(&dev, idx + 1, "Microphone"),
                    is_default,
                    direction: AudioDirection::Input,
                });
            }
        }

        let mut outputs = Vec::new();
        if let Ok(devs) = host.output_devices() {
            for (idx, dev) in devs.enumerate() {
                let id = device_id_str(&dev, idx, "out");
                let is_default = default_out.as_deref() == Some(id.as_str());
                outputs.push(AudioDeviceInfo {
                    id,
                    name: device_name_str(&dev, idx + 1, "Speaker"),
                    is_default,
                    direction: AudioDirection::Output,
                });
            }
        }

        Ok((inputs, outputs))
    }

    fn start_capture(
        &self,
        device_id: Option<&str>,
        mut on_chunk: ChunkCallback,
        on_error: ErrorCallback,
    ) -> Result<Box<dyn AudioHandle>, VoiceError> {
        let host = cpal::default_host();
        let device = match device_id {
            Some(wanted) => host
                .input_devices()
                .map_err(map_cpal_stream_err)?
                .enumerate()
                .find(|(idx, d)| device_id_str(d, *idx, "in") == wanted)
                .map(|(_, d)| d)
                .ok_or(VoiceError::DeviceUnavailable)?,
            None => host
                .default_input_device()
                .ok_or(VoiceError::DeviceUnavailable)?,
        };

        let supported = device.default_input_config().map_err(map_cpal_stream_err)?;
        let config: StreamConfig = supported.into();
        let channels = config.channels;
        let sample_rate = config.sample_rate;
        let active = Arc::new(AtomicBool::new(true));
        let active_cb = Arc::clone(&active);
        let active_worker = Arc::clone(&active);
        let (tx, rx): (SyncSender<Vec<f32>>, _) = mpsc::sync_channel(CAPTURE_QUEUE_CAPACITY);
        let err_cb = Arc::new(std::sync::Mutex::new(on_error));

        let worker = std::thread::Builder::new()
            .name("nexus-voice-capture".into())
            .spawn(move || {
                while let Ok(raw) = rx.recv() {
                    if !active_worker.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(mono_16k) = resample_to_16k_mono(&raw, channels, sample_rate) {
                        let rms = compute_rms(&mono_16k);
                        on_chunk(&mono_16k, rms);
                    }
                }
            })
            .map_err(|_| VoiceError::Internal)?;

        let stream = device
            .build_input_stream(
                config,
                move |data: &[f32], _| {
                    if !active_cb.load(Ordering::Acquire) {
                        return;
                    }
                    // Non-blocking bounded handoff: never allocate FFT or block inside WASAPI callback.
                    let _ = tx.try_send(data.to_vec());
                },
                move |err| {
                    if let Ok(mut guard) = err_cb.lock() {
                        (*guard)(map_cpal_stream_err(err));
                    }
                },
                None,
            )
            .map_err(map_cpal_stream_err)?;

        stream.play().map_err(map_cpal_stream_err)?;
        Ok(Box::new(CpalCaptureHandle {
            _stream: stream,
            active,
            worker: Some(worker),
        }))
    }

    fn play_samples(
        &self,
        device_id: Option<&str>,
        samples: Vec<f32>,
        sample_rate: u32,
    ) -> Result<Box<dyn AudioHandle>, VoiceError> {
        if samples.is_empty() || sample_rate == 0 {
            return Err(VoiceError::InvalidInput);
        }
        let host = cpal::default_host();
        let device = match device_id {
            Some(wanted) => host
                .output_devices()
                .map_err(map_cpal_stream_err)?
                .enumerate()
                .find(|(idx, d)| device_id_str(d, *idx, "out") == wanted)
                .map(|(_, d)| d)
                .ok_or(VoiceError::DeviceUnavailable)?,
            None => host
                .default_output_device()
                .ok_or(VoiceError::DeviceUnavailable)?,
        };

        let config: StreamConfig = device
            .default_output_config()
            .map_err(map_cpal_stream_err)?
            .into();
        let out_channels = config.channels as usize;
        let out_rate = config.sample_rate;
        let playback_samples = if out_rate != sample_rate && !samples.is_empty() {
            let input_len = samples.len();
            let input_data = vec![samples];
            let adapter = SequentialSliceOfVecs::new(&input_data, 1, input_len)
                .map_err(|_| VoiceError::Internal)?;
            let chunk_size = 1024usize.min(input_len.max(64));
            let mut resampler = Fft::<f32>::new(
                sample_rate as usize,
                out_rate as usize,
                chunk_size,
                1,
                FixedSync::Input,
            )
            .map_err(|_| VoiceError::Internal)?;
            let output = resampler
                .process_all(&adapter, input_len, None)
                .map_err(|_| VoiceError::Internal)?;
            let mut out = Vec::with_capacity(output.frames());
            for frame in 0..output.frames() {
                out.push(output.read_sample(0, frame).unwrap_or(0.0));
            }
            out
        } else {
            samples
        };
        let active = Arc::new(AtomicBool::new(true));
        let active_cb = Arc::clone(&active);
        let mut cursor = 0usize;

        let stream = device
            .build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    if !active_cb.load(Ordering::Acquire) {
                        data.fill(0.0);
                        return;
                    }
                    for frame in data.chunks_mut(out_channels) {
                        let s = playback_samples.get(cursor).copied().unwrap_or(0.0);
                        frame.fill(s);
                        if cursor < playback_samples.len() {
                            cursor += 1;
                        }
                    }
                    if cursor >= playback_samples.len() {
                        active_cb.store(false, Ordering::Release);
                    }
                },
                |_err| {},
                None,
            )
            .map_err(map_cpal_stream_err)?;

        stream.play().map_err(map_cpal_stream_err)?;
        Ok(Box::new(CpalPlaybackHandle {
            _stream: stream,
            active,
        }))
    }

    fn start_streaming_playback(
        &self,
        device_id: Option<&str>,
    ) -> Result<Box<dyn StreamingAudioSink>, VoiceError> {
        let host = cpal::default_host();
        let device = match device_id {
            Some(wanted) => host
                .output_devices()
                .map_err(map_cpal_stream_err)?
                .enumerate()
                .find(|(idx, d)| device_id_str(d, *idx, "out") == wanted)
                .map(|(_, d)| d)
                .ok_or(VoiceError::DeviceUnavailable)?,
            None => host
                .default_output_device()
                .ok_or(VoiceError::DeviceUnavailable)?,
        };

        let config: StreamConfig = device
            .default_output_config()
            .map_err(map_cpal_stream_err)?
            .into();
        let out_channels = config.channels as usize;
        let out_rate = config.sample_rate;
        let active = Arc::new(AtomicBool::new(true));
        let active_cb = Arc::clone(&active);
        let (tx, rx): (SyncSender<Vec<f32>>, _) = mpsc::sync_channel(PLAYBACK_QUEUE_CAPACITY);
        let mut current: Vec<f32> = Vec::new();
        let mut cursor = 0usize;

        let stream = device
            .build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    if !active_cb.load(Ordering::Acquire) {
                        data.fill(0.0);
                        return;
                    }
                    for frame in data.chunks_mut(out_channels) {
                        while cursor >= current.len() {
                            match rx.try_recv() {
                                Ok(next) => {
                                    current = next;
                                    cursor = 0;
                                }
                                Err(_) => break,
                            }
                        }
                        let s = current.get(cursor).copied().unwrap_or(0.0);
                        frame.fill(s);
                        if cursor < current.len() {
                            cursor += 1;
                        }
                    }
                },
                |_err| {},
                None,
            )
            .map_err(map_cpal_stream_err)?;

        stream.play().map_err(map_cpal_stream_err)?;
        Ok(Box::new(CpalStreamingSink {
            _stream: stream,
            active,
            out_rate,
            tx,
        }))
    }
}

struct CpalStreamingSink {
    _stream: Stream,
    active: Arc<AtomicBool>,
    out_rate: u32,
    tx: SyncSender<Vec<f32>>,
}

// SAFETY: Stream is dropped only on stop().
unsafe impl Send for CpalStreamingSink {}

impl StreamingAudioSink for CpalStreamingSink {
    fn push_pcm(&self, samples: Vec<f32>, sample_rate: u32) -> Result<(), VoiceError> {
        if !self.active.load(Ordering::Acquire) {
            return Err(VoiceError::Cancelled);
        }
        if samples.is_empty() {
            return Ok(());
        }
        let resampled = if self.out_rate != sample_rate {
            let input_len = samples.len();
            let input_data = vec![samples];
            let adapter = SequentialSliceOfVecs::new(&input_data, 1, input_len)
                .map_err(|_| VoiceError::Internal)?;
            let chunk_size = 1024usize.min(input_len.max(64));
            let mut resampler = Fft::<f32>::new(
                sample_rate as usize,
                self.out_rate as usize,
                chunk_size,
                1,
                FixedSync::Input,
            )
            .map_err(|_| VoiceError::Internal)?;
            let output = resampler
                .process_all(&adapter, input_len, None)
                .map_err(|_| VoiceError::Internal)?;
            let mut out = Vec::with_capacity(output.frames());
            for frame in 0..output.frames() {
                out.push(output.read_sample(0, frame).unwrap_or(0.0));
            }
            out
        } else {
            samples
        };
        self.tx.send(resampled).map_err(|_| VoiceError::Cancelled)
    }

    fn stop(self: Box<Self>) {
        self.active.store(false, Ordering::Release);
        drop(self.tx);
        drop(self._stream);
    }
}
