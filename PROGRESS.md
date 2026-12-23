# NEXUS progress

**2026-12-23 · M7 controlled computer execution complete locally (v0.7.0)** — M2 startup collision retry and T8 benchmarks remain open. M8 has not started.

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

## Remaining work

- Windows GitHub Actions is configured. Hosted execution is unverified. No remote, publication, signing or installation was performed. Clean-profile installation, removal, full offline and DPI tests remain scheduled.
- Drafts, preferences and diagnostic events are session-only. Copy writes to the Windows clipboard. No inference, live monitoring, durable storage or system actions are implemented.
- Outstanding M2 check: startup shortcut collision banner and **Retry** recovery in Settings remain skipped/unverified.
- Next proposed work is M8 integration, visual/keyboard refinement, DPI/reduced-motion/soak checks, and T8 performance benchmarking. Review the source license and signing strategy before distribution.

## Tracking rule

Append a dated entry for each milestone with changed behavior, test commands and outcomes, unverified cases, defects and the next step. Keep acceptance results traceable to the relevant revision. Never treat an environment check as an application test.
