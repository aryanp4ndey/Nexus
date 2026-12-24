use super::types::VoiceError;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechSegment {
    pub text: String,
    pub lang_code: &'static str,
}

pub trait Phonemizer: Send + Sync {
    #[allow(dead_code)]
    fn backend_name(&self) -> &'static str;
    fn is_available(&self) -> bool;
    fn phonemize(&self, text: &str, lang_code: &str) -> Result<String, VoiceError>;
}

/// User-local eSpeak NG 1.52.0 phonemizer (GPLv3 evaluation runtime, isolated from synthesis).
pub struct EspeakPhonemizer {
    exe_path: PathBuf,
    data_dir: PathBuf,
}

impl EspeakPhonemizer {
    pub fn discover_default() -> Option<Self> {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("dev.nexus.workspace")
            .join("runtimes")
            .join("espeak-ng")
            .join("eSpeak NG");
        let exe_path = base.join("espeak-ng.exe");
        let data_dir = base.join("espeak-ng-data");
        Some(Self { exe_path, data_dir })
    }

    pub fn new(exe_path: PathBuf, data_dir: PathBuf) -> Self {
        Self { exe_path, data_dir }
    }
}

impl Phonemizer for EspeakPhonemizer {
    fn backend_name(&self) -> &'static str {
        "espeak_ng_1_52_0_gplv3_eval"
    }

    fn is_available(&self) -> bool {
        self.exe_path.is_file() && self.data_dir.is_dir()
    }

    fn phonemize(&self, text: &str, lang_code: &str) -> Result<String, VoiceError> {
        if !self.is_available() {
            return Err(VoiceError::ModelUnavailable);
        }
        let voice = match lang_code {
            "hi" => "hi",
            "en-us" => "en-us",
            _ => "en-gb",
        };
        let mut child = Command::new(&self.exe_path)
            .arg(format!("--path={}", self.data_dir.display()))
            .arg("--ipa=3")
            .arg("-q")
            .arg("-v")
            .arg(voice)
            .arg("--stdin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|_| VoiceError::Internal)?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let out = child.wait_with_output().map_err(|_| VoiceError::Internal)?;
        if !out.status.success() {
            return Err(VoiceError::Internal);
        }
        let ipa = String::from_utf8_lossy(&out.stdout)
            .replace("(en)", " ")
            .replace("(hi)", " ")
            .replace(['\r', '\n'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Ok(ipa)
    }
}

/// Normalizes Markdown/code/URLs for spoken delivery without altering the displayed message.
pub fn normalize_for_speech(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut in_fence = false;
    let mut fence_lines = 0usize;
    let mut fence_buf = String::new();

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_fence {
                if fence_lines >= 2 || fence_buf.len() > 60 {
                    out.push_str(" Code block omitted. ");
                } else if !fence_buf.trim().is_empty() {
                    out.push(' ');
                    out.push_str(fence_buf.trim());
                    out.push(' ');
                }
                fence_buf.clear();
                fence_lines = 0;
                in_fence = false;
            } else {
                in_fence = true;
            }
            continue;
        }
        if in_fence {
            fence_lines += 1;
            if fence_buf.len() < 120 {
                fence_buf.push_str(trimmed);
                fence_buf.push(' ');
            }
            continue;
        }
        // Strip Markdown headings, list markers, table pipes, and inline backticks.
        let cleaned = trimmed
            .trim_start_matches(['#', '>', '-', '*', '+'])
            .replace(['`', '*', '|', '$'], " ");
        for word in cleaned.split_whitespace() {
            if word.starts_with("http://") || word.starts_with("https://") {
                out.push_str("link ");
            } else {
                out.push_str(word);
                out.push(' ');
            }
        }
        out.push(' ');
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn contains_devanagari(s: &str) -> bool {
    s.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
}

fn looks_romanized_hindi(clause: &str) -> bool {
    const MARKERS: &[&str] = &[
        "kya", "hai", "hain", "karo", "kholo", "batao", "mera", "meri", "aap", "aur", "nahi",
        "haan", "kaise", "kyu", "kyun", "bhai", "yaar", "khol", "chalu", "samjhao", "likho",
        "theek", "accha", "namaste", "kripya", "madad",
    ];
    let mut hits = 0usize;
    for raw in clause.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = raw.to_ascii_lowercase();
        if MARKERS.contains(&lower.as_str()) {
            hits += 1;
            if hits >= 2 {
                return true;
            }
        }
    }
    // Single clear Hindi imperative with English noun, e.g. "Calculator kholo"
    hits == 1
        && clause.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
            matches!(
                w.to_ascii_lowercase().as_str(),
                "kholo" | "batao" | "karo" | "samjhao"
            )
        })
}

