# NEXUS progress

**2026-12-23 · M2 command palette, shortcut & tray complete locally (collision retry check skipped)** — v0.2.0 preview. M3 has not started.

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

## Remaining work

- Windows GitHub Actions is configured. Hosted execution is unverified. No remote, publication, signing or installation was performed. Clean-profile installation, removal, full offline and DPI tests remain scheduled.
- Drafts, preferences and diagnostic events are session-only. Copy writes to the Windows clipboard. No inference, live monitoring, durable storage or system actions are implemented.
- Next proposed work is completing T2 interactive Windows checks and M2 commit, then M3 live system monitoring (`sysinfo` and optional NVML). Review the source license and signing strategy before distribution.

## Tracking rule

Append a dated entry for each milestone with changed behavior, test commands and outcomes, unverified cases, defects and the next step. Keep acceptance results traceable to the relevant revision. Never treat an environment check as an application test.
