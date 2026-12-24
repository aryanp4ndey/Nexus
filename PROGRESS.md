# NEXUS progress

**2026-12-24 · Phase II P1 Voice Intelligence conditionally accepted for private local use.** [MVP v1.0.0 evidence](#m10-final-release-verification) · [Release notes and acceptance matrix](docs/RELEASE-1.0.0.md#mvp-acceptance-matrix).

## Phase II · P1 Voice Intelligence (Conditionally accepted · Private local use)

- **Option A cleanup**: Removed `src-tauri/target/debug`, `test-results/m10-final`, and `test-results/m9-rc` (`~32.80 GiB` logical, `28.246 GiB` reclaimed on `D:`); verified `NEXUS_1.0.0_x64-setup.exe` SHA-256 unchanged (`3D627E0E9A5E0E19F95C8F5776FE39EA6A4369C932D635D227E435AAD8A7810C`).
- **Native CPAL/WASAPI & Rubato foundation (`src-tauri/src/voice/audio.rs`)**: Explicit Push-to-Talk capture and streaming playback (`StreamingAudioSink` `sync_channel(8)`) behind `AudioBackend`; real-time callbacks only `try_send` into a bounded `sync_channel(64)` for off-callback `16 kHz` Rubato resampling (`nexus-voice-capture`); `30 s` (`480,000` sample) in-memory cap, zero raw audio persisted, immediate device release on stop.
- **Silero VAD v5 ONNX (`src-tauri/src/voice/vad.rs`)**: `ort = "=2.0.0-rc.15"` executing `silero_vad.onnx` (`16 kHz`, `512`-sample frames + `64`-sample context, `[2, 1, 128]` state reset per session, silence-only rejection); `EnergyVad` preserved for tests/fallback.
- **Whisper CUDA GPU STT (`src-tauri/src/voice/stt.rs`, `WhisperCudaStt`)**: Official `ggml-org/whisper.cpp` `b5907` CUDA 12.4 (`whisper.dll` + `ggml-cuda.dll` loaded via `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` from `%LOCALAPPDATA%\dev.nexus.workspace\runtimes\whisper-cuda\Release\`), persistent lazy `whisper_context` on `ggml-large-v3-turbo-q5_0.bin`, zero temp WAV files, `abort_callback` cancellation, `detect_script`, and bilingual Hinglish `initial_prompt`.
- **Kokoro CPU TTS, incremental delivery & multilingual normalization (`src-tauri/src/voice/g2p.rs`, `tts.rs`, `mod.rs`)**: `ChatEngine` streams visible `ParsedFrame::Delta`s to `SpeechStreamHandle` (`StreamingSpeechBuffer` + `sync_channel(16)` clause queue), stripping Markdown/code fences/URLs and normalizing English, Devanagari Hindi, and Romanized Hinglish (`normalize_for_speech`, `normalize_romanized_hindi_for_g2p`, `segment_for_speech`). `EspeakPhonemizer` (`1.52.0` user-local MSI, **GPLv3 eval-only**) feeds CPU `KokoroTtsEngine` (`model_quantized.onnx` `intra_threads(4)` + `bm_george`/`bm_daniel`/`bm_lewis`/`hm_omega`/`hm_psi`/`af_heart`/`hf_alpha` + `tokenizer.json`). Shared `OnceLock` ONNX Runtime `Environment` (`shared_ort_env`) prevents `SileroVad`/`KokoroTtsEngine` double-init panics.
- **Voice controls & half-duplex protection (`Composer.tsx`, `ChatWorkspace.tsx`, `Views.tsx`)**: Main-window-only voice IPC, Push-to-Talk & Speaking indicators with **Stop speaking** button, Settings controls (Audio devices, Speak assistant responses, Voice identity, Speech rate, Volume, Test output/voice, Stop speaking), and half-duplex cancellation (`start_recording` cancels active playback/streaming TTS; thread switch calls `stopVoice`).
- **Downloaded assets (outside Git in `%LOCALAPPDATA%\dev.nexus.workspace\`)**: `silero_vad.onnx` (`2,204,103` B, MIT), `ggml-large-v3-turbo-q5_0.bin` (`574,041,195` B, MIT), Kokoro `model_quantized.onnx` (`92,361,116` B, Apache-2.0) + `tokenizer.json` + 7 voice embeddings (`522,240` B each), `whisper-bin-win-cuda-12.4.0-x64.zip` (`b5907`), and `espeak-ng` `1.52.0` MSI (GPLv3 eval-only).
- **Measured performance & verification**:
  - Frontend: `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (`8` files, `28` tests), `pnpm build` passed.
  - Rust: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (`58` passed, `0` failed, `7` ignored).
  - Live `RTX 5060 Ti` probes: `WhisperCudaStt` (`CUDA0`, `573.45 MB`) cold **`885–1399 ms`**, warm **`144–172 ms`** (`RTF 0.014–0.051`); `Kokoro-82M` CPU (`intra_threads(4)`) cold **`1453 ms`** (`5600 ms` audio, `RTF 0.259`), warm **`603–1376 ms`** (`RTF 0.148–0.160`); 3-model co-residency (`gemma4:12b` resident at `8,054,133,226` B VRAM, total GPU `9500–9590 MiB / 16311 MiB`, no eviction).
  - Live human acceptance checks: English, Devanagari Hindi, and Hinglish microphone transcription; audible incremental speech output (`bm_george`); audible **Stop speaking** cancellation above the composer; and immediate speech cancellation on thread switch without stale playback.
- **Explicitly documented P1 limitations & open items**:
  - The `300 ms` TTS first-audio latency target remains unverified.
  - The `1.2 s` integrated voice response target remains unmeasured.
  - Natural Hinglish quality has limitations (Whisper `auto` language-ID/phonetic quirks and Kokoro Romanized-Hindi G2P).
  - English (`bm_george`) and Hindi (`hm_omega` / `hm_psi`) speaker embeddings differ.
  - Kokoro voice naturalness and prosody remain a future improvement.
  - In-process native Whisper FFI faults can terminate the NEXUS host process.
  - eSpeak NG remains private local evaluation-only (`GPLv3`).
  - Production voice asset distribution and licensing remain unresolved.

## M0 · Planning and assessment

| Check | Result | Limits |
| --- | --- | --- |
| Workspace inventory and Git | Empty directory, no parent repository. Initialized a local repository on main | No remote or publication |
| Hardware and platform | Host CIM queries, registry checks, vswhere and nvidia-smi confirmed the [development baseline](docs/ENVIRONMENT.md) | Single development PC. Sandbox CIM and loopback access were restricted |
| Native compiler | Temporary program compiled with rustc targeting x86_64-pc-windows-msvc, linked and returned the expected output | No Tauri binary, SQLite build or installer tested |
| Ollama service | Loopback listener and API version 0.40.25 verified, six installed models found | Local-only server configuration unverified |
| Inference smoke | Three short synthetic qwen3.5:4b chat requests completed. First server total 54.674 s, immediate repeat 0.051 s | No full conversation, screenshot, voice or NEXUS integration tested |
| Planning deliverables | Architecture, ten-day gates, acceptance cases, engineering guidance and repository layout complete | Design and test plan only |
| Repository checks | One-off Python assertions verified 9 Markdown files, 23 relative links, table shapes, code fences and 10 milestone-to-test mappings. `git check-ignore --quiet --no-index` passed 14 inclusion and exclusion cases | Local checks only. External URLs excluded from link assertions |

## M1 · 2026-12-23 · Desktop foundation

The commit introducing `src-tauri/src/lib.rs` on main contains this preview. The assessment machine ran Windows 11 Pro x64 build 26300.10253.

Implemented one Tauri 2 window with custom chrome, collapsible panels, session activity, motion preferences and an in-memory editor. The system inspector uses a versioned Rust command. The main webview has five window permissions and one application command. Production and development navigation origins are isolated.

| Verification | Observed result |
| --- | --- |
| Clean source export | `git checkout-index --all --prefix=test-results/m1/` exported the staged implementation into an empty directory. Fresh project dependencies and target directory with existing machine caches. Removed the temporary copy after verification |
| Frontend | `pnpm install --frozen-lockfile`, `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` and `pnpm build` passed. Seven tests covered refresh, drafts, unavailable hosts, protocol drift, panel focus, permission checks and title bar actions |
| Rust from src-tauri | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` and `cargo build --locked` passed. Four tests covered the process ID, invalid input, binding drift and navigation policy |
| Native development | `pnpm desktop` opened WebView2. Read Debug and 28 available threads through IPC. Inspected both collapsed panels, Settings and Activity. Confirmed title read denied. Relaunched after navigation changes, exercised minimize, reactivation and close. Dev command exited successfully |
| Packaged executable | `src-tauri/target/release/nexus.exe` opened with Vite stopped. The inspector reported Release and PID 41524 matching Windows. Verified maximize, restore, close and permission denial. The app loaded from `https://tauri.localhost/` with DNS restrictions and a loopback test proxy applied to this WebView2 process. The machine itself remained online |
| Packaging | `pnpm installer` completed twice. Tauri fetched NSIS 3.13 and verified download hashes. The final per-user x64 installer was 1.89 MiB. `Get-AuthenticodeSignature` returned NotSigned |

Installer path is `src-tauri/target/release/bundle/nsis/NEXUS_0.1.0_x64-setup.exe`. SHA-256 from `Get-FileHash` was `B95044614DB29447901852E0ACE622CC93F439A0ECB23402326AAF3ED33EB7AE`.

The sandbox blocked pnpm cache symlinks and crates.io access. Approved host runs resolved both. An early dependency build reached the binary before the Rust library existed. The completed locked build passed. The final in-place Clippy and test pass used `CARGO_INCREMENTAL=0` to avoid sandbox hard-link warnings. No machine-wide tooling was installed.

## M2 · 2026-12-23 · Command palette, global shortcut and tray

Implemented the floating `palette` window (`650×432` logical, monitor work-area clamping, Win32 foreground capture/restore), deterministic command search (`exact > prefix > substring > alias > fuzzy`), configurable global shortcut (`Ctrl+Alt+Space` default, atomic `palette-shortcut.txt` persistence, collision preservation), system tray (`Show NEXUS`, `Open command palette`, `Open settings`, `Quit NEXUS`), single-instance focus recovery, and isolated `palette` capability (`allow-palette-action` only).

| Verification | Observed result |
| --- | --- |
| Frontend | `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (3 files, 15 tests: `App.test.tsx` 7, `Palette.test.tsx` 6, `ShortcutEditor.test.tsx` 2), and `pnpm build` passed |
| Rust from `src-tauri` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (11 unit tests passed; 1 manual test `shortcut_probe::reserve_default` ignored) passed |
| Packaging (`v0.2.0`) | `pnpm installer` built [NEXUS_0.2.0_x64-setup.exe](src-tauri/target/release/bundle/nsis/NEXUS_0.2.0_x64-setup.exe) (`2.04 MiB`). SHA-256: `E8127C6FF6CE5379D207ED500AF3FDE358784A28C3805ABC77995FF5CE4FCBA9`. `Get-AuthenticodeSignature` returned `NotSigned` |
| Interactive T2 Windows checks | Passed on `src-tauri/target/release/nexus.exe`: `Ctrl+Alt+Space` from another app and `Escape` focus restoration; double-press toggle and keyboard command dispatch; close-to-tray and tray menu (`Show NEXUS`, `Open command palette`, `Open settings`, `Quit NEXUS`); single-instance relaunch (PID `40448` focused); hotkey release on Quit verified via `shortcut_probe::reserve_default`. **Skipped**: startup collision banner and **Retry** recovery in Settings (left open for future verification) |

## M3 · 2026-12-23 · Live system monitoring

Implemented the reusable Rust monitoring worker (`src-tauri/src/monitor/`), 60-sample ring buffer, subscription-ID-scoped `subscribe_metrics` / `unsubscribe_metrics` IPC, internal `Monitor::latest_snapshot()` interface, `sysinfo` CPU/RAM/storage/network adapter, trusted `System32\nvml.dll` NVIDIA NVML adapter with distinct fallback states, dynamic sample age and compact SVG sparklines in [Inspector.tsx](src/features/system/Inspector.tsx), and enabled `Live resource monitor` in the command palette.

| Verification | Observed result |
| --- | --- |
| Frontend | `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (4 files, 18 tests: `App.test.tsx` 7, `Palette.test.tsx` 6, `ShortcutEditor.test.tsx` 2, `Inspector.test.tsx` 3), and `pnpm build` passed |
| Rust from `src-tauri` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (16 unit tests passed, including fake-clock/hardware `sampler` tests, subscription/snapshot tests, and capability isolation; 1 manual test `shortcut_probe::reserve_default` ignored) passed |
| Packaging (`v0.3.0`) | `pnpm installer` built [NEXUS_0.3.0_x64-setup.exe](src-tauri/target/release/bundle/nsis/NEXUS_0.3.0_x64-setup.exe) (`2.08 MiB`). SHA-256: `E113C35A2829877205EA9ECFDB229A814BFEEAB0BC38CCE0273263D6E711260D`. `Get-AuthenticodeSignature` returned `NotSigned` |
| Interactive T3 Windows checks | Passed on `src-tauri/target/release/nexus.exe` (`v0.3.0`): live CPU/RAM/sparklines matched Task Manager; `C:\` (`~52.9 GiB` free) and `D:\` (`~140.4 GiB` free) matched `Get-PSDrive`; GPU (`NVIDIA GeForce RTX 5060 Ti`, `1582 MiB / 16311 MiB`) matched `nvidia-smi`; `Live resource monitor` palette command opened Inspector; active network adapter & rates responded to transfer; hide-to-tray paused sampling and resumed cleanly without spikes; `Quit NEXUS` exited promptly. Measured main-process overhead during 1 Hz streaming: `59.3 MiB` working set, `30.7 MiB` private memory, `1.34 s` cumulative CPU time (no timed duration; timed CPU % and full process-tree memory benchmarking scheduled for T8) |

## M4 · 2026-12-23 · SQLite persistence

Implemented the dedicated `nexus-storage` worker (`src-tauri/src/storage/`), bounded `sync_channel` (`64`), `rusqlite` `0.44.0` (`bundled` + `backup`), `foreign_keys = ON`, `WAL`, `synchronous = FULL`, transactional migrations ([0001_init.sql](src-tauri/migrations/0001_init.sql)), repositories (`threads`, `messages`, `preferences`, `app_policy`, `audit_events`), crash recovery (`pending`/`streaming` -> `interrupted`), online backup and verified restore, bounded `Condvar` shutdown, degraded-storage UI, persistent `Always reduce motion`, and persisted `Activity` audit trail.

| Verification | Observed result |
| --- | --- |
| Frontend | `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (5 files, 20 tests: `App.test.tsx` 7, `Palette.test.tsx` 6, `ShortcutEditor.test.tsx` 2, `Inspector.test.tsx` 3, `StorageViews.test.tsx` 2), and `pnpm build` passed |
| Rust from `src-tauri` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (23 unit tests passed, including migration rollback, newer-schema rejection, queue saturation, pending-write shutdown drain, backup/restore, corrupted-file preservation, and capability isolation; 1 manual test `shortcut_probe::reserve_default` ignored) passed |
| Packaging (`v0.4.0`) | `pnpm installer` built [NEXUS_0.4.0_x64-setup.exe](src-tauri/target/release/bundle/nsis/NEXUS_0.4.0_x64-setup.exe) (`2.92 MiB`). SHA-256: `270C078863AD518DE401CDFF0DFE37B11F1403DBBF18222CA0009045126581B1`. `Get-AuthenticodeSignature` returned `NotSigned` |
| Interactive T4 Windows checks | Passed on `src-tauri/target/release/nexus.exe` (`v0.4.0`, `55.0 MiB`–`56.9 MiB` working set, `31.2 MiB`–`31.5 MiB` private memory): `SQLite healthy (schema v1)` in Settings, `Always reduce motion` persisted across restart, online backup created (`nexus-backup-…db`), and disposable corrupted `nexus.db` triggered degraded alert with Retry while System inspector and Command palette stayed functional and the 22-byte corrupted file remained untouched |

## M5 · 2026-12-23 · Local AI engine

Implemented the loopback-only Ollama client (`src-tauri/src/chat/`), `/api/show` capability & remote-model filtering, `SYSTEM_PROMPT_V1` (NEXUS identity, English/Devanagari Hindi/Romanized Hinglish), conservative multilingual context budgeting (`num_ctx: 4096`, `num_predict: 1024`, `temperature: 0.7`), byte-oriented NDJSON parser handling split multi-byte UTF-8, single-generation lock with immediate `requestId` & cancellation, batched SQLite persistence, and `list_models` / `start_chat` / `cancel_chat` IPC commands.

| Model (`Q4_K_M`, `num_ctx=4096`, `think=false`) | Cold TTFT | Warm TTFT | Warm tok/s | VRAM (`/api/ps`) | Multilingual & coding notes |
| --- | ---: | ---: | ---: | ---: | --- |
| `qwen3.5:4b` (`4.7B`) | `21.5 s` | `84–110 ms` | `25.4–116.3` | `3.13 GB` | Fastest warm throughput, but hallucinated `std::env::var` syntax in Rust snippet and had awkward Hinglish phrasing |
| `gemma4:12b` (`11.9B`) **(recommended default)** | `39.6 s` | `144–192 ms` | `50.3–51.3` | `8.05 GB` | Best overall English, Devanagari Hindi, natural Hinglish, mid-conversation switch, and idiomatic Rust output |
| `qwen3:14b` (`14.8B`) | `7.98 s` | `70–97 ms` | `41.5–43.5` | `9.65 GB` | Solid coding & Hinglish; slightly stiffer Hindi phrasing and higher VRAM footprint |

| Verification | Observed result |
| --- | --- |
| Frontend | `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (5 files, 20 tests), and `pnpm build` passed |
| Rust from `src-tauri` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (30 unit tests passed, including mock Ollama loopback discovery/filtering, split Devanagari UTF-8 NDJSON streaming, context truncation, and capability isolation; 1 manual test `shortcut_probe::reserve_default` ignored) passed |
| Live Ollama `0.40.25` & cancellation | Direct Ollama API benchmarks (`qwen3.5:4b`, `gemma4:12b`, `qwen3:14b`) on RTX 5060 Ti (`16,311 MiB` VRAM) and mid-stream HTTP abort (`4.75 s` after 6 chunks, clean `OK` follow-up at `83.8 ms` TTFT). Note: small synthetic prompt set is not a comprehensive model-quality evaluation. `gemma4:12b` is recorded as the recommended default (not a hardcoded mandatory dependency). End-to-end interactive NEXUS chat workspace verification is deferred to M6 |
| Packaging (`v0.5.0`) | `pnpm installer` built [NEXUS_0.5.0_x64-setup.exe](src-tauri/target/release/bundle/nsis/NEXUS_0.5.0_x64-setup.exe) (`3.23 MiB`). SHA-256: `02892ADAF6C013DB5A9B3029BE0D7AB1A4E73E0FF1C89DFB872A3C89A80DC688`. `Get-AuthenticodeSignature` returned `NotSigned` |

## M6 · 2026-12-23 · Assistant workspace

Implemented [ChatWorkspace.tsx](src/features/chat/ChatWorkspace.tsx), [ThreadList.tsx](src/features/chat/ThreadList.tsx), [MessageList.tsx](src/features/chat/MessageList.tsx), [MarkdownContent.tsx](src/features/chat/MarkdownContent.tsx), [Composer.tsx](src/features/chat/Composer.tsx), and [useChat.ts](src/features/chat/useChat.ts) with `react-markdown`, `remark-gfm`, and `prism-react-renderer` (offline, no raw HTML/remote images/active links), `rename_thread`, active-thread delete protection, `KeepAliveOption` (`5m` default), frozen `preview_snapshot` / `snapshotId` consistency, and `gemma4:12b` recommendation.

| Verification | Observed result |
| --- | --- |
| Frontend | `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (7 files, 24 tests, including `MarkdownContent.test.tsx` and `ChatWorkspace.test.tsx`), and `pnpm build` passed |
| Rust from `src-tauri` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (31 unit tests passed; 1 manual test `shortcut_probe::reserve_default` and 1 live Ollama probe ignored) passed |
| Packaging (`v0.6.0`) | `pnpm installer` built [NEXUS_0.6.0_x64-setup.exe](src-tauri/target/release/bundle/nsis/NEXUS_0.6.0_x64-setup.exe) (`3.32 MiB`). SHA-256: `5D339A985FDFCC3CADCF7E306D0A1360C17AF4FE9362BADDD7060ED5D0729948`. `Get-AuthenticodeSignature` returned `NotSigned` |
| Interactive T6 Windows checks | Passed on `src-tauri/target/release/nexus.exe` (`v0.6.0`): `gemma4:12b (Recommended)` selected by default; English, Devanagari Hindi, and Hinglish streamed cleanly with syntax-highlighted Rust copy; `Attach snapshot` previewed sanitized metrics and grounded the reply; **Stop** mid-stream preserved partial `interrupted` response; thread rename, restart persistence, and confirmed **Delete** passed. Measured 5 s **idle** overhead: `0.01%` NEXUS CPU, `183.9 MiB` NEXUS process-tree working set (`nexus.exe` + WebView2), and `117.7 MiB` Ollama working set separately (application-level cold/warm TTFT, active-generation resource usage, and long-response benchmarks remain scheduled for T8) |

## M7 · 2026-12-23 · Controlled computer execution

Implemented `src-tauri/src/actions/` (System32-validated `notepad`/`calculator` catalog with reparse-point checks, `ActionBroker` with `BCryptGenRandom` opaque IDs, 30 s monotonic TTL, single-pending lock, rate limiting, fail-closed `executing` audit ordering, `WindowsLauncher`, and Win32 `NativeConfirmDialog` with 30 s `SetTimer` and owner check), structured AI `propose_app_launch` tool-call validation in `chat/`, idempotent startup `unknown_outcome` reconciliation, per-turn inline `ProposalCard` UI, **Application policies** in **Settings**, and **Persisted audit trail** in **Activity**.

| Verification | Observed result |
| --- | --- |
| Frontend | `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (7 files, 26 tests, including `ActionProposal` card tests), and `pnpm build` passed |
| Rust from `src-tauri` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (35 unit tests passed, including T7 matrix denials, replay, policy-change race, spawn failure, crash reconciliation, and single-proposal tool validation; 2 manual/live probes ignored) passed |
| Packaging (`v0.7.0`) | `pnpm installer` built [NEXUS_0.7.0_x64-setup.exe](src-tauri/target/release/bundle/nsis/NEXUS_0.7.0_x64-setup.exe) (`3.40 MiB`). SHA-256: `7227DF11C713BDC31917F2BD438D54FF4CD7154FD4BA0C52BA797A4494342C05`. `Get-AuthenticodeSignature` returned `NotSigned` |
| Interactive T7 Windows checks | Passed on `src-tauri/target/release/nexus.exe` (`v0.7.0`): `Nexus, Calculator kholo.` proposed `Launch Calculator` without launching; native **Deny** prevented launch; `Nexus, Notepad khol do.` + **Allow once** launched Notepad (`dispatched`); **Disabled** policy in Settings rejected `Open Notepad` without prompting; `What is Calculator used for?` produced text only; **Activity** displayed `proposed`, `denied`, `executing`, `dispatched`, and `policy_update` records; per-turn card scoping verified. **Unverified live UI cases** (covered by automated Rust tests and scheduled for M8 live verification): manual 30 s dialog expiry, live focus-loss cancellation, and approved Calculator dispatch |

## M8 integration and polish

**2026-12-23–24 · Local development PC · Accepted.** The M2 collision check closed on v0.8.0. A 25-second reservation produced the unavailable banner. Settings still opened, Retry restored registration after release, Ctrl+Alt+Space opened and dismissed the palette, and the zero-second probe succeeded after Quit.

### Implementation and verification

- Preserved the incoming shutdown, High Contrast and version changes. Fixed chat admission before persistence, held authorization through final audit, serialized restore with workflows, drained SQLite by disconnecting its sender and reported incomplete shutdown. Activity now orders equal timestamps by insertion. Policy writes and audit records commit together. Re-enabling Ask requires native approval. Added first-delta rendering and 32 ms batching with terminal cleanup. See [architecture](ARCHITECTURE.md).
- Final gates passed on Dec 24. `pnpm install --frozen-lockfile`, `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (27 tests in 8 files). From `src-tauri`, `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` (44 passed, three opt-in library cases and one shortcut probe excluded). The opt-in timing, soak and shortcut runs are described separately. The older live stream probe was not rerun.
- `pnpm installer` ran `pnpm build` and locked release packaging. Vite warned about a minified chunk over 500 kB. [Final x64 NSIS](src-tauri/target/release/bundle/nsis/NEXUS_0.8.0_x64-setup.exe) is 3,574,327 bytes, SHA-256 `D7C702ED8DC5155F6485AE907B4C7B2375D19C1BA01C140EEF855E613A45FB05`, Authenticode `NotSigned`. The incoming 3,564,200-byte installer independently matched its reported hash `B2DE27648B5DEC3F732E774EED1363EDB73F9D0C8B5DABA0C0ABB0C902CF69A2`. No installation or publication.
- Desktop evidence came from isolated release profiles with passive timing instrumentation kept outside the installer. The live engine probe generated one Calculator proposal in each of English, Devanagari Hindi and Romanized Hinglish. No automated approval. Native dialog expiry recorded `dialog_expired` 30 seconds after proposal. A separate late review returned `ttl_elapsed`. The user observed Calculator launch on Dec 24. Disposable SQLite confirmed one `proposed → executing/approved_once → dispatched/spawn_accepted` sequence. The user also reported cancellation on focus loss. No new denial was independently correlated with that interaction. The earlier denial was recorded as `user_declined`. Close hid the test window, a second invocation restored the same PID, and the title-bar Quit path closed it.

### Performance evidence

| Probe | Observations | Interpretation |
| --- | --- | --- |
| Process creation to connected footer and composer plus two animation frames | Fresh profiles 1291, 1402, 1274 ms. Repeat 417, 655, 410, 668, 393 ms | All ≤2500 ms. Fresh app data, OS caches intact. Another instance owned the shortcut during startup probes |
| Palette handler to first focused search frame signal | 9, 7, 11, 8, 9 ms from five user toggles | ≤150 ms for the measured path. Excludes OS input delivery. Count one focus signal per opening |
| Direct Ollama Gemma 4 12B | Unloaded 4309, 4614, 4486 ms. Resident 67, 105, 101, 108, 103 ms | Loopback streaming HTTP only, model residency checked |
| Release ChatEngine | Five warm first deltas 155, 178, 201, 185, 195 ms. Five cancel-to-terminal times 855, 615, 511, 944, 938 µs | Discovery, SQLite and Rust channel included. No browser or GPU-stop timing |
| WebView2 warm actions | Send to visible response proxy 282, 234, 410, 410, 338 ms. Stop to idle proxy 11 ms on each of five runs | Both ≤500 ms. Two animation frames after DOM state change. No physical display latency guarantee |
| Long plain-text streaming | 265 reported batch-to-DOM observations above 1000 characters, median 1.5 ms, p95 2.1 ms, max 4.3 ms | <50 ms excluding batching delay, compositor and final Markdown refresh. No claim for arbitrary code blocks |
| Idle CPU, 28 logical processors | Visible 305.5 s, host 0.019% and WebView2 0.061%. Hidden 306.1 s, host 0.000% and WebView2 0.027% | Both combined means ≤1%. Sampled cumulative CPU every ~10 s |

### Resource investigation

- Visible mean working set in MiB was 71.86 host, 489.01 across seven WebView2 processes and 73.57 Ollama server. Hidden means were 72.29, 498.08 and 68.95. A separate active llama-server sample was 1653.5 MiB working set and 10226.4 MiB private. Shared pages can be counted more than once. Private bytes are committed memory, not VRAM.
- The first desktop trace spans 3656.6 seconds with live interactions near the beginning and an extended idle tail. After the initial partial sample, seven WebView2 PIDs remained. First and last five-minute medians rose from 499.2 to 524.9 MiB working set and from 267.8 to 298.1 MiB private. Two child processes accounted for most of the private increase. Working set ten-minute medians after warm-up were 523.9, 522.4, 522.2, 522.4 and 524.6 MiB. Handles were 3927 then 3933. Retained memory warrants tracking, but this trace does not show continuous growth. No speculative tuning.
- The initial worker attempt exposed the Activity ordering defect. After correction the opt-in `mixed_worker_soak` ran 4201 s with 835 cycles and 420 samples, using mock inference, live counters, subscribe/unsubscribe, cancellation, denial, backup and SQLite. The first 10 minutes completed 120 cycles. Over the next hour median handles stayed at 243, threads at 35. Ten-minute private medians over the whole run rose from 25.47 to 28.24 MiB, peak 29.02 MiB. This earlier M8 worker build drained normally. Its results are separate from release desktop evidence.
- Dec 24 release desktop workload passed. A test-only in-process fixture in an isolated copy used the production React chat hook, IPC, SQLite, monitoring and local Gemma. Every 45 seconds it opened a new thread, alternated multilingual short answers and Stop after first text, then read back history. Across 3600 seconds 80 cycles completed, with 40 completed and 40 interrupted assistant rows, SQLite quick_check OK and no Calculator actions. The host exited with code 0. The sampler found none of its tracked children still running after exit. The separate timing app showed the dispatched Calculator card and was closed via Quit. No test host remained.
- 357 process samples over the hour. First to last ten-minute median private MiB rose from 31.61 to 33.46 for the host and 261.41 to 276.76 across seven WebView2 processes. The last three WebView2 medians were 276.70, 279.25 and 276.76, peak 329.29. Median handles moved from 555 to 557 for the host and 3872 to 3881 for the browser group. No sustained handle or private-memory growth was apparent after warm-up. Peak working sets in MiB were 68.21 for the host, 482.86 for WebView2, 66.96 for Ollama and 1509.05 for llama-server. The runner peaked at 10074.11 MiB private. This bounded trace cannot rule out slow leaks or prove the absence of duplicate subscriptions.
- Evidence remains local under ignored `test-results/`. See `mixed.log`, `mixed.csv`, `desktop.csv`, `visible.csv`, `hidden.csv`, `direct.csv`, `live.log`, `metrics/` and `m8-hour/`. Workload and instrumentation code is excluded from the installer. Local Markdown targets, ignored evidence and database patterns, and Git whitespace were checked.

### Security and recovery review

- M1–M3. Checked local navigation and CSP, command manifest and window-specific permissions. The palette has only its action command. No broad shell, SQL, filesystem or network grant. Monitoring fallback and sleep-gap counter resets are covered by synthetic tests.
- M4. Disposable SQLite roundtrip and corruption, wrong schema and future version rejection passed. No personal database was restored. Restore is denied to both webviews pending explicit native authorization and rollback safeguards. SQLite, recovery copies and backups remain unencrypted. Audit data is local and can be altered by a user with file access.
- M5–M6. Fixed loopback, proxies off, redirects disabled, remote model filtering, bounded bodies and inert Markdown links/images reviewed. Snapshot ID use, replay and expiry, unavailable service, missing model, cancellation and restart recovery have automated coverage. The local Ollama daemon is trusted. Network isolation of the daemon was not independently verified.
- M7. Reviewed fixed catalog resolution, single-use authorization, target and policy revalidation, audit and no replay. SQLite failure injection confirmed zero launches without a committed intent, a launch block after failed result persistence and one unknown outcome across two reopens. Audit samples contained structured stages and result codes. Test timing logs contain measurements only.

### Windows manual acceptance

The user personally completed all six physical Windows checks and approved M8 on 2026-12-24. These results are user-verified manual observations. The automated results and instrumented measurements above are recorded separately.

| Physical Windows check | User-verified result |
| --- | --- |
| Focus-loss cancellation | Passed |
| Shutdown during authorization | Passed |
| Background generation | Passed |
| Shutdown during generation | Passed |
| Sleep and resume | Passed |
| Accessibility and display scaling | Passed |

M8 is closed. The installer checksum matched the recorded SHA-256 at closeout. Clean-profile installation, upgrade and uninstall validation belong to M9. No M9 implementation has started.

## M9 Windows release candidate

**2026-12-24 · M9 closed with four user-approved deferrals.** Based on M8 `82b536f02103323480f6031d1b13e54f57833191`. The user accepted the scripted lifecycle.

- Kept per-user x64 NSIS, identifier `dev.nexus.workspace`, both storage paths, schema 1, production Rust/React behavior and capabilities. Updated version metadata and added prerequisite and running-instance checks. The candidate checks for an existing WebView2 registration without installing a runtime. It does not install Ollama or acquire models.
- Development host observed through Windows CIM and registry checks: Windows 11 Pro x64 10.0.26300.10253, WebView2 Runtime 159.0.4402.78, Node 22.19.0, pnpm 11.10.0, Rust and Cargo 1.97.1. Existing Tauri NSIS 3.13 toolchain. This is one configured development host. Two clean profiles were tested on this host. Fresh-machine compatibility is unknown.
- `./tests/windows/Test-Preflight.ps1` passed three non-installing NSIS macro checks. The missing-runtime registry fixture and held test mutex stopped with code 2. The actual WebView2 registration and released mutex returned 0. The fixture uses an isolated mutex and makes no registry changes. Actual silent running-instance checks are recorded below. Interactive maintenance and independent file locks remain unverified.
- Targeted `cargo test --locked --lib v080_profile` passed. A disposable v0.8.0 schema fixture reopened twice with the synthetic thread, both messages, reduced motion, selected model, disabled Calculator policy, one audit row and byte-identical backup. No change to the baseline SQL migration. The separate installation run below extends this evidence.
- Clean checkout from the M8 Git index plus the reviewed uncommitted M9 build and test files under ignored `test-results/m9-rc`. Compared hashes for 97 files before building. No existing node_modules, dist or Cargo target in the checkout. Reused machine dependency caches. This build preceded the M9 closeout commit.
- `pnpm install --frozen-lockfile`, `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (27 passed), `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (45 passed, three opt-in library cases and the interactive shortcut fixture excluded). The unavailable-service and redirect test passed against isolated loopback endpoints. The separate opt-in `chat::tests::live_ollama_stream_probe` using Ollama 0.40.25 and installed `gemma4:12b` passed discovery and stream startup. This probe stops after response headers. Installed UI checks with and without the service moved to M10.
- `pnpm installer` passed the production frontend build and locked Tauri x64 NSIS build. Vite warned about a chunk over 500 kB. Verified the generated current-user configuration, identifier, installer hooks and disabled WebView2 download. Product version 0.9.0. The copy in `src-tauri/target/release/bundle/nsis/` matches the clean build.
- `NEXUS_0.9.0_x64-setup.exe` is 3,568,419 bytes, SHA-256 `7802C78CE1633DA286B26B6B3FAA8EEBA8ACA4EA7747483DF3B5C1913C013056`. The preserved v0.8.0 installer still matches SHA-256 `D7C702ED8DC5155F6485AE907B4C7B2375D19C1BA01C140EEF855E613A45FB05`. Both returned Authenticode `NotSigned`.

### T9 silent installation evidence · 2026-12-24

- [Test-Installed.ps1](tests/windows/Test-Installed.ps1), local log `test-results/m9-ca062e8b5a.txt`. Approved elevated account management only. Both installers ran under temporary standard users with empty per-user paths. Verified both installer hashes again afterward. No product code or packaging changes, suite or benchmark reruns.
- A passed NSIS `/S` clean install, version and Start/desktop targets. Launch created a responsive window, database and Ctrl+Alt+Space binding. With the app open, setup and uninstall (synchronous `/S _?=<install directory>`) both returned 2. The same process remained responsive with unchanged executable hash and registration. Normal silent uninstall returned 0.
- B passed v0.8.0 install and launch, synthetic SQLite and shortcut seeding, in-place v0.9.0 installation, launch, silent uninstall with default retention, reinstall and relaunch. Verified database integrity, thread and both messages, model preference, reduced motion, disabled Calculator policy, single audit event, Ctrl+Alt+J file and backup SHA-256 `BBD896A85226067138174B11CBF23CF2483CDC0F2FFA06F881B6BD436422CBB7` at all four checkpoints. The custom chord was occupied during both candidate launches and available after exit.
- Both removals cleared executable, uninstaller, Start and desktop links and Installed apps registration. Close hid each app to tray, so the harness terminated only its own verified disposable child after testing the guards. Verified process exit and hotkey release. No graceful tray-quit claim. Confirmed no remaining test accounts, profile directories or NEXUS processes.
- Blocked on this host: installed offline UI needs a machine without a listener on fixed loopback port 11434. Shared Ollama remained active. Silent runs omit wizard pages and do not establish rendered UI, installed chat streaming, interruption recovery, tray behavior or installer defaults shown to users.

### Approved deferrals to M10 · 2026-12-24

All four cases remain unverified. The user approved moving them to [final packaged verification](docs/WINDOWS-RC.md#t9-manual-acceptance).

1. Installed operation without Ollama.
2. Installed chat and rendered UI, including streaming and interruption recovery.
3. Interactive installer screens and retention choices.
4. Graceful tray shutdown and visual cleanup of the packaged app.

Closeout verified the candidate checksum against the build record, reviewed staged paths and contents, and checked formatting, local links and Git whitespace. Existing suites, benchmarks and installation runs were reused. M10 requires separate authorization.

## M10 final release verification

**2026-12-24 · M10 accepted with one explicit deferral.** Baseline `152b1349a6fd8927d1ec7887b9588445a3978412`. Production diff limited to release version metadata and the title-bar badge. No dependency, permission, schema, identifier or roadmap scope change. No publication or release tag.

### Build and integrity

- Created a fresh index checkout plus the five version-related changes in ignored `test-results/m10-final`. Compared 99 tracked files before and after the build, with no generated binding drift. Reused dependency caches. The subsequent harness edits and documentation do not enter the executable.
- One final run in `test-results/m10-final.log`. Passed `pnpm install --frozen-lockfile`, `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test` (27 passed), `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (45 passed, 3 opt-in library cases and the interactive shortcut fixture ignored) and `pnpm installer` including the production frontend and locked x64 NSIS build. Nonblocking Vite chunk warning above 500 kB.
- The copied `src-tauri/target/release/bundle/nsis/NEXUS_1.0.0_x64-setup.exe` matched the clean build, 3,567,008 bytes, Authenticode `NotSigned`, SHA-256 `3D627E0E9A5E0E19F95C8F5776FE39EA6A4369C932D635D227E435AAD8A7810C`. Rechecked v0.8.0 and v0.9.0 hashes against M9 after testing. Both unchanged.

### Packaged evidence

Windows 11 Pro x64 10.0.26300.10253, WebView2 159.0.4402.78. Two approved temporary account pairs. Elevated coordination for account and profile management. Standard-user application tests with synthetic data and renderer accessibility enabled. Both coordinator runs returned 1. The logs below are local and ignored. These are test observations, not blanket passes.

- `test-results/m10-0d622330cb.txt`. Interactive setup and in-place v0.9.0 upgrade reached Finish and verified registration and shortcut targets. Live setup and uninstall both returned 2 without disrupting the running app. The scripted reply assertion, two automated menu exits and first uninstall completion assertion were inconclusive. No further automated menu attempts.
- `test-results/m10-e28eff555b.txt`. Targeted follow-up used silent setup. The operator reported a working reply, palette, Notepad launch and icon removal and clarified that only approval was exercised. The audit query confirmed matching approved intent and accepted dispatch. No denial was recorded or expected for this interaction. Normal exit, zero remaining app windows, shell icon rectangle removal and hotkey release verified. Other test children were terminated only by their own verified process handles after close-to-tray and are excluded from graceful-exit evidence.
- The harness detected the rendered composer, version and CPU chart, attached a snapshot, stored the synthetic prompt and found two message controls. Its query did not confirm a nonempty completed assistant turn. The query cannot distinguish an absent match from a SQL error. Stop was not reached. The post-reinstall process responded and registered the saved shortcut, but the final UI lookup failed. No cause established. Original log gap labels include an audit assertion that required both denial and approval.
- Interactive uninstall showed the data-deletion option unchecked, reached Close and exited 0. Registration, binaries and both links cleared. Reinstall restored the synthetic thread, answer, two preferences, policy, audit event, Ctrl+Alt+J and backup SHA-256 `BBD896A85226067138174B11CBF23CF2483CDC0F2FFA06F881B6BD436422CBB7`. Integrity and retention checks passed at all four checkpoints. Verified all four accounts and profile folders gone and no NEXUS processes remaining.
- Unavailable-service transport coverage retained. Installed no-service and network-disconnected checks blocked by shared loopback and no separate environment. No service or networking changes. Fresh-machine support unverified.

### Security and next gate

Reviewed the release CSP and window-specific permissions, fixed loopback client, proxy and redirect restrictions, System32 target validation, native confirmation, policy and expiry rechecks and durable audit before dispatch. Current regression tests cover authorization failure, recovery and backup integrity. Retained the [M8 security review](#security-and-recovery-review), performance, soak and user-verified Windows evidence. Local storage and backups remain unencrypted, local audit files are mutable and daemon egress remains unverified. No new production privilege or assistant functionality.

### Final packaged follow-up

**2026-12-24 · Targeted pass succeeded.** Ran [Test-Installed.ps1](tests/windows/Test-Installed.ps1) with `-FinalChecks` and [FinalChecks.ps1](tests/windows/FinalChecks.ps1) under one approved temporary standard account. Local log `test-results/m10-c9e44c4712.txt`, coordinator exit 0. Account and profile removal verified. No production changes, rebuild, full suite, benchmarks or soak reruns. The installer SHA-256 remained identical.

- Automated the real native **Deny** button for a System32 Notepad proposal. Verified matching proposed and denied events with `user_declined`. Disabled Notepad in Settings and confirmed the committed policy audit. After restart the same request was denied with `policy_disabled` and no observed prompt. Neither path produced a new Notepad process or an executing or dispatched event.
- Attached a reviewed metrics snapshot and verified the nonempty completed assistant row. Terminated only the known disposable process during a different in-flight turn. Verified unfinished state on disk and recovery as interrupted in both SQLite and the UI after restart. Deleted that thread via the UI and checked message removal and referential integrity.
- Uninstalled with retention and reinstalled the unchanged package. Verified version and visible composer, reopened the saved snapshot thread, confirmed its completed answer, absence of the deleted thread, database integrity and zero execution or dispatch records.
- Reused the accepted M3 hardware comparisons and M8 evidence. Compared `src-tauri/src/monitor` and `src/features/system` with 39032ee and 82b536f. No differences. The sysinfo feature selection and monitor startup are unchanged. M8 to v1.0.0 configuration changes cover version and packaging only.
- The shared loopback listener is still active and no separate isolated Windows environment is available. No network or Ollama changes. Retain unavailable-service transport coverage. The user explicitly deferred the [installed no-service check](docs/RELEASE-1.0.0.md#deferred-verification). Disconnected and fresh-machine support remain unverified.

### Local MVP closeout · 2026-12-24

The user accepted all ten milestones for local use. Installed operation without Ollama remains deferred and unverified because safe service isolation was unavailable. The passing unavailable-service regression evidence remains separate. Fully disconnected operation and fresh-machine compatibility remain unverified. Unsigned packaging, unencrypted SQLite storage and backups, and the other release limitations were accepted only for local use.

Rechecked the existing installer SHA-256 against the recorded build. Reviewed staged paths and contents, local Markdown links, formatting and Git whitespace. No suites, benchmarks, builds or installation runs were repeated. The nine post-MVP requirements remain unchanged. Publication and further implementation require separate approval.

## Tracking rule

Append a dated entry for each milestone with changed behavior, test commands and outcomes, unverified cases, defects and the next step. Keep acceptance results traceable to the relevant revision. Never treat an environment check as an application test.
