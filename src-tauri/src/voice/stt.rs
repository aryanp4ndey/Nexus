use super::types::{TranscriptScript, VoiceError};
use libloading::os::windows::{Library as WinLibrary, Symbol as WinSymbol};
use std::ffi::{c_char, c_float, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SttOutput {
    pub text: String,
    pub detected_language: String,
    pub script: TranscriptScript,
    pub backend: String,
}

pub trait SttEngine: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn is_available(&self) -> bool;
    fn transcribe(&self, audio_16k: &[f32], cancel: &AtomicBool) -> Result<SttOutput, VoiceError>;
}

/// Distinguishes transcript script (`latin`, `devanagari`, `mixed`) without forcing transliteration.
pub fn detect_script(text: &str) -> TranscriptScript {
    let mut has_latin = false;
    let mut has_devanagari = false;
    for ch in text.chars() {
        if ('\u{0900}'..='\u{097F}').contains(&ch) {
            has_devanagari = true;
        } else if ch.is_ascii_alphabetic() {
            has_latin = true;
        }
        if has_latin && has_devanagari {
            return TranscriptScript::Mixed;
        }
    }
    if has_devanagari {
        TranscriptScript::Devanagari
    } else {
        TranscriptScript::Latin
    }
}

pub struct UnavailableSttEngine {
    reason: &'static str,
}

impl UnavailableSttEngine {
    pub fn new(reason: &'static str) -> Self {
        Self { reason }
    }
}

impl SttEngine for UnavailableSttEngine {
    fn backend_name(&self) -> &'static str {
        self.reason
    }

    fn is_available(&self) -> bool {
        false
    }

    fn transcribe(
        &self,
        _audio_16k: &[f32],
        _cancel: &AtomicBool,
    ) -> Result<SttOutput, VoiceError> {
        let _ = self.backend_name();
        Err(VoiceError::ModelUnavailable)
    }
}

// --- Official ggml-org/whisper.cpp b5907 C ABI ---

