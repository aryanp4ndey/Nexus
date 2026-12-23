use crate::actions::types::ActionProposal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum KeepAliveOption {
    Unload,
    OneMinute,
    FiveMinutes,
    FifteenMinutes,
}

impl KeepAliveOption {
    pub fn as_ollama_str(self) -> &'static str {
        match self {
            Self::Unload => "0",
            Self::OneMinute => "1m",
            Self::FiveMinutes => "5m",
            Self::FifteenMinutes => "15m",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPreview {
    pub snapshot_id: String,
    pub sampled_at_utc: String,
    pub summary: String,
    pub has_stale_or_unavailable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ChatError {
    UnsupportedProtocol,
    OllamaUnavailable,
    ModelNotFound,
    UnsupportedModel,
    Busy,
    InvalidInput,
    ContextTooLarge,
    Timeout,
    MalformedStream,
    PrematureEof,
    Cancelled,
    StorageFailed,
    TransportFailed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub name: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub size_bytes: u64,
    pub family: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub supports_thinking: bool,
    pub supports_tools: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OllamaStatus {
    pub available: bool,
    pub version: Option<String>,
    pub models: Vec<ModelInfo>,
    pub error: Option<ChatError>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        request_id: String,
        thread_id: String,
        user_message_id: String,
        assistant_message_id: String,
        truncated_turns: u32,
    },
    #[serde(rename_all = "camelCase")]
    Delta {
        request_id: String,
        #[cfg_attr(test, ts(type = "number"))]
        seq: u64,
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    ActionProposal {
        request_id: String,
        proposal: ActionProposal,
    },
    #[serde(rename_all = "camelCase")]
    Completed {
        request_id: String,
        prompt_tokens: Option<u32>,
        eval_tokens: Option<u32>,
        #[cfg_attr(test, ts(type = "number | null"))]
        total_duration_ms: Option<u64>,
        persisted: bool,
    },
    #[serde(rename_all = "camelCase")]
    Cancelled { request_id: String, persisted: bool },
    #[serde(rename_all = "camelCase")]
    Failed {
        request_id: String,
        error: ChatError,
        message: String,
        persisted: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StartChatResponse {
    pub request_id: String,
}
