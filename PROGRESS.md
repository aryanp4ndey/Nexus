# NEXUS progress

**2026-12-23 · M1 desktop foundation complete locally** — v0.1.0 preview. M2 has not started.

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

## Remaining work

- Windows GitHub Actions is configured. Hosted execution is unverified. No remote, publication, signing or installation was performed. Clean-profile installation, removal, full offline and DPI tests remain scheduled.
- Drafts, preferences and diagnostic events are session-only. Copy writes to the Windows clipboard. No inference, live monitoring, durable storage or system actions are implemented.
- Next proposed work is M2 keyboard palette, shortcut registration, focus and tray recovery. Review the source license and signing strategy before distribution.

## Tracking rule

Append a dated entry for each milestone with changed behavior, test commands and outcomes, unverified cases, defects and the next step. Keep acceptance results traceable to the relevant revision. Never treat an environment check as an application test.