#[repr(C)]
#[allow(dead_code)]
#[derive(Copy, Clone)]
enum WhisperSamplingStrategy {
    Greedy = 0,
    BeamSearch = 1,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WhisperAheads {
    n_heads: usize,
    heads: *const c_void,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WhisperContextParams {
    use_gpu: bool,
    flash_attn: bool,
    gpu_device: c_int,
    dtw_token_timestamps: bool,
    dtw_aheads_preset: c_int,
    dtw_n_top: c_int,
    dtw_aheads: WhisperAheads,
    dtw_mem_size: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WhisperGreedyParams {
    best_of: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WhisperBeamSearchParams {
    beam_size: c_int,
    patience: c_float,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WhisperVadParams {
    threshold: c_float,
    min_speech_duration_ms: c_int,
    min_silence_duration_ms: c_int,
    max_speech_duration_s: c_float,
    speech_pad_ms: c_int,
    samples_overlap: c_float,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WhisperFullParams {
    strategy: WhisperSamplingStrategy,
    n_threads: c_int,
    n_max_text_ctx: c_int,
    offset_ms: c_int,
    duration_ms: c_int,
    translate: bool,
    no_context: bool,
    no_timestamps: bool,
    single_segment: bool,
    print_special: bool,
    print_progress: bool,
    print_realtime: bool,
    print_timestamps: bool,
    token_timestamps: bool,
    thold_pt: c_float,
    thold_ptsum: c_float,
    max_len: c_int,
    split_on_word: bool,
    max_tokens: c_int,
    debug_mode: bool,
    audio_ctx: c_int,
    tdrz_enable: bool,
    suppress_regex: *const c_char,
    initial_prompt: *const c_char,
    carry_initial_prompt: bool,
    prompt_tokens: *const i32,
    prompt_n_tokens: c_int,
    language: *const c_char,
    detect_language: bool,
    suppress_blank: bool,
    suppress_nst: bool,
    temperature: c_float,
    max_initial_ts: c_float,
    length_penalty: c_float,
    temperature_inc: c_float,
    entropy_thold: c_float,
    logprob_thold: c_float,
    no_speech_thold: c_float,
    greedy: WhisperGreedyParams,
    beam_search: WhisperBeamSearchParams,
    new_segment_callback: *const c_void,
    new_segment_callback_user_data: *mut c_void,
    progress_callback: *const c_void,
    progress_callback_user_data: *mut c_void,
    encoder_begin_callback: *const c_void,
    encoder_begin_callback_user_data: *mut c_void,
    abort_callback: Option<unsafe extern "C" fn(*mut c_void) -> bool>,
    abort_callback_user_data: *mut c_void,
    logits_filter_callback: *const c_void,
    logits_filter_callback_user_data: *mut c_void,
    grammar_rules: *const c_void,
    n_grammar_rules: usize,
    i_start_rule: usize,
    grammar_penalty: c_float,
    vad: bool,
    vad_model_path: *const c_char,
    vad_params: WhisperVadParams,
}

unsafe extern "C" fn abort_on_cancel(user_data: *mut c_void) -> bool {
    if user_data.is_null() {
        return false;
    }
    let cancel = &*(user_data as *const AtomicBool);
    cancel.load(Ordering::Acquire)
}

#[cfg(test)]
pub(super) unsafe fn test_abort_callback(user_data: *mut c_void) -> bool {
    abort_on_cancel(user_data)
}

struct LoadedWhisper {
    _deps: Vec<WinLibrary>,
    lib: WinLibrary,
    ctx: *mut c_void,
}

// SAFETY: `LoadedWhisper` is only accessed while holding `WhisperCudaStt.loaded` Mutex.
unsafe impl Send for LoadedWhisper {}

impl Drop for LoadedWhisper {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe {
                if let Ok(free_fn) = self
                    .lib
                    .get::<unsafe extern "C" fn(*mut c_void)>(b"whisper_free\0")
                {
                    free_fn(self.ctx);
                }
            }
            self.ctx = std::ptr::null_mut();
        }
    }
}

/// Persistent in-process GPU STT adapter using official `ggml-org/whisper.cpp` `b5907` CUDA 12.4 DLLs.
pub struct WhisperCudaStt {
    dll_path: PathBuf,
    model_path: PathBuf,
    loaded: Mutex<Option<LoadedWhisper>>,
}

impl WhisperCudaStt {
    pub fn discover_default() -> Option<Self> {
        let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("dev.nexus.workspace");
        let dll_path = root
            .join("runtimes")
            .join("whisper-cuda")
            .join("Release")
            .join("whisper.dll");
        let model_path = root
            .join("models")
            .join("whisper")
            .join("ggml-large-v3-turbo-q5_0.bin");
        Some(Self::new(dll_path, model_path))
    }

    pub fn new(dll_path: PathBuf, model_path: PathBuf) -> Self {
        Self {
            dll_path,
            model_path,
            loaded: Mutex::new(None),
        }
    }

    fn has_cuda_runtime_files(&self) -> bool {
        let Some(dir) = self.dll_path.parent() else {
            return false;
        };
        self.dll_path.is_file()
            && dir.join("ggml-cuda.dll").is_file()
            && dir.join("cudart64_12.dll").is_file()
            && self.model_path.is_file()
    }

    fn ensure_loaded<'a>(
        &self,
        guard: &'a mut Option<LoadedWhisper>,
    ) -> Result<&'a mut LoadedWhisper, VoiceError> {
        if guard.is_none() {
            if !self.has_cuda_runtime_files() {
                return Err(VoiceError::ModelUnavailable);
            }
            let dir = self.dll_path.parent().ok_or(VoiceError::ModelUnavailable)?;
            // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR (0x100) | LOAD_LIBRARY_SEARCH_SYSTEM32 (0x800)
            const FLAGS: u32 = 0x0000_0900;
            let mut deps = Vec::new();
            for name in ["ggml-base.dll", "ggml.dll", "ggml-cuda.dll"] {
                let dep = unsafe { WinLibrary::load_with_flags(dir.join(name), FLAGS) }
                    .map_err(|_| VoiceError::ModelUnavailable)?;
                deps.push(dep);
            }
            if let Ok(load_all_from) = unsafe {
                deps[1].get::<unsafe extern "C" fn(*const c_char)>(
                    b"ggml_backend_load_all_from_path\0",
                )
            } {
                if let Some(dir_str) = dir.to_str() {
                    if let Ok(c_dir) = CString::new(dir_str) {
                        unsafe { load_all_from(c_dir.as_ptr()) };
                    }
                }
            }
            let lib = unsafe { WinLibrary::load_with_flags(&self.dll_path, FLAGS) }
                .map_err(|_| VoiceError::ModelUnavailable)?;

            let default_cparams: WinSymbol<unsafe extern "C" fn() -> WhisperContextParams> =
                unsafe { lib.get(b"whisper_context_default_params\0") }
                    .map_err(|_| VoiceError::Internal)?;
            let init_fn: WinSymbol<
                unsafe extern "C" fn(*const c_char, WhisperContextParams) -> *mut c_void,
            > = unsafe { lib.get(b"whisper_init_from_file_with_params\0") }
                .map_err(|_| VoiceError::Internal)?;

            let mut cparams = unsafe { default_cparams() };
            cparams.use_gpu = true;
            cparams.flash_attn = true;
            cparams.gpu_device = 0;

            let model_str = self.model_path.to_str().ok_or(VoiceError::InvalidInput)?;
            let c_model = CString::new(model_str).map_err(|_| VoiceError::InvalidInput)?;
            let ctx = unsafe { init_fn(c_model.as_ptr(), cparams) };
            if ctx.is_null() {
                return Err(VoiceError::ModelUnavailable);
            }
            *guard = Some(LoadedWhisper {
                _deps: deps,
                lib,
                ctx,
            });
        }
        Ok(guard.as_mut().expect("loaded whisper context"))
    }

    pub fn unload(&self) {
        if let Ok(mut guard) = self.loaded.lock() {
            *guard = None;
        }
    }
}

impl Drop for WhisperCudaStt {
    fn drop(&mut self) {
        self.unload();
    }
}

impl SttEngine for WhisperCudaStt {
    fn backend_name(&self) -> &'static str {
        "whisper_cpp_b5907_cuda12_inproc"
    }

    fn is_available(&self) -> bool {
        self.has_cuda_runtime_files()
    }

    fn transcribe(&self, audio_16k: &[f32], cancel: &AtomicBool) -> Result<SttOutput, VoiceError> {
        if audio_16k.is_empty() {
            return Err(VoiceError::InvalidInput);
        }
        if cancel.load(Ordering::Acquire) {
            return Err(VoiceError::Cancelled);
        }
        let mut guard = self.loaded.lock().map_err(|_| VoiceError::Busy)?;
        let loaded = self.ensure_loaded(&mut guard)?;

        let default_wparams: WinSymbol<
            unsafe extern "C" fn(WhisperSamplingStrategy) -> WhisperFullParams,
        > = unsafe { loaded.lib.get(b"whisper_full_default_params\0") }
            .map_err(|_| VoiceError::Internal)?;
        let full_fn: WinSymbol<
            unsafe extern "C" fn(*mut c_void, WhisperFullParams, *const f32, c_int) -> c_int,
        > = unsafe { loaded.lib.get(b"whisper_full\0") }.map_err(|_| VoiceError::Internal)?;
        let n_seg_fn: WinSymbol<unsafe extern "C" fn(*mut c_void) -> c_int> =
            unsafe { loaded.lib.get(b"whisper_full_n_segments\0") }
                .map_err(|_| VoiceError::Internal)?;
        let seg_text_fn: WinSymbol<unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char> =
            unsafe { loaded.lib.get(b"whisper_full_get_segment_text\0") }
                .map_err(|_| VoiceError::Internal)?;
        let lang_id_fn: WinSymbol<unsafe extern "C" fn(*mut c_void) -> c_int> =
            unsafe { loaded.lib.get(b"whisper_full_lang_id\0") }
                .map_err(|_| VoiceError::Internal)?;
        let lang_str_fn: WinSymbol<unsafe extern "C" fn(c_int) -> *const c_char> =
            unsafe { loaded.lib.get(b"whisper_lang_str\0") }.map_err(|_| VoiceError::Internal)?;

        let c_prompt = CString::new("NEXUS, Calculator kholo, Notepad, हिंदी और English.").ok();
        let mut wparams = unsafe { default_wparams(WhisperSamplingStrategy::Greedy) };
        wparams.n_threads = 4;
        wparams.translate = false;
        wparams.no_context = true;
        wparams.no_timestamps = true;
        wparams.print_special = false;
        wparams.print_progress = false;
        wparams.print_realtime = false;
        wparams.print_timestamps = false;
        wparams.suppress_blank = true;
        wparams.initial_prompt = c_prompt.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());
        wparams.language = std::ptr::null();
        wparams.detect_language = false;
        wparams.abort_callback = Some(abort_on_cancel);
        wparams.abort_callback_user_data = (cancel as *const AtomicBool) as *mut c_void;

        let n_samples = i32::try_from(audio_16k.len()).map_err(|_| VoiceError::RecordingTooLong)?;
        let rc = unsafe { full_fn(loaded.ctx, wparams, audio_16k.as_ptr(), n_samples) };
        if cancel.load(Ordering::Acquire) {
            return Err(VoiceError::Cancelled);
        }
        if rc != 0 {
            return Err(VoiceError::Internal);
        }

        let n_segments = unsafe { n_seg_fn(loaded.ctx) };
        let mut text = String::new();
        for i in 0..n_segments {
            let ptr = unsafe { seg_text_fn(loaded.ctx, i) };
            if !ptr.is_null() {
                let seg = unsafe { CStr::from_ptr(ptr) }.to_string_lossy();
                text.push_str(seg.as_ref());
            }
        }
        let text = text.trim().to_string();
        let lang_id = unsafe { lang_id_fn(loaded.ctx) };
        let detected_language = if lang_id >= 0 {
            let lptr = unsafe { lang_str_fn(lang_id) };
            if lptr.is_null() {
                "unknown".into()
            } else {
                unsafe { CStr::from_ptr(lptr) }
                    .to_string_lossy()
                    .into_owned()
            }
        } else {
            "unknown".into()
        };

        Ok(SttOutput {
            script: detect_script(&text),
            text,
            detected_language,
            backend: self.backend_name().into(),
        })
    }
}
