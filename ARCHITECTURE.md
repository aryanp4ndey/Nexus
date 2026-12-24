# NEXUS architecture

**Approved MVP design · Windows 11 x64 · 2026-12-23**

## Phase II P1 · Voice subsystem (`src-tauri/src/voice/`)

- **Decoupled audio & off-callback resampling**: `voice/audio.rs` wraps CPAL/WASAPI device enumeration, explicit push-to-talk capture, and playback behind `AudioBackend`. Real-time WASAPI callbacks perform only a non-blocking `try_send` into a bounded `sync_channel(64)`; a dedicated `nexus-voice-capture` worker thread runs Rubato `16 kHz` mono resampling and `VadEngine` framing. Audio streams open only during active recording or playback and release immediately when idle.
- **Bounded buffers, session isolation & privacy**: Capture buffers are hard-capped (`30 s` at 16 kHz = `480,000` `f32` samples, ~1.83 MiB) in memory; raw microphone audio is never written to SQLite or disk. `voice/stt.rs` implements `WhisperCudaStt` (in-process `whisper.dll` `b5907` CUDA 12.4 via `libloading` `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` from `%LOCALAPPDATA%\dev.nexus.workspace\runtimes\whisper-cuda\Release\`, lazy persistent `whisper_context`, `abort_callback` cancellation, zero temp WAV files; note in-process native FFI faults can terminate the host) behind `SttEngine`, plus bilingual Hinglish `initial_prompt` and `detect_script` (`latin`, `devanagari`, `mixed`) without forcing transliteration, bound to monotonic `session_id` + `cancel_flag` + `thread_id`.
- **Incremental speech synthesis, shared ORT & half-duplex (`voice/g2p.rs`, `voice/tts.rs`, `voice/mod.rs`)**: `ChatEngine` streams visible `ParsedFrame::Delta` text into `SpeechStreamHandle` (`StreamingSpeechBuffer` strips fenced code blocks even when split across chunks, strips URLs/Markdown, and emits bounded clauses to a `sync_channel(16)` worker). `EspeakPhonemizer` (`1.52.0`, GPLv3 private local eval-only) + `normalize_romanized_hindi_for_g2p` feeds CPU `KokoroTtsEngine` (`ort`, `24 kHz`, sharing `shared_ort_env` `OnceLock` with `SileroVad`), pushing PCM to `StreamingAudioSink` (`sync_channel(8)`). Half-duplex guards stop active playback/streaming TTS when recording begins, and `Stop speaking`, thread switching, `cancel_chat`, and `RunEvent::Exit` cancel active synthesis and playback immediately.

## Windows packaging (v0.9.0 and v1.0.0)

The per-user x64 NSIS candidate keeps `dev.nexus.workspace`, schema 1 and both profile paths unchanged. [Installer hooks](src-tauri/windows/installer-hooks.nsh) check the session mutex used by the locked Tauri single-instance plugin before the maintenance page and at install or removal. A present mutex or unexpected access error stops setup. Recheck the mutex name when changing the plugin, its semver feature or the bundle identifier. The probe is a point-in-time check. It cannot prevent a concurrent launch after the check or detect holders in another session. Standard NSIS file-in-use handling still applies.

Setup checks the EdgeUpdate registration for WebView2 and leaves runtime provisioning to the operator. Removal does not require a healthy runtime. The installer grants no new webview permissions. See the [Windows guide](docs/RELEASE-1.0.0.md#installation-and-integrity) for retention and upgrade behavior.

## M8 integration and security changes (v0.8.0)

- The SQLite worker is the sole connection owner for ordinary requests. Admission uses a nonblocking shared workflow guard held across model discovery, generation and persistence, or broker authorization through its final audit attempt. Restore takes exclusive access before enqueueing and returns busy on contention. Closing the worker drops the only sender so already accepted work drains without needing a free queue slot.
- Restore is Rust-only during M8. Neither window has a restore grant. There is no native restore confirmation screen. The worker validates integrity, version and schema on one read transaction, copies the original with SQLite backup, then uses SQLite backup to replace a healthy destination. A backup includes policy and audit history and could roll both back. Keep restore unavailable to webviews until that risk and explicit confirmation are addressed.
- Quit signals cancellation and prompt closure before waiting on chat and broker completion. The nominal waits are 3 seconds for chat, 2 for actions and 3 for storage. Mutex acquisition, OS calls and monitor joins can take longer. Timeouts are reported without user content. On restart incomplete messages become interrupted and unmatched execution attempts become unknown outcomes. Recovery never dispatches an action.
- A prompt lease spans the final audit attempt. Re-enabling Ask requires separate native consent. Policy and audit writes use one transaction. A launch requires a matching target, fresh approval, enabled policy and committed intent. Equal-second Activity records use insertion order. Host logs exclude prompt content. The only durable user data protection is the Windows account boundary. SQLite and backup data remain plaintext.
- Only a completed response with one valid tool call can yield a proposal. The first text delta renders immediately. Later deltas coalesce for 32 ms, and a terminal event clears the buffer and refreshes the durable record. The tests use disposable databases and a recording launcher for failure injection.

## Controlled execution, workspace, AI, persistence, monitoring and palette in v0.7.0

The M1–M7 implementation delivers the complete interactive MVP desktop assistant: `main` workspace window with [ChatWorkspace.tsx](src/features/chat/ChatWorkspace.tsx), dedicated floating `palette` window, single-instance focus recovery, configurable global shortcut, system tray, live system monitoring (`src-tauri/src/monitor/`), SQLite persistence (`src-tauri/src/storage/`), local Ollama AI engine (`src-tauri/src/chat/`), and controlled computer execution (`src-tauri/src/actions/`).

IPC commands (`protocol: 1`) include host status, desktop/palette controls, live metrics streaming, storage operations, local AI commands, and action-broker commands (`list_apps`, `set_app_policy`, `request_launch`, `deny_proposal`). Rust denies unknown request fields and unsupported protocol versions. The Rust suite compares generated ts-rs declarations with [bindings.ts](src/shared/ipc/bindings.ts) and verifies capability isolation between `main` ([desktop.json](src-tauri/capabilities/desktop.json)) and `palette` ([palette.json](src-tauri/capabilities/palette.json)).

### Controlled execution subsystem (`src-tauri/src/actions/`)

- **Catalog & trusted resolution**: [catalog.rs](src-tauri/src/actions/catalog.rs) restricts targets to `notepad` and `calculator`, resolving exclusively via `GetSystemDirectoryW`, rejecting reparse points (`FILE_ATTRIBUTE_REPARSE_POINT`), canonicalizing within System32, and revalidating immediately before dispatch.
- **Untrusted AI proposals**: [chat/mod.rs](src-tauri/src/chat/mod.rs) enables Ollama `propose_app_launch` tool calling only when `supports_tools` is true, validates a single `catalog_id` in `["notepad", "calculator"]` with no extra arguments, rejects chained multi-tool calls, and never executes Markdown or text.
- **Broker, Win32 confirmation & fail-closed audit**: [actions/mod.rs](src-tauri/src/actions/mod.rs) and [confirm.rs](src-tauri/src/actions/confirm.rs) generate CSPRNG opaque IDs (`BCryptGenRandom`), enforce a 30-second monotonic TTL, single global pending prompt, and 2-second rate limit, and show a Rust-owned Win32 confirmation dialog (`Allow once` / `Deny`, 30 s `SetTimer`, owner visibility check). Pre-dispatch `executing` audit intent is committed to SQLite before `WindowsLauncher` spawns the process; post-dispatch audit failures block further launches (`AuditUncertain`); and startup `reconcile_incomplete_executions` idempotently marks leftover `executing` records as `unknown_outcome` without replay.

### Assistant workspace (`src/features/chat/`)

- **Lifecycle & state ownership**: [useChat.ts](src/features/chat/useChat.ts) lives in [App.tsx](src/app/App.tsx) so navigating to Settings/Activity/Inspector or switching threads does not cancel active generation. Events arriving before `start_chat` returns `requestId` are buffered, stale `requestId`s are ignored, and `delete_thread` is blocked at both UI and Rust (`StorageError::Busy`) while a thread is generating.
- **Safe Markdown & snapshot consistency**: [MarkdownContent.tsx](src/features/chat/MarkdownContent.tsx) renders untrusted model output via `react-markdown` + `remark-gfm` + `prism-react-renderer` with no raw HTML, no `dangerouslySetInnerHTML`, blocked `<img>` tags, inert links, and copyable code blocks. [preview_snapshot](src-tauri/src/ipc/mod.rs) freezes a server-held `snapshotId` so the previewed sanitized snapshot matches the exact payload submitted to `start_chat`.
- **Model residency**: `keep_alive` defaults to `5m` (`Unload`, `1m`, `5m`, `15m`), validated at the Rust boundary via `KeepAliveOption`. `gemma4:12b` is recommended when installed, while preserving explicit user selection.

### Local AI engine (`src-tauri/src/chat/`)

- **Loopback isolation & model discovery**: [ollama.rs](src-tauri/src/chat/ollama.rs) uses a reusable `reqwest::Client` (`no_proxy()`, `redirect::Policy::none()`, `3s` connect timeout) pinned strictly to `http://127.0.0.1:11434`. `/api/show` inspects capabilities and rejects embedding-only or cloud/remote-backed (`remote_host`/`remote_model`) models.
- **Multilingual prompt & context budget**: [prompt.rs](src-tauri/src/chat/prompt.rs) defines `SYSTEM_PROMPT_V1` (NEXUS identity, English, Devanagari Hindi, Romanized Hinglish, mid-conversation switching, technical term/code preservation) and conservative multilingual token budgeting (`num_ctx: 4096`, `num_predict: 1024`, `temperature: 0.7`), dropping oldest complete turns first and treating optional sanitized system snapshots as untrusted observational data.
- **Streaming, cancellation & persistence**: [stream.rs](src-tauri/src/chat/stream.rs) parses byte-oriented NDJSON across split multi-byte UTF-8 and arbitrary chunks with bounded frame (`64 KiB`), total response (`2 MiB`), and output (`64,000` chars) limits while ignoring `thinking` and separating tool calls from visible text. [mod.rs](src-tauri/src/chat/mod.rs) enforces a single active generation, returns `requestId` immediately, emits one terminal event (`Completed`, `Cancelled`, or `Failed`), batches SQLite updates (~500 ms / 512 B) without holding transactions open during inference, and cancels on `RunEvent::Exit`.

The `palette` capability grants only `allow-palette-action`. The `main` capability grants workspace/window, monitoring, and storage commands, deliberately excluding `window.title()` and `allow-palette-action`. Shortcut preferences remain in `<app_config_dir>/palette-shortcut.txt` as pre-database startup configuration so global hotkey registration does not depend on SQLite initialization. Note that [desktop.rs](src-tauri/src/desktop.rs) calls `app.manage(menu)` by `Menu<Wry>` type; future native menus should use distinct newtype structs.

### Storage subsystem (`src-tauri/src/storage/`)

- **Worker & concurrency**: Dedicated `nexus-storage` OS thread owning the sole `rusqlite::Connection` (`bundled` + `backup`), fed by a bounded `sync_channel` (`64` capacity) and invoked via `spawn_blocking` so UI and async runtime threads never block. Shutdown stops new requests, drains accepted writes within a bounded 3-second `Condvar` deadline, checkpoints WAL (`TRUNCATE`), and closes the connection.
- **Durability & schema**: `<app_local_data_dir>/nexus.db` with `foreign_keys = ON`, `journal_mode = WAL`, `synchronous = FULL`, `busy_timeout = 3000`, `PRAGMA quick_check(1)` on open, and transactional versioned migrations ([0001_init.sql](src-tauri/migrations/0001_init.sql)) for `threads`, `messages`, `preferences`, `app_policy`, and `audit_events`. Newer unsupported schemas are rejected without destructive reset; corrupted databases enter degraded mode without overwriting the original file.
- **Backup, privacy & retention**: Online backups use `rusqlite::backup::Backup` into `<app_local_data_dir>/backups/`; restoration validates integrity and schema compatibility, quiesces the worker, preserves a `.pre-restore.bak` recovery copy, and replaces `nexus.db`. SQLite data and backups are unencrypted at rest, ordinary deletion does not guarantee forensic erasure, and `audit_events` are application-level append-only records kept separate from chat threads.

### Monitoring subsystem (`src-tauri/src/monitor/`)

- **Separation of concerns**: [sampler.rs](src-tauri/src/monitor/sampler.rs) (pure counter arithmetic over `Clock` and `HardwareSource` traits), [sysinfo_adapter.rs](src-tauri/src/monitor/sysinfo_adapter.rs) (CPU, memory, fixed storage, non-loopback network), [nvml_adapter.rs](src-tauri/src/monitor/nvml_adapter.rs) (optional NVIDIA NVML loaded exclusively from `%SystemRoot%\System32\nvml.dll` via `LOAD_LIBRARY_SEARCH_SYSTEM32`), and [mod.rs](src-tauri/src/monitor/mod.rs) (dedicated `nexus-monitor` worker, 60-sample `VecDeque`, subscription ID ownership, and internal `Monitor::latest_snapshot()` API for future M5–M6 / post-MVP consumers).
- **GPU scope**: M3 supports NVIDIA GPUs via NVML and explicitly distinguishes `unsupported_hardware` (AMD/Intel-only systems), `driver_unavailable`, and `temporarily_unavailable`. Broader cross-vendor GPU monitoring (AMD/Intel) is deferred to post-MVP.

The native navigation handler permits the root document and index.html at the exact development or release origin for the current build. Production uses `https://tauri.localhost` with packaged assets and a CSP limited to local resources and IPC. Development also allows Vite's local hot reload. Subsequent sections describe the target architecture.

One standard-user Tauri 2 desktop application owns the interface and native functions. A separately managed Ollama service supplies inference. A single Rust crate keeps critical decisions close together and allows testing the core without a running window. Everything here is design intent until verified in [progress](PROGRESS.md).

## Runtime and trust boundaries

```mermaid
flowchart TD
    U[User] --> W[Bundled React UI in WebView2]
    W -->|Typed requests| I[Rust IPC validation]
    I --> M[Monitor worker]
    I --> C[Chat coordinator]
    I --> A[Action broker]
    I --> H[History and settings]
    M -->|Read counters| P[Windows APIs and optional NVIDIA NVML]
    M -->|Latest sample| W
    C -->|Fixed loopback HTTP| O[Local Ollama]
    C -->|Scoped response channel| W
    H --> S[SQLite worker]
    C --> S
    A -->|Policy and audit| S
    A --> D[Native confirmation]
    U -->|Approve once or deny| D
    D -->|Decision| A
    A -->|Validated fixed target| L[Windows launcher]
```

The webview can request a proposal. Only the Rust broker can authorize and launch. The chat coordinator has no dependency on the launcher. Windows, the installed local inference service and the signed-in OS account are trusted dependencies. A malicious local administrator or a compromised Ollama binary is outside the MVP threat model.

## Decisions

| Choice | Benefit | Cost and mitigation |
| --- | --- | --- |
| Tauri 2, Rust MSVC and WebView2 | Reuse Windows rendering and keep native access in Rust | Runtime differences and IPC complexity require real Windows testing |
| React, strict TypeScript, Vite, Tailwind and Motion | Fast UI iteration with shared tokens and controlled transitions | Avoid a second state framework initially. Profile rerenders during token streams |
| One crate and two isolated windows (`main` and `palette`) | Shared Rust state and lifecycle with strict capability isolation (`palette` has `allow-palette-action` only) | Positioning, DPI clamping and Win32 foreground focus restoration need real Windows shortcut tests |
| Direct Rust HTTP adapter to Ollama | No hosted key, Python runtime or duplicated model manager | The user installs Ollama. Treat version mismatch, missing models and slow starts as normal states |
| Bundled SQLite with rusqlite | Transactional history, policy and audit in one local file | Synchronous queries need an isolated worker. Bundled SQLite updates ship with app releases |
| Windows counters and optional NVML | Real data on the assessed hardware without a monitoring service | Vendor-specific GPU coverage. Report unsupported adapters honestly |
| Rust-owned fixed launch catalog | Small, reviewable privilege surface | New targets require a reviewed release. No free-form shell in v0.1 |
| Per-user x64 NSIS setup | One artifact and one installation path to validate | Defer MSI, auto-update and additional architectures |

No backend server, cloud account, vector database, scheduler or background Python process is needed for this scope.

## Interface and interaction

Use a resizable workspace window (`main`) and a dedicated floating palette window (`palette`). Start visible, single-instance. A second start focuses the first window. Register a configurable global shortcut from Rust, initially Ctrl+Alt+Space (stored in `palette-shortcut.txt` until M4 evaluates migration). Show collisions and offer rebinding. Provide a tray Open and Quit when hiding the window. Keep normal taskbar access until a recovery path exists.

- **Palette** starts around 640 logical pixels wide, clamped to the active work area. Search ranks exact, prefix and substring matches deterministically. Arrow keys move selection, Enter opens a result and Escape backs out. Asking AI is a distinct choice. Text never implicitly launches an app.
- **Workspace** uses a narrow thread list, a readable central conversation and a collapsible system inspector. At narrow widths open one secondary pane at a time. Keep the composer and Stop control reachable during long responses.
- **Visual hierarchy** uses neutral graphite surfaces, fine separators, Segoe UI Variable with system fallback, tabular numbers and one cool accent for focus and selection. Use labels and symbols alongside state colors. Prefer aligned rows and shared timelines over repeated tiles. Show sample age, units and model status.
- **Accessibility** requires visible keyboard focus, meaningful control names, high contrast, 200% scaling and reduced motion. Limit transitions to 120–180 ms for focus and pane changes. Announce generation state changes without reading every token aloud. Restore the previous selection after dialogs.

## Host lifecycle and contract

Initialize storage and migrations, then register shortcuts and start optional providers independently. Render useful offline controls immediately. A failed database opens a degraded system view with recovery guidance. Disable persisted chat and sensitive actions until storage recovers. Never replace an unreadable database silently.

Declare all custom commands via the build manifest and explicitly allow each required command for the local main webview. By default registered application commands can otherwise be broadly available. [Tauri capabilities](https://v2.tauri.app/security/capabilities/)

Use packaged content only in release builds. Restrict CSP to required local assets and Tauri IPC, deny remote navigation and scripts, and keep development origins out of release capabilities. Grant no general shell, SQL, filesystem, HTTP or opener permissions to the webview. Render untrusted text as escaped text. Do not fetch remote images or execute model markup.

Define Serde request and response types in Rust, derive TypeScript bindings with a small generator such as ts-rs and fail CI on drift. Validate ranges, request sizes, catalog IDs, origin and current state at runtime. Serialize timestamps as UTC strings and opaque IDs as strings. Expose safe error codes with retry guidance, never raw OS responses or prompt contents.

| IPC group, proposed v1 | Contract |
| --- | --- |
| `get_status`, `set_shortcut`, `set_window_mode` | Read provider states, change a validated chord or switch compact and expanded layouts |
| `subscribe_metrics`, `unsubscribe_metrics` | One stream per subscriber, timestamped samples with per-field status |
| `list_models`, `start_chat`, `cancel_chat` | Rust-selected catalog ID, thread, input and optional snapshot reference. Return request-scoped sequence numbers, content deltas and one terminal state |
| `list_threads`, `read_thread`, `delete_thread` | Bounded pages and a confirmed deletion by ID |
| `list_apps`, `request_launch`, `set_app_policy`, `list_activity` | Catalog IDs only. Policy is disabled or ask every time. No command accepts an approval boolean |

Use [Tauri channels](https://v2.tauri.app/develop/calling-frontend/) for streams. Drop superseded metric samples, batch chat deltas without losing text and bound queues. On disconnect, cancel streams and discard late messages by request ID. Hiding pauses sampling. Explicit Quit unregisters hotkeys, cancels active work, finalizes incomplete records and closes storage. NEXUS never terminates the user's Ollama service.

## Monitoring and chat

### Sampling

Use a long-lived Rust sampler, initially sysinfo for CPU, memory, disks and network. Resolve the optional NVIDIA library via a trusted system path. Query device utilization and used/total VRAM independently through [NVML](https://docs.nvidia.com/deploy/nvml-api/latest/index.html). Never spawn a command per sample.

Sample CPU, GPU, RAM and network every second while visible. Refresh fixed volume capacity every 30 seconds. Keep at most 60 live samples per series in memory. Compute per-interface receive and transmit bytes per second using monotonic elapsed time. Label the active adapter, skip loopback, reset baselines after sleep, counter rollback or interface change. Show warming up until the second counter reading. Mark stale after three missed intervals. Missing data is distinct from a measured zero.

### Local inference

1. Query version, tags and model details through a Rust HTTP client pinned to `http://127.0.0.1:11434`. Disable proxies and redirects. Offer only installed local completion models, reject remote references and unknown model kinds, and revalidate selection before sending. Never pull models automatically. Loopback alone cannot prove server isolation. See [local-only configuration](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features).
2. The user selects a thread and sends text. A separate **Attach system snapshot** action previews numeric values, units and observation time. Freeze the approved sample for this turn. Exclude paths, adapter names, usernames, process lists and prior snapshots. Keep the attachment ephemeral. Explain that saved replies may repeat values.
3. Save the user message and pending response transactionally. Use only the current thread's recent completed turns, a bounded context and reserved output space. Start with 4096 context on the assessed model. Drop oldest full turns first, disclose truncation and reject oversized input with guidance. No cross-thread retrieval.
4. Permit one active generation. Parse [Ollama chat](https://docs.ollama.com/api/chat) as bounded [NDJSON](https://docs.ollama.com/api/streaming) across arbitrary byte boundaries. Stream visible content only. Ignore thinking fields. Validate tool proposals separately from text. Never delegate execution to the model. Show waiting before first content, then streaming. Start with a 3-second connect limit, 120 seconds to first data, 30 seconds of inactivity and a 5-minute total cap. Tune against recorded workloads.
5. Stop closes the request and suppresses late deltas. Separate cancellation, transport failure, malformed data, premature EOF and successful completion. Persist final or partial text with explicit state. Never auto-retry a generation. Recovery marks abandoned pending responses interrupted.

The model may continue computing briefly after a client disconnect. Test cancellation at the interface and service separately.

## Permissions and execution

The initial catalog contains Notepad and Calculator if the corresponding system targets resolve. A successful spawn means Windows accepted process creation. It does not prove the target stayed open. Opening an installed app can restore previous content. Name the target explicitly before launch.

1. Accept only a user-selected catalog ID. Allow one pending request globally and rate-limit repeat prompts. Resolve a fixed absolute target under the OS-provided system directory. Refuse unexpected paths, missing files or disabled IDs. Use no PATH search, arguments, user-controlled working directories, elevation or shell interpolation.
2. Allocate an opaque host request ID. Record the request or policy rejection. Display a native dialog owned by Rust with target name, resolved path, action and origin. Deny by default on close, timeout after 30 seconds or window loss. No reusable grants.
3. Bind a native approval to this request, target and originating window. Consume once under a lock. Revalidate expiry, policy and target immediately before dispatch. Serialize policy changes with dispatch. Never hold a database transaction open during a user prompt.
4. Commit an audit event authorizing the attempt before process creation. If that write fails, do nothing and show the storage error. Launch directly once. Record accepted or failed with a sanitized code. Denials, expirations and rejections are visible in Activity when storage is writable.
5. Process creation cannot be atomic with SQLite. After a crash or failed result write, a committed attempt without a result has **unknown outcome**. Warn the user, block further launches on storage faults and never replay automatically.

Disabling a target takes effect immediately for pending launches. Re-enabling requires native confirmation and restores ask-every-time behavior only. Protect deletion of local history with confirmation as well. Prompt text must be host-generated from trusted values.

## Persistence and privacy

Keep a single SQLite file in the current user's app-local data directory. One bounded worker owns the connection and serializes writes. Enable and verify [foreign keys](https://www.sqlite.org/foreignkeys.html), use parameterized queries, a bounded busy timeout and ordered transactional migrations. Test fresh creation, upgrade and rollback on failure. Refuse newer unsupported schemas. No automatic reset.

| Relation | Key data and rules |
| --- | --- |
| `threads` | ID, title, created and last updated UTC. Index recent threads |
| `messages` | ID, thread FK with cascade, per-thread sequence, role, text, model, status, timestamp. Unique thread and sequence |
| `app_policy` | Catalog ID, disabled or ask, updated UTC. Unknown IDs denied |
| `audit_events` | Event ID, request ID, time, source, action, catalog ID, stage and safe result code. Index request and time |
| `preferences` | Validated keys for window settings, shortcut and selected model. No credentials |

Store conversations until the user deletes them. Label local storage clearly on first use. Deletion removes rows logically and does not assure forensic erasure. Keep audit records separate from chat and append-only via application APIs. Record no raw prompts, model output, full paths, screenshots or access tokens in audit or diagnostic logs. Review retention before public distribution.

SQLite is plaintext within the user's OS profile. The audit trail helps reconstruct actions but cannot resist a user who edits the database directly. Stronger at-rest protection, audit export and tamper resistance need separate designs. No usage telemetry, remote fonts, automatic crash uploads or silent network fallback.

## Failure containment and post-MVP identity

| Condition | Behavior |
| --- | --- |
| Ollama unavailable, empty catalog or invalid response | Explain which check failed. Offer retry while system, history and palette stay available |
| GPU unavailable or counters fail | Report the affected field as unavailable, keep other samples live |
| Shortcut conflict | Preserve the prior binding if possible. Keep tray or taskbar access and offer rebinding |
| Storage locked, full or incompatible | Report the failing operation. Preserve data, stop write-dependent work and never bypass approval logging |
| Untrusted text suggests an action | Display inert text only. Any action starts through the independent catalog |

Beyond the ten-day MVP, NEXUS's long-term identity as a JARVIS-inspired personal desktop AI assistant commits to the capabilities formalized in [ROADMAP.md](ROADMAP.md#committed-post-mvp-product-requirements) (multilingual Hindi/English/Hinglish code-switching, real-time bidirectional voice with wake-word and interruption, permissioned live screen awareness, context-aware computer control, persistent memory, and proactive user-approved automation), all built on local-first processing, privacy controls, and auditability. None of these extensions inherits permission through chat.
