# Acceptance cases

M1–M7 include Rust unit tests near the logic (including mock Ollama loopback server tests in `src-tauri/src/chat/` and the T7 authorization matrix in `src-tauri/src/actions/`), UI tests in [App.test.tsx](../src/app/App.test.tsx), [Palette.test.tsx](../src/features/palette/Palette.test.tsx), [ShortcutEditor.test.tsx](../src/features/session/ShortcutEditor.test.tsx), [Inspector.test.tsx](../src/features/system/Inspector.test.tsx), [StorageViews.test.tsx](../src/features/session/StorageViews.test.tsx), [MarkdownContent.test.tsx](../src/features/chat/MarkdownContent.test.tsx), and [ChatWorkspace.test.tsx](../src/features/chat/ChatWorkspace.test.tsx), plus the manual Windows hotkey fixture in [shortcut_probe.rs](../src-tauri/tests/shortcut_probe.rs). Run the [verification commands](../README.md) before the native smoke check. T1, T3, T4, T5, T6, and T7 local checks passed; T2 startup collision retry and T8 onward remain open/planned.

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
