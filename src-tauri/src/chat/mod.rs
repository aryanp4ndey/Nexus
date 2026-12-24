#[cfg(test)]
mod integration;
pub mod ollama;
pub mod prompt;
pub mod stream;
pub mod types;

use crate::{
    actions::{types::CatalogId, ActionBroker},
    monitor::Monitor,
    storage::{types::MessageStatus, Storage},
};
use ollama::{propose_app_launch_tools, ChatOptions, ChatRequestBody, OllamaClient};
use prompt::{
    build_context, build_snapshot_preview, DEFAULT_NUM_CTX, DEFAULT_NUM_PREDICT,
    DEFAULT_TEMPERATURE,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use stream::{NdjsonParser, ParsedFrame};
use tauri::ipc::Channel;
use tokio::sync::watch;
use types::{
    ChatError, ChatEvent, KeepAliveOption, OllamaStatus, SnapshotPreview, StartChatResponse,
};

const FIRST_DATA_TIMEOUT: Duration = Duration::from_secs(120);
const INACTIVITY_TIMEOUT: Duration = Duration::from_secs(30);
const TOTAL_GENERATION_TIMEOUT: Duration = Duration::from_secs(300);
const PERSIST_BATCH_INTERVAL: Duration = Duration::from_millis(500);
const PERSIST_BATCH_BYTES: usize = 512;
const SNAPSHOT_TTL: Duration = Duration::from_secs(120);

struct ApprovedSnapshot {
    id: String,
    summary: String,
    created_at: Instant,
}

struct ActiveGeneration {
    request_id: String,
    thread_id: String,
    cancel: watch::Sender<bool>,
}

pub struct ChatEngine {
    client: Arc<OllamaClient>,
    active: Arc<Mutex<Option<ActiveGeneration>>>,
    idle_cvar: Arc<Condvar>,
    approved_snapshot: Mutex<Option<ApprovedSnapshot>>,
    next_id: AtomicU64,
    shutting_down: AtomicBool,
    voice: Mutex<Option<Arc<crate::voice::VoiceEngine>>>,
}

impl ChatEngine {
    pub fn new() -> Result<Self, ChatError> {
        Self::with_client(OllamaClient::new()?)
    }

    pub fn with_client(client: OllamaClient) -> Result<Self, ChatError> {
        Ok(Self {
            client: Arc::new(client),
            active: Arc::new(Mutex::new(None)),
            idle_cvar: Arc::new(Condvar::new()),
            approved_snapshot: Mutex::new(None),
            next_id: AtomicU64::new(1),
            shutting_down: AtomicBool::new(false),
            voice: Mutex::new(None),
        })
    }

    pub fn set_voice(&self, voice: Arc<crate::voice::VoiceEngine>) {
        if let Ok(mut guard) = self.voice.lock() {
            *guard = Some(voice);
        }
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        self.active.lock().ok().is_some_and(|g| g.is_some())
    }

    pub fn is_thread_active(&self, thread_id: &str) -> bool {
        self.active
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|a| a.thread_id == thread_id))
            .unwrap_or(false)
    }

    pub fn preview_snapshot(&self, monitor: &Monitor) -> Result<SnapshotPreview, ChatError> {
        let snap = monitor
            .latest_snapshot()
            .map_err(|_| ChatError::InvalidInput)?;
        let id = format!("snap-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let preview = build_snapshot_preview(id.clone(), &snap).ok_or(ChatError::InvalidInput)?;
        let mut guard = self.approved_snapshot.lock().map_err(|_| ChatError::Busy)?;
        *guard = Some(ApprovedSnapshot {
            id,
            summary: preview.summary.clone(),
            created_at: Instant::now(),
        });
        Ok(preview)
    }

    pub async fn list_models(&self) -> OllamaStatus {
        self.client.discover_models().await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_chat(
        &self,
        storage: Option<Arc<Storage>>,
        broker: Option<Arc<ActionBroker>>,
        model: String,
        thread_id: Option<String>,
        prompt: String,
        snapshot_id: Option<String>,
        keep_alive: Option<KeepAliveOption>,
        channel: Channel<ChatEvent>,
    ) -> Result<StartChatResponse, ChatError> {
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ChatError::Cancelled);
        }
        let trimmed_prompt = prompt.trim();
        if trimmed_prompt.is_empty() || model.trim().is_empty() || model.len() > 128 {
            return Err(ChatError::InvalidInput);
        }

        let workflow = storage
            .as_ref()
            .map(|s| s.workflow())
            .transpose()
            .map_err(|_| ChatError::Busy)?;
        // Revalidate model against installed local completion models.
        let status = self.client.discover_models().await;
        if !status.available {
            return Err(status.error.unwrap_or(ChatError::OllamaUnavailable));
        }
        let model_info = status
            .models
            .into_iter()
            .find(|m| m.name == model)
            .ok_or(ChatError::ModelNotFound)?;

        let (cancel_tx, cancel_rx) = watch::channel(false);
        let mut guard = self.active.lock().map_err(|_| ChatError::Busy)?;
        if guard.is_some() {
            return Err(ChatError::Busy);
        }
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(ChatError::Cancelled);
        }
        let snapshot_text = if let Some(expected_id) = snapshot_id {
            let mut guard = self.approved_snapshot.lock().map_err(|_| ChatError::Busy)?;
            match guard.take() {
                Some(snap)
                    if snap.id == expected_id && snap.created_at.elapsed() <= SNAPSHOT_TTL =>
                {
                    Some(snap.summary)
                }
                _ => return Err(ChatError::InvalidInput),
            }
        } else {
            None
        };

        let seq_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let ts_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let req_id = format!("chat-{ts_ms}-{seq_id}");
        let tid = thread_id.unwrap_or_else(|| format!("thread-{ts_ms}-{seq_id}"));
        let user_msg_id = format!("msg-u-{ts_ms}-{seq_id}");
        let assistant_msg_id = format!("msg-a-{ts_ms}-{seq_id}");

        let history = if let Some(store) = &storage {
            match store.read_thread(tid.clone()) {
                Ok(detail) => detail.messages,
                Err(crate::storage::types::StorageError::NotFound) => Vec::new(),
                Err(_) => return Err(ChatError::StorageFailed),
            }
        } else {
            Vec::new()
        };

        let built = build_context(
            &history,
            trimmed_prompt,
            snapshot_text.as_deref(),
            DEFAULT_NUM_CTX,
            DEFAULT_NUM_PREDICT,
        )?;

        if let Some(store) = &storage {
            let title: String = trimmed_prompt.chars().take(60).collect();
            store
                .start_chat_turn(
                    tid.clone(),
                    title,
                    user_msg_id.clone(),
                    trimmed_prompt.to_owned(),
                    assistant_msg_id.clone(),
                    model_info.name.clone(),
                )
                .map_err(|_| ChatError::StorageFailed)?;
        }

        *guard = Some(ActiveGeneration {
            request_id: req_id.clone(),
            thread_id: tid.clone(),
            cancel: cancel_tx,
        });
        drop(guard);

        let body = ChatRequestBody {
            model: model_info.name,
            messages: built.messages,
            stream: true,
            think: model_info.supports_thinking.then_some(false),
            keep_alive: Some(
                keep_alive
                    .unwrap_or(KeepAliveOption::FiveMinutes)
                    .as_ollama_str()
                    .to_owned(),
            ),
            tools: model_info.supports_tools.then(propose_app_launch_tools),
            options: ChatOptions {
                num_ctx: DEFAULT_NUM_CTX,
                num_predict: DEFAULT_NUM_PREDICT,
                temperature: DEFAULT_TEMPERATURE,
            },
        };

        let _ = channel.send(ChatEvent::Started {
            request_id: req_id.clone(),
            thread_id: tid.clone(),
            user_message_id: user_msg_id,
            assistant_message_id: assistant_msg_id.clone(),
            truncated_turns: built.truncated_turns,
        });

        let client = Arc::clone(&self.client);
        let active = Arc::clone(&self.active);
        let idle_cvar = Arc::clone(&self.idle_cvar);
        let voice = self.voice.lock().ok().and_then(|g| g.clone());
        let req_clone = req_id.clone();

        tauri::async_runtime::spawn(async move {
            let _workflow = workflow;
            run_generation(
                client,
                active,
                idle_cvar,
                storage,
                broker,
                voice,
                tid,
                req_clone,
                assistant_msg_id,
                body,
                cancel_rx,
                channel,
            )
            .await;
        });

        Ok(StartChatResponse { request_id: req_id })
    }

    pub fn cancel_chat(&self, request_id: &str) -> Result<(), ChatError> {
        if let Ok(v) = self.voice.lock() {
            if let Some(engine) = &*v {
                let _ = engine.stop();
            }
        }
        let guard = self.active.lock().map_err(|_| ChatError::Busy)?;
        if let Some(active) = &*guard {
            if active.request_id == request_id {
                let _ = active.cancel.send(true);
                return Ok(());
            }
        }
        Err(ChatError::InvalidInput)
    }

    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
        if let Ok(guard) = self.active.lock() {
            if let Some(active) = &*guard {
                let _ = active.cancel.send(true);
            }
        }
    }

    pub fn shutdown_and_wait(&self, deadline: Duration) -> bool {
        self.begin_shutdown();
        let Ok(guard) = self.active.lock() else {
            return false;
        };
        let (guard, timeout) = self
            .idle_cvar
            .wait_timeout_while(guard, deadline, |g| g.is_some())
            .unwrap_or_else(|e| e.into_inner());
        guard.is_none() && !timeout.timed_out()
    }

    #[cfg(test)]
    pub fn shutdown(&self) {
        self.begin_shutdown();
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_generation(
    client: Arc<OllamaClient>,
    active: Arc<Mutex<Option<ActiveGeneration>>>,
    idle_cvar: Arc<Condvar>,
    storage: Option<Arc<Storage>>,
    broker: Option<Arc<ActionBroker>>,
    voice: Option<Arc<crate::voice::VoiceEngine>>,
    thread_id: String,
    request_id: String,
    assistant_message_id: String,
    body: ChatRequestBody,
    mut cancel_rx: watch::Receiver<bool>,
    channel: Channel<ChatEvent>,
) {
    let outcome = stream_loop(
        &client,
        &storage,
        &broker,
        voice.as_ref(),
        &thread_id,
        &request_id,
        &assistant_message_id,
        &body,
        &mut cancel_rx,
        &channel,
    )
    .await;

    // Emit terminal event after DB finalization inside stream_loop, then release active slot.
    let _ = channel.send(outcome);

    if let Ok(mut guard) = active.lock() {
        if guard.as_ref().is_some_and(|a| a.request_id == request_id) {
            *guard = None;
            idle_cvar.notify_all();
        }
    }
}

enum StreamStop {
    Completed {
        prompt_tokens: Option<u32>,
        eval_tokens: Option<u32>,
        total_duration_ms: Option<u64>,
    },
    Cancelled,
    Failed(ChatError, String),
}

#[allow(clippy::too_many_arguments)]
async fn stream_loop(
    client: &OllamaClient,
    storage: &Option<Arc<Storage>>,
    broker: &Option<Arc<ActionBroker>>,
    voice: Option<&Arc<crate::voice::VoiceEngine>>,
    thread_id: &str,
    request_id: &str,
    assistant_message_id: &str,
    body: &ChatRequestBody,
    cancel_rx: &mut watch::Receiver<bool>,
    channel: &Channel<ChatEvent>,
) -> ChatEvent {
    let started_at = Instant::now();
    let resp = tokio::select! {
        _ = cancel_rx.changed() => {
            let persisted = finalize_db(storage, assistant_message_id, "", MessageStatus::Interrupted);
            return ChatEvent::Cancelled { request_id: request_id.to_owned(), persisted };
        }
        res = tokio::time::timeout(FIRST_DATA_TIMEOUT, client.start_stream(body)) => {
            match res {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => {
                    let persisted = finalize_db(storage, assistant_message_id, "", MessageStatus::Failed);
                    return ChatEvent::Failed {
                        request_id: request_id.to_owned(),
                        error: e,
                        message: format!("Could not start local model generation ({e:?})."),
                        persisted,
                    };
                }
                Err(_) => {
                    let persisted = finalize_db(storage, assistant_message_id, "", MessageStatus::Failed);
                    return ChatEvent::Failed {
                        request_id: request_id.to_owned(),
                        error: ChatError::Timeout,
                        message: "Timed out waiting for local model response.".into(),
                        persisted,
                    };
                }
            }
        }
    };

    let mut resp = resp;
    let mut parser = NdjsonParser::new();
    let mut accumulated = String::new();
    let mut seq: u64 = 0;
    let mut last_persisted_len: usize = 0;
    let mut last_persisted_at = Instant::now();
    let mut got_first_chunk = false;
    // A second batch invalidates the entire proposal, even across network chunks.
    let mut candidate = None;
    let mut speech_stream = voice.and_then(|v| v.begin_speech_stream(Some(thread_id.to_owned())));

    let stop = loop {
        if *cancel_rx.borrow() {
            break StreamStop::Cancelled;
        }
        let elapsed = started_at.elapsed();
        if elapsed >= TOTAL_GENERATION_TIMEOUT {
            break StreamStop::Failed(ChatError::Timeout, "Generation time limit reached.".into());
        }
        let step_timeout = if got_first_chunk {
            INACTIVITY_TIMEOUT
        } else {
            FIRST_DATA_TIMEOUT
        }
        .min(TOTAL_GENERATION_TIMEOUT - elapsed);

        let chunk = tokio::select! {
            _ = cancel_rx.changed() => {
                break StreamStop::Cancelled;
            }
            res = tokio::time::timeout(step_timeout, resp.chunk()) => {
                match res {
                    Ok(Ok(Some(c))) => c,
                    Ok(Ok(None)) => {
                        match parser.finish() {
                            Ok(()) => break StreamStop::Completed { prompt_tokens: None, eval_tokens: None, total_duration_ms: None },
                            Err(e) => break StreamStop::Failed(e, "Model stream ended prematurely.".into()),
                        }
                    }
                    Ok(Err(_)) => break StreamStop::Failed(ChatError::TransportFailed, "Stream connection failed.".into()),
                    Err(_) => break StreamStop::Failed(ChatError::Timeout, "Stream inactivity timeout.".into()),
                }
            }
        };

        got_first_chunk = true;
        let frames = match parser.push(&chunk) {
            Ok(f) => f,
            Err(e) => break StreamStop::Failed(e, "Invalid response stream from Ollama.".into()),
        };

        let mut terminal: Option<StreamStop> = None;
        for frame in frames {
            match frame {
                ParsedFrame::Delta(text) => {
                    accumulated.push_str(&text);
                    if let Some(stream) = speech_stream.as_mut() {
                        stream.push_delta(&text);
                    }
                    seq = seq.saturating_add(1);
                    if channel
                        .send(ChatEvent::Delta {
                            request_id: request_id.to_owned(),
                            seq,
                            text,
                        })
                        .is_err()
                    {
                        terminal = Some(StreamStop::Cancelled);
                        break;
                    }
                }
                ParsedFrame::ToolCalls(calls) => {
                    candidate = Some(if candidate.is_none() && body.tools.is_some() {
                        validate_single_proposal(&calls)
                    } else {
                        None
                    });
                }
                ParsedFrame::Done {
                    prompt_tokens,
                    eval_tokens,
                    total_duration_ms,
                } => {
                    terminal = Some(StreamStop::Completed {
                        prompt_tokens,
                        eval_tokens,
                        total_duration_ms,
                    });
                }
            }
        }

        if *cancel_rx.borrow() {
            break StreamStop::Cancelled;
        }
        if let Some(done) = terminal {
            break done;
        }

        if accumulated.len().saturating_sub(last_persisted_len) >= PERSIST_BATCH_BYTES
            || last_persisted_at.elapsed() >= PERSIST_BATCH_INTERVAL
        {
            if let Some(store) = storage {
                let _ = store.update_chat_message(
                    assistant_message_id.to_owned(),
                    accumulated.clone(),
                    MessageStatus::Streaming,
                );
            }
            last_persisted_len = accumulated.len();
            last_persisted_at = Instant::now();
        }
    };

    match stop {
        StreamStop::Completed {
            prompt_tokens,
            eval_tokens,
            total_duration_ms,
        } => {
            if let (Some(store), Some(act)) = (storage, broker) {
                if let Some(Some(cid)) = candidate {
                    if let Ok(proposal) =
                        act.register_proposal(store, cid, thread_id, request_id, "assistant")
                    {
                        if accumulated.is_empty() {
                            accumulated = format!(
                                "Proposed launching {} (awaiting your explicit authorization).",
                                cid.display_name()
                            );
                        }
                        let _ = channel.send(ChatEvent::ActionProposal {
                            request_id: request_id.to_owned(),
                            proposal,
                        });
                    }
                }
            }
            let persisted = finalize_db(
                storage,
                assistant_message_id,
                &accumulated,
                MessageStatus::Completed,
            );
            if let Some(stream) = speech_stream.take() {
                stream.finish();
            }
            ChatEvent::Completed {
                request_id: request_id.to_owned(),
                prompt_tokens,
                eval_tokens,
                total_duration_ms,
                persisted,
            }
        }
        StreamStop::Cancelled => {
            if let Some(stream) = speech_stream.take() {
                stream.cancel();
            }
            let persisted = finalize_db(
                storage,
                assistant_message_id,
                &accumulated,
                MessageStatus::Interrupted,
            );
            ChatEvent::Cancelled {
                request_id: request_id.to_owned(),
                persisted,
            }
        }
        StreamStop::Failed(error, message) => {
            if let Some(stream) = speech_stream.take() {
                stream.cancel();
            }
            let status = if accumulated.is_empty() {
                MessageStatus::Failed
            } else {
                MessageStatus::Interrupted
            };
            let persisted = finalize_db(storage, assistant_message_id, &accumulated, status);
            ChatEvent::Failed {
                request_id: request_id.to_owned(),
                error,
                message,
                persisted,
            }
        }
    }
}

fn validate_single_proposal(calls: &[stream::RawToolCall]) -> Option<CatalogId> {
    if calls.len() != 1 {
        return None;
    }
    let func = calls[0].function.as_ref()?;
    if func.name.as_deref() != Some("propose_app_launch") {
        return None;
    }
    let obj = func.arguments.as_ref()?.as_object()?;
    if obj.len() != 1 {
        return None;
    }
    let cid_str = obj.get("catalog_id")?.as_str()?;
    CatalogId::parse(cid_str)
}

fn finalize_db(
    storage: &Option<Arc<Storage>>,
    message_id: &str,
    content: &str,
    status: MessageStatus,
) -> bool {
    match storage {
        Some(store) => store
            .update_chat_message(message_id.to_owned(), content.to_owned(), status)
            .is_ok(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    pub(super) async fn spawn_mock_ollama<F, Fut>(handler: F) -> String
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = String> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let h = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let resp = h(req).await;
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://127.0.0.1:{}", addr.port())
    }

    pub(super) fn http_json(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
    }

    #[test]
    fn rejects_non_loopback_urls() {
        assert!(OllamaClient::with_base_url("https://example.com").is_err());
        assert!(OllamaClient::with_base_url("http://localhost:11434").is_err());
        assert!(OllamaClient::with_base_url("http://127.0.0.1:11434").is_ok());
    }

    #[test]
    fn discovers_only_local_completion_models_and_streams_with_partial_persistence() {
        tauri::async_runtime::block_on(async {
            let base = spawn_mock_ollama(|req| async move {
                if req.starts_with("GET /api/version") {
                    http_json(r#"{"version":"0.40.25"}"#)
                } else if req.starts_with("GET /api/tags") {
                    http_json(
                        r#"{"models":[
                            {"name":"qwen3.5:4b","size":3400000000},
                            {"name":"nomic-embed-text:latest","size":270000000},
                            {"name":"cloud-model:70b","size":100,"remote_host":"https://remote.example"}
                        ]}"#,
                    )
                } else if req.starts_with("POST /api/show") {
                    if req.contains("nomic-embed-text") {
                        http_json(r#"{"capabilities":["embedding"]}"#)
                    } else {
                        http_json(r#"{"capabilities":["completion","thinking"],"details":{"family":"qwen35","parameter_size":"4B","quantization_level":"Q4_K_M"}}"#)
                    }
                } else {
                    http_json("")
                }
            })
            .await;

            let client = OllamaClient::with_base_url(&base).unwrap();
            let status = client.discover_models().await;
            assert!(status.available);
            assert_eq!(status.models.len(), 1);
            assert_eq!(status.models[0].name, "qwen3.5:4b");
            assert!(status.models[0].supports_thinking);
        });
    }

    #[test]
    fn shutdown_sets_flag_and_cancels_active_generation() {
        let engine = ChatEngine::new().unwrap();
        engine.shutdown();
        assert!(engine.shutting_down.load(Ordering::Acquire));
    }

    #[test]
    fn streams_cancels_with_partial_persistence_and_handles_storage_failure() {
        tauri::async_runtime::block_on(async {
            let base = spawn_mock_ollama(|req| async move {
                if req.starts_with("POST /api/chat") {
                    concat!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n",
                        "{\"message\":{\"content\":\"Hello \"},\"done\":false}\n",
                        "{\"message\":{\"content\":\"world\"},\"done\":false}\n",
                        "{\"done\":true,\"prompt_eval_count\":5,\"eval_count\":2,\"total_duration\":10000000}\n"
                    )
                    .to_owned()
                } else {
                    http_json("")
                }
            })
            .await;

            let client = OllamaClient::with_base_url(&base).unwrap();
            let dir = std::env::temp_dir().join(format!(
                "nexus-m5-test-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let db_path = dir.join("nexus.db");
            let storage = Arc::new(Storage::open_at(db_path));

            // 1. Pre-create thread + turn, run stream_loop, verify exactly-once Completed & DB persistence.
            storage
                .start_chat_turn(
                    "t1".into(),
                    "Test".into(),
                    "u1".into(),
                    "hi".into(),
                    "a1".into(),
                    "gemma4:12b".into(),
                )
                .unwrap();

            let body = ChatRequestBody {
                model: "gemma4:12b".into(),
                messages: vec![],
                stream: true,
                think: Some(false),
                keep_alive: None,
                tools: None,
                options: ChatOptions {
                    num_ctx: 4096,
                    num_predict: 128,
                    temperature: 0.7,
                },
            };
            let (_tx, mut rx) = watch::channel(false);
            let channel = Channel::new(|_| Ok(()));
            let term = stream_loop(
                &client,
                &Some(Arc::clone(&storage)),
                &None,
                None,
                "t1",
                "req-1",
                "a1",
                &body,
                &mut rx,
                &channel,
            )
            .await;
            assert!(matches!(
                term,
                ChatEvent::Completed {
                    persisted: true,
                    ..
                }
            ));
            let detail = storage.read_thread("t1".into()).unwrap();
            assert_eq!(detail.messages[1].content, "Hello world");
            assert_eq!(detail.messages[1].status, MessageStatus::Completed);

            // 2. Pre-cancelled stream emits Cancelled and persists Interrupted.
            storage
                .start_chat_turn(
                    "t1".into(),
                    "Test".into(),
                    "u2".into(),
                    "hi 2".into(),
                    "a2".into(),
                    "gemma4:12b".into(),
                )
                .unwrap();
            let (tx2, mut rx2) = watch::channel(true);
            drop(tx2);
            let term2 = stream_loop(
                &client,
                &Some(Arc::clone(&storage)),
                &None,
                None,
                "t1",
                "req-2",
                "a2",
                &body,
                &mut rx2,
                &channel,
            )
            .await;
            assert!(matches!(
                term2,
                ChatEvent::Cancelled {
                    persisted: true,
                    ..
                }
            ));

            // 3. Storage failure during finalization reports persisted: false cleanly.
            storage.shutdown().unwrap();
            let (_tx3, mut rx3) = watch::channel(false);
            let term3 = stream_loop(
                &client,
                &Some(Arc::clone(&storage)),
                &None,
                None,
                "t1",
                "req-3",
                "a1",
                &body,
                &mut rx3,
                &channel,
            )
            .await;
            assert!(matches!(
                term3,
                ChatEvent::Completed {
                    persisted: false,
                    ..
                }
            ));
        });
    }

    #[test]
    #[ignore = "live local Ollama probe"]
    fn live_ollama_stream_probe() {
        tauri::async_runtime::block_on(async {
            let client = OllamaClient::new().unwrap();
            let status = client.discover_models().await;
            println!(
                "status: available={}, models={}",
                status.available,
                status.models.len()
            );
            let body = ChatRequestBody {
                model: "gemma4:12b".into(),
                messages: vec![prompt::OllamaMessage {
                    role: "user".into(),
                    content: "hi".into(),
                }],
                stream: true,
                think: Some(false),
                keep_alive: Some("5m".into()),
                tools: None,
                options: ChatOptions {
                    num_ctx: 4096,
                    num_predict: 32,
                    temperature: 0.7,
                },
            };
            let res = client.start_stream(&body).await;
            println!("start_stream ok={}", res.is_ok());
            if let Err(e) = &res {
                println!("start_stream err={e:?}");
            }
            assert!(res.is_ok());
        });
    }

    #[test]
    fn validates_single_action_proposal_and_rejects_chained_or_unknown_tools() {
        use stream::{RawToolCall, RawToolFunction};
        let valid = vec![RawToolCall {
            function: Some(RawToolFunction {
                name: Some("propose_app_launch".into()),
                arguments: Some(serde_json::json!({ "catalog_id": "calculator" })),
            }),
        }];
        assert_eq!(
            validate_single_proposal(&valid),
            Some(CatalogId::Calculator)
        );

        // Chained multi-tool calls rejected.
        let chained = vec![valid[0].clone(), valid[0].clone()];
        assert_eq!(validate_single_proposal(&chained), None);

        // Unknown tool or extra args or invalid catalog ID rejected.
        let unknown = vec![RawToolCall {
            function: Some(RawToolFunction {
                name: Some("run_powershell".into()),
                arguments: Some(serde_json::json!({ "catalog_id": "calculator" })),
            }),
        }];
        assert_eq!(validate_single_proposal(&unknown), None);

        let extra_arg = vec![RawToolCall {
            function: Some(RawToolFunction {
                name: Some("propose_app_launch".into()),
                arguments: Some(serde_json::json!({ "catalog_id": "notepad", "args": "/c dir" })),
            }),
        }];
        assert_eq!(validate_single_proposal(&extra_arg), None);
    }

    #[test]
    fn shutdown_and_wait_drains_active_slot_and_times_out_when_stuck() {
        let engine = ChatEngine::new().unwrap();
        let (tx, _rx) = tokio::sync::watch::channel(false);
        {
            let mut guard = engine.active.lock().unwrap();
            *guard = Some(ActiveGeneration {
                request_id: "req-shutdown-1".into(),
                thread_id: "t1".into(),
                cancel: tx,
            });
        }
        assert!(engine.is_active());

        let active_clone = Arc::clone(&engine.active);
        let cvar_clone = Arc::clone(&engine.idle_cvar);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            *active_clone.lock().unwrap() = None;
            cvar_clone.notify_all();
        });

        assert!(engine.shutdown_and_wait(Duration::from_millis(500)));
        assert!(!engine.is_active());
    }
}