/// Maps common Romanized Hindi words to Devanagari so eSpeak `hi` phonemizes them naturally
/// while preserving English technical terms, app names, acronyms, dates, and numbers.
pub fn normalize_romanized_hindi_for_g2p(clause: &str) -> String {
    let mut out = String::with_capacity(clause.len() + 16);
    for token in clause.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim_end();
        let ws = &token[trimmed.len()..];
        let core = trimmed.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let lead_len = trimmed.find(core).unwrap_or(0);
        let lead = &trimmed[..lead_len];
        let trail = &trimmed[lead_len + core.len()..];
        let mapped = match core.to_ascii_lowercase().as_str() {
            "kya" => Some("क्या"),
            "hai" => Some("है"),
            "hain" => Some("हैं"),
            "karo" => Some("करो"),
            "kholo" => Some("खोलो"),
            "khol" => Some("खोल"),
            "batao" => Some("बताओ"),
            "samjhao" => Some("समझाओ"),
            "likho" => Some("लिखो"),
            "chalu" => Some("चालू"),
            "band" => Some("बंद"),
            "mera" => Some("मेरा"),
            "meri" => Some("मेरी"),
            "aap" => Some("आप"),
            "aur" => Some("और"),
            "nahi" | "nahin" => Some("नहीं"),
            "haan" => Some("हाँ"),
            "kaise" => Some("कैसे"),
            "kyu" | "kyun" => Some("क्यों"),
            "bhai" => Some("भाई"),
            "yaar" => Some("यार"),
            "theek" => Some("ठीक"),
            "accha" | "achha" => Some("अच्छा"),
            "namaste" => Some("नमस्ते"),
            "kripya" => Some("कृपया"),
            "madad" => Some("मदद"),
            "kaam" => Some("काम"),
            "abhi" => Some("अभी"),
            "yahan" => Some("यहाँ"),
            "wahan" => Some("वहाँ"),
            "bhi" => Some("भी"),
            "mein" | "main" => Some("मैं"),
            "hum" => Some("हम"),
            "tum" => Some("तुम"),
            "kuch" => Some("कुछ"),
            "sab" => Some("सब"),
            "aaj" => Some("आज"),
            "kal" => Some("कल"),
            "samay" => Some("समय"),
            "ki" => Some("की"),
            "ka" => Some("का"),
            "ke" => Some("के"),
            "ko" => Some("को"),
            "se" => Some("से"),
            "do" => Some("दो"),
            _ => None,
        };
        out.push_str(lead);
        out.push_str(mapped.unwrap_or(core));
        out.push_str(trail);
        out.push_str(ws);
    }
    out
}

/// Incremental sentence/clause accumulator for streaming ChatEngine deltas.
/// Handles Markdown code fences split across chunks without altering displayed messages.
pub struct StreamingSpeechBuffer {
    pending: String,
    in_fence: bool,
    fence_lines: usize,
    fence_chars: usize,
    backtick_run: usize,
}

impl Default for StreamingSpeechBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingSpeechBuffer {
    pub fn new() -> Self {
        Self {
            pending: String::new(),
            in_fence: false,
            fence_lines: 0,
            fence_chars: 0,
            backtick_run: 0,
        }
    }

    pub fn push_delta(&mut self, delta: &str) -> Vec<String> {
        let mut ready = Vec::new();
        for ch in delta.chars() {
            if ch == '`' {
                self.backtick_run += 1;
                if self.backtick_run == 3 {
                    self.backtick_run = 0;
                    if self.in_fence {
                        if self.fence_lines >= 2 || self.fence_chars > 60 {
                            self.pending.push_str(" Code block omitted. ");
                        }
                        self.in_fence = false;
                        self.fence_lines = 0;
                        self.fence_chars = 0;
                    } else {
                        self.in_fence = true;
                        self.fence_lines = 0;
                        self.fence_chars = 0;
                    }
                    continue;
                }
                continue;
            } else if self.backtick_run > 0 {
                self.backtick_run = 0;
            }

            if self.in_fence {
                if ch == '\n' {
                    self.fence_lines += 1;
                } else {
                    self.fence_chars += 1;
                }
                continue;
            }

            self.pending.push(ch);
            let is_sentence_end = matches!(ch, '.' | '!' | '?' | '।' | '\n');
            let is_clause_end = matches!(ch, ',' | ';') && self.pending.len() >= 60;
            if (is_sentence_end && self.pending.trim().len() >= 20) || is_clause_end {
                let norm = normalize_for_speech(&self.pending);
                self.pending.clear();
                if !norm.is_empty() {
                    ready.push(norm);
                }
            }
        }
        ready
    }

    pub fn flush(&mut self) -> Option<String> {
        self.backtick_run = 0;
        if self.in_fence {
            self.in_fence = false;
            if self.fence_lines >= 2 || self.fence_chars > 60 {
                self.pending.push_str(" Code block omitted.");
            }
        }
        let norm = normalize_for_speech(&self.pending);
        self.pending.clear();
        if norm.is_empty() {
            None
        } else {
            Some(norm)
        }
    }
}

/// Splits normalized text into bounded clauses with script/language tags.
pub fn segment_for_speech(text: &str) -> Vec<SpeechSegment> {
    let normalized = normalize_for_speech(text);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut segments = Vec::new();
    let mut current = String::new();
    for ch in normalized.chars() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?' | '।') && current.len() >= 8 {
            let trimmed = current.trim().to_string();
            if !trimmed.is_empty() {
                let lang = if contains_devanagari(&trimmed) || looks_romanized_hindi(&trimmed) {
                    "hi"
                } else {
                    "en-gb"
                };
                segments.push(SpeechSegment {
                    text: trimmed,
                    lang_code: lang,
                });
            }
            current.clear();
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        let lang = if contains_devanagari(&tail) || looks_romanized_hindi(&tail) {
            "hi"
        } else {
            "en-gb"
        };
        segments.push(SpeechSegment {
            text: tail,
            lang_code: lang,
        });
    }
    segments
}
