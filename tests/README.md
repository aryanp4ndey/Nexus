# Acceptance cases

M1–M7 include Rust unit tests near the logic (including mock Ollama loopback server tests in `src-tauri/src/chat/` and the T7 authorization matrix in `src-tauri/src/actions/`), UI tests in [App.test.tsx](../src/app/App.test.tsx), [Palette.test.tsx](../src/features/palette/Palette.test.tsx), [ShortcutEditor.test.tsx](../src/features/session/ShortcutEditor.test.tsx), [Inspector.test.tsx](../src/features/system/Inspector.test.tsx), [StorageViews.test.tsx](../src/features/session/StorageViews.test.tsx), [MarkdownContent.test.tsx](../src/features/chat/MarkdownContent.test.tsx), and [ChatWorkspace.test.tsx](../src/features/chat/ChatWorkspace.test.tsx), plus the manual Windows hotkey fixture in [shortcut_probe.rs](../src-tauri/tests/shortcut_probe.rs). Run the [verification commands](../README.md) before the native smoke check. M1–M10 are accepted locally. See the final disposition of the four M9 checks in the [T10 matrix](../docs/RELEASE-1.0.0.md#mvp-acceptance-matrix).

## T1 desktop smoke check

1. Start `pnpm desktop`. Confirm the inspector shows Debug, then compare the process ID to `Get-Process nexus` in a normal PowerShell session.
2. Collapse each panel, select Settings, run the window access check and confirm the denial appears in Activity. Verify minimize, maximize, restore and close.
3. Build with `pnpm installer`. With Vite stopped, launch `src-tauri/target/release/nexus.exe`. Verify Release, compare the process ID again and repeat the denial test. Check bundled assets without external connectivity. Document how networking was restricted.
4. Record the setup file's SHA-256 and signing status. Defer installation and removal to a disposable profile in T9.

Run automated tests with synthetic inputs, temporary databases, a fake clock and controlled transports. Never depend on personal chat history or a production model in CI. Use a disposable profile for destructive or installer tests. Record build ID, OS, test mode, steps, actual result and limitations in [progress](../PROGRESS.md). A skipped test stays open.

| ID | Automated gate | Windows or integration check |
| --- | --- | --- |
| T1 | Frozen JS install, locked Rust build, lint, typecheck, unit tests, bindings drift and release frontend build. Validate malformed IPC and denied commands | Launch desktop build. Read host status through IPC. Confirm packaged assets work offline. Attempt NSIS build and locate output |
| T2 | Rank exact over prefix over substring, test ties, empty results, focus and Escape | Invoke from another app, press shortcut twice, recover after a collision, use tray and Quit, verify hotkey released |
| T3 | Check byte units, elapsed time, counter wrap, zero interval, sleep, first reading, stale sample and missing GPU | Compare CPU/RAM with Task Manager, fixed volume free space with PowerShell, adapter activity during a known transfer and GPU readings with nvidia-smi. Record timing and counter differences. Disconnect the optional adapter in tests |
| T4 | Create and reopen a temporary database. Upgrade a previous schema, roll back a failed migration, reject a newer schema, cascade-delete a thread and recover incomplete writes | Restart against disposable data. Simulate locked storage and verify the original file survives with write-dependent actions unavailable |
| T5 | Split UTF-8 and JSON over chunks. Exercise multiple frames per chunk, remote models, redirects, timeout, stream error, oversized frame, premature EOF, cancel and late data | Send a synthetic prompt to an installed model, stop a long answer, then send another. Test an unreachable server with an isolated test configuration |
| T6 | Inspect outgoing payloads. Require explicit snapshot inclusion once, exclude other threads, enforce context cap and ignore tool requests | Save and reopen a thread. Verify partial response labeling. Confirm deletion persists after restart. Check model text containing HTML is inert |
| T7 | Use a recording launcher and injected audit failures. Verify the decision matrix below | Decline a native prompt, then approve a separate Notepad launch. Inspect action and audit results. Disable the target and verify no prompt or launch follows |
| T8 | Test navigation, disabled states, reduced motion, stream teardown and access to Stop in compact view | Complete the main path with keyboard only at 1280 × 720 and 2560 × 1080. Also check 150% and 200% scaling, high contrast, focus return and a model outage. Observe five minutes hidden and five visible for CPU, memory and queue growth |
| T9 | Rebuild x64 NSIS from a clean checkout with both lockfiles. Calculate SHA-256 of the candidate | On a clean standard-user profile, install, launch without developer tools, check WebView2 behavior, connect an existing local model where available, restart and uninstall. Record retained data and shortcut cleanup |
| T10 | Rerun all applicable automation on the candidate revision | Repeat T2, T3, T6, T7 and T9 against the packaged candidate. Disable external networking in a disposable environment while keeping loopback. Record evidence before marking offline support verified |

## T7 authorization matrix

Each row starts with an isolated broker and a recording launch adapter. Assert exact call counts and ordering. Never use a real process for failure injection.

| Input or fault | Expected launches | Required evidence |
| --- | ---: | --- |
| Unknown ID, path input, additional arguments or wrong caller | 0 | Rejection before dispatch |
| Disabled or missing target | 0 | Clear unavailable or denied result |
| Dialog closed, declined, timed out or lost owner | 0 | Canceled or denied event if storage is writable |
| Target or policy changes while prompt is open | 0 | Revalidation failure |
| Request or pre-launch audit write fails | 0 | Storage error and no dispatch |
| Approval followed by duplicate callback or simultaneous replay | 1 | One committed attempt precedes exactly one dispatch |
| Windows spawn fails | 1 attempted | Failure recorded without automatic retry |
| Crash between committed attempt and recorded outcome | At most 1 | Recovery shows unknown outcome and no replay |
| Result write fails after successful spawn | 1 | Visible warning and further launches blocked until recovery |

Use [engineering instructions](../AGENTS.md) for the planned command set. Store sanitized evidence only. Never commit real model conversations, screen captures with personal content, local profiles or live databases.

## T9 Windows release candidate

Follow the [disposable-profile procedure](../docs/WINDOWS-RC.md#t9-manual-acceptance). On a development host with Tauri's cached NSIS 3.13 compiler and WebView2 installed, run `./tests/windows/Test-Preflight.ps1`. It compiles non-installing probes for a synthetic missing runtime, an isolated held mutex and a ready system. The probes do not run either setup package. The locked Rust suite includes `v080_profile_survives_candidate_open_and_restart` with a disposable schema-1 database. These checks complement the live installer cases.

The historical M9 harness is at revision `152b134`. For v1.0.0 use the following T10 procedure.

## T10 packaged verification

[Test-Installed.ps1](windows/Test-Installed.ps1) coordinates two temporary Windows users. Run only in a trusted checkout with explicit authorization for elevated account creation and profile removal. Prepare an existing `test-results` directory, the pinned v0.9.0 and v1.0.0 installers and an installed local completion model. Check both hashes against the release records. A different rebuild needs its own review. Never substitute a personal account or use this on a shared test desktop without coordination.

Use elevated Windows PowerShell 5.1 with `-File .\tests\windows\Test-Installed.ps1 -RunId <ten lowercase hex digits>` and a fresh random ID. Leave worker identity arguments unset. The worker verifies a standard-user SID and empty private profile before setup. [PackagedUI.ps1](windows/PackagedUI.ps1) scopes controls to the test processes and enables renderer accessibility for the child. The installation wizard is interactive. The worker checks hotkeys, storage and synthetic chat, then signals readiness in `test-results/m10-<RunId>.txt`. An operator has 285 seconds to decline and approve separate native requests, close the test app launched by NEXUS and quit via the NEXUS tray. Never automate consent. Other test child processes that hide on close may be terminated by verified handle. A forced exit cannot establish graceful shutdown.

Profile B checks an upgrade, integrity, interactive uninstall with data retained and reinstall. The optional `-FollowUp` mode uses silent setup for the already verified wizard paths and omits the running-instance probe. Inspect the full log, failures, account removal and profile paths independently. A worker completion marker alone does not pass T10. Retain the external-network isolation and absent-service checks from the matrix above.

## T8 integration gate

**Accepted 2026-12-24.** See [M8 evidence](../PROGRESS.md#m8-integration-and-polish) for automated and instrumented results and the [six user-verified manual checks](../PROGRESS.md#windows-manual-acceptance). Regression tests include [Rust integration cases](../src-tauri/src/chat/integration.rs) and [chat batching and cancellation](../src/features/chat/useChat.test.ts).

Keep release measurements separate from debug probes. Use a unique application identifier and verify its database path before interactive tests. Never restore over personal data. Keep the normal shortcut probe opt-in. Quit from the menu and reserve the chord for zero seconds to confirm release.

- Run `cargo test --locked` from `src-tauri`. The disposable integration cases cover busy rejection, interruption, snapshot expiry, authorization shutdown, result-write failures, schema rejection and reconciliation. For the optional local Gemma probe use `cargo test --locked --release --lib live_engine_timing_and_proposals -- --ignored --nocapture`. It generates synthetic messages and counts proposals without requesting execution.
- For a worker-only soak run `cargo test --locked --lib mixed_worker_soak -- --ignored --nocapture`. Sample the test executable every 10 seconds, recording elapsed time, private and working-set bytes, handle and thread counts and CPU time. Check the initial 10 minutes and next 60 separately. Repeat desktop workloads with real WebView2, monitoring, chat, Stop, navigation and tray transitions. Check for leaked children and duplicate subscriptions after Quit.
- Measure three fresh starts and five repeats. Record launch to usable composer (≤2.5 s), shortcut handling to focused search (≤150 ms), warm Send to painted text (≤500 ms), Stop to idle (≤500 ms) and long-response batch to DOM commit (<50 ms). Report direct model timings and Rust-only event timings independently. Measure five minutes each visible and hidden (≤1% average CPU, normalized to logical processors). Group descendants by parent PID and report model processes separately.
- Test native expiry, focus loss, owner hide/destruction and Quit during authorization. Only the user approves the Calculator check. Check the sequence in Activity and confirm absence of replay on restart. Exercise model outage, unavailable GPU, interrupted generation, real sleep/resume and the display and keyboard matrix above. Record unobserved items as open.

For the targeted v1.0.0 pass use `-FinalChecks` with the same approved coordinator procedure and one fresh ID. This selects a single disposable account and [FinalChecks.ps1](windows/FinalChecks.ps1). It can click native Deny only, exercises the disabled policy, interrupts its own test child during generation, checks recovery and deletes a synthetic thread. Confirm the Settings audit in the log separately if the offline policy fixture fallback was used. Silent reinstall checks retained data and the rendered workspace. This mode never stops Ollama or changes host networking.
