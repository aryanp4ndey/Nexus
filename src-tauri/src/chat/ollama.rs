use super::{
    prompt::OllamaMessage,
    types::{ChatError, ModelInfo, OllamaStatus},
};
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434";
const MAX_CONTROL_BODY_BYTES: usize = 512 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const CONTROL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct VersionResponse {
    version: String,
}

#[derive(Deserialize)]
struct TagsResponse {
    models: Vec<TagModel>,
}

#[derive(Deserialize)]
struct TagModel {
    name: String,
    size: u64,
    remote_host: Option<String>,
    remote_model: Option<String>,
    details: Option<TagDetails>,
}

#[derive(Deserialize)]
struct TagDetails {
    family: Option<String>,
    parameter_size: Option<String>,
    quantization_level: Option<String>,
}

#[derive(Deserialize)]
struct ShowResponse {
    capabilities: Option<Vec<String>>,
    remote_host: Option<String>,
    remote_model: Option<String>,
    details: Option<TagDetails>,
}

#[derive(Serialize)]
struct ShowRequest<'a> {
    model: &'a str,
}

#[derive(Serialize)]
pub struct ChatRequestBody {
    pub model: String,
    pub messages: Vec<OllamaMessage>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub think: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<serde_json::Value>>,
    pub options: ChatOptions,
}

pub fn propose_app_launch_tools() -> Vec<serde_json::Value> {
    vec![serde_json::json!({
        "type": "function",
        "function": {
            "name": "propose_app_launch",
            "description": "Propose launching an approved Windows application (notepad or calculator) ONLY when the user explicitly asks to open or launch it. Never propose for informational questions, code examples, or quotes.",
            "parameters": {
                "type": "object",
                "required": ["catalog_id"],
                "properties": {
                    "catalog_id": {
                        "type": "string",
                        "enum": ["notepad", "calculator"]
                    }
                }
            }
        }
    })]
}

#[derive(Serialize)]
pub struct ChatOptions {
    pub num_ctx: u32,
    pub num_predict: u32,
    pub temperature: f32,
}

pub struct OllamaClient {
    client: Client,
    base_url: String,
}

impl OllamaClient {
    pub fn new() -> Result<Self, ChatError> {
        Self::with_base_url(OLLAMA_BASE_URL)
    }

    pub fn with_base_url(base_url: &str) -> Result<Self, ChatError> {
        let parsed = reqwest::Url::parse(base_url).map_err(|_| ChatError::InvalidInput)?;
        if parsed.scheme() != "http" || parsed.host_str() != Some("127.0.0.1") {
            return Err(ChatError::InvalidInput);
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|_| ChatError::TransportFailed)?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    async fn read_bounded_json<T: serde::de::DeserializeOwned>(
        resp: reqwest::Response,
    ) -> Result<T, ChatError> {
        if !resp.status().is_success() {
            return Err(ChatError::OllamaUnavailable);
        }
        let mut resp = resp;
        let expires = tokio::time::Instant::now() + CONTROL_TIMEOUT;
        let mut buf = Vec::new();
        while let Some(chunk) = tokio::time::timeout_at(expires, resp.chunk())
            .await
            .map_err(|_| ChatError::Timeout)?
            .map_err(|_| ChatError::OllamaUnavailable)?
        {
            if buf.len().saturating_add(chunk.len()) > MAX_CONTROL_BODY_BYTES {
                return Err(ChatError::MalformedStream);
            }
            buf.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&buf).map_err(|_| ChatError::MalformedStream)
    }

    pub async fn discover_models(&self) -> OllamaStatus {
        let version_resp = match tokio::time::timeout(
            CONTROL_TIMEOUT,
            self.client
                .get(format!("{}/api/version", self.base_url))
                .send(),
        )
        .await
        {
            Ok(Ok(r)) => r,
            Ok(Err(_)) | Err(_) => {
                return OllamaStatus {
                    available: false,
                    version: None,
                    models: Vec::new(),
                    error: Some(ChatError::OllamaUnavailable),
                    detail: Some("Could not connect to local Ollama on 127.0.0.1:11434.".into()),
                }
            }
        };

        let version: VersionResponse = match Self::read_bounded_json(version_resp).await {
            Ok(v) => v,
            Err(e) => {
                return OllamaStatus {
                    available: false,
                    version: None,
                    models: Vec::new(),
                    error: Some(e),
                    detail: Some("Local Ollama returned an invalid version response.".into()),
                }
            }
        };

        let tags_resp = match tokio::time::timeout(
            CONTROL_TIMEOUT,
            self.client
                .get(format!("{}/api/tags", self.base_url))
                .send(),
        )
        .await
        {
            Ok(Ok(r)) => r,
            _ => {
                return OllamaStatus {
                    available: false,
                    version: Some(version.version),
                    models: Vec::new(),
                    error: Some(ChatError::OllamaUnavailable),
                    detail: Some("Failed to list local Ollama models.".into()),
                }
            }
        };

        let tags: TagsResponse = match Self::read_bounded_json(tags_resp).await {
            Ok(t) => t,
            Err(e) => {
                return OllamaStatus {
                    available: false,
                    version: Some(version.version),
                    models: Vec::new(),
                    error: Some(e),
                    detail: Some("Invalid model list from local Ollama.".into()),
                }
            }
        };

        let mut models = Vec::new();
        for tag in tags.models {
            if tag.remote_host.is_some() || tag.remote_model.is_some() {
                continue;
            }
            if let Ok(Some(info)) = self.inspect_model(&tag).await {
                models.push(info);
            }
        }

        OllamaStatus {
            available: true,
            version: Some(version.version),
            models,
            error: None,
            detail: None,
        }
    }

    async fn inspect_model(&self, tag: &TagModel) -> Result<Option<ModelInfo>, ChatError> {
        let resp = tokio::time::timeout(
            CONTROL_TIMEOUT,
            self.client
                .post(format!("{}/api/show", self.base_url))
                .json(&ShowRequest { model: &tag.name })
                .send(),
        )
        .await
        .map_err(|_| ChatError::Timeout)?
        .map_err(|_| ChatError::OllamaUnavailable)?;

        let show: ShowResponse = Self::read_bounded_json(resp).await?;
        if show.remote_host.is_some() || show.remote_model.is_some() {
            return Ok(None);
        }
        let caps = show.capabilities.unwrap_or_default();
        if !caps.iter().any(|c| c == "completion") {
            return Ok(None);
        }
        let supports_thinking = caps.iter().any(|c| c == "thinking");
        let supports_tools = caps.iter().any(|c| c == "tools");
        let details = show.details.as_ref().or(tag.details.as_ref());

        Ok(Some(ModelInfo {
            name: tag.name.clone(),
            size_bytes: tag.size,
            family: details.and_then(|d| d.family.clone()),
            parameter_size: details.and_then(|d| d.parameter_size.clone()),
            quantization: details.and_then(|d| d.quantization_level.clone()),
            supports_thinking,
            supports_tools,
        }))
    }

    pub async fn start_stream(
        &self,
        body: &ChatRequestBody,
    ) -> Result<reqwest::Response, ChatError> {
        let resp = self
            .client
            .post(format!("{}/api/chat", self.base_url))
            .json(body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    ChatError::Timeout
                } else {
                    ChatError::OllamaUnavailable
                }
            })?;

        match resp.status() {
            s if s.is_success() => Ok(resp),
            StatusCode::NOT_FOUND => Err(ChatError::ModelNotFound),
            StatusCode::BAD_REQUEST => Err(ChatError::UnsupportedModel),
            _ => Err(ChatError::TransportFailed),
        }
    }
}
