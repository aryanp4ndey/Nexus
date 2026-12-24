# NEXUS 1.0.0 · Windows MVP

Accepted local MVP, 24 December 2026. No public release or tag. See [verification evidence](../PROGRESS.md#m10-final-release-verification) and the [acceptance matrix](#mvp-acceptance-matrix).

## Release notes

Use Ctrl+Alt+Space to summon the palette, inspect local metrics, ask a local model about an explicitly attached snapshot, stop generation or revisit saved chats. NEXUS can propose Calculator or Notepad. Each launch requires a separate Windows confirmation and is recorded in Activity. Closing the main window normally hides it. Choose **Quit NEXUS** to exit.

Compared with v0.9.0, the production changes are version metadata and the title-bar version replacing Preview. The identifier, SQLite schema 1, storage paths, installer guards and IPC permissions are unchanged. The [original roadmap](../ROADMAP.md) retains all nine post-MVP requirements.

## Installation and integrity

Use the x64 per-user NSIS package on Windows 11. Install the [Microsoft WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) separately if missing. Setup checks registration and does not download the runtime. Development tools are unnecessary to run the package.

| File | Bytes | Authenticode |
| --- | ---: | --- |
| `NEXUS_1.0.0_x64-setup.exe` | 3,567,008 | NotSigned |

Compare the SHA-256 with this independently trusted build record before running setup.

```powershell
Get-FileHash .\NEXUS_1.0.0_x64-setup.exe -Algorithm SHA256
Get-AuthenticodeSignature .\NEXUS_1.0.0_x64-setup.exe
```

```text
3D627E0E9A5E0E19F95C8F5776FE39EA6A4369C932D635D227E435AAD8A7810C
```

The hash identifies these bytes. The unsigned package provides no authenticated publisher identity. SmartScreen or organizational policy may warn or block installation. Leave Windows protections enabled. Stop if blocked or if the hash differs. A rebuild can produce different bytes.

1. Quit NEXUS, including the tray process. Back up both [profile directories](WINDOWS-RC.md#data-and-privacy) separately while closed. Avoid a forced close if files are in use.
2. Run setup as an ordinary user. Keep the default per-user location. During an upgrade from v0.9.0 choose **Do not uninstall** and keep the same folder. Avoid concurrent launches, parallel installations or downgrades.
3. Start NEXUS from Start. Check the version, inspector, saved history and hotkey. Resolve hotkey collisions in Settings. For AI, follow [local model setup](WINDOWS-RC.md#optional-local-inference). Use an existing supported model or acquire one separately. No model or Ollama download occurs in setup.
4. To remove the app, quit and select NEXUS under Windows Settings → Apps → Installed apps. Leave **Delete the application data** unchecked to keep chats, settings, policies, audit records and backups for reinstallation. Selecting deletion can remove both profile directories. The destructive option was not tested.

## Compatibility and limits

- Observed on Windows 11 Pro x64 10.0.26300.10253 with WebView2 159.0.4402.78 and an existing local Ollama endpoint. New accounts shared the host runtime and network. Fresh machines, Windows 10, ARM64, other WebView2 versions and managed deployment remain unverified.
- Snapshot attachment is opt-in for one turn. Chat content and model replies can contain sensitive data. SQLite, backups and recovery copies are unencrypted. Local users with file access can alter audit history. Thread deletion does not remove backup copies, independent audit records or clipboard content.
- The Rust client uses fixed loopback with proxies and redirects disabled and filters remote models. The local daemon is a separate trust boundary. Its egress was not independently verified. No claim of full disconnected operation is made.
- Only fixed System32 catalog targets may be dispatched. The native prompt expires and defaults to denial. The host checks policy, expiry and target again before execution. A committed intent precedes dispatch. An unknown result blocks further launches for that session. A successful dispatch records process creation acceptance, not completion of the external app.
- GPU availability depends on the hardware and provider. A missing reading is distinct from zero. The installer mutex is session-scoped and checks a point in time. Vite reported a minified chunk over 500 kB. Existing M8 measurements remain historical observations.
- Before public distribution, review licensing and third-party notices, decide signing and reassess the deferred check and documented limitations.

## MVP acceptance matrix

**M1–M10 accepted for local use.** The user accepted the documented limitations and explicitly deferred packaged operation without Ollama. No unrestricted public distribution was approved. See [targeted follow-up evidence](../PROGRESS.md#final-packaged-follow-up) and [earlier milestones](../PROGRESS.md).

| Original gate | Evidence and disposition |
| --- | --- |
| M0 planning | Accepted baseline. Windows scope, stack and execution boundaries retained. |
| M1 desktop foundation | Passed build and installed launch. UI Automation found v1.0.0 and the composer. Prior native IPC and permission denial evidence retained. |
| M2 keyboard and desktop | Default and saved hotkey registration, release and user-observed palette passed. Normal tray exit and shell icon removal confirmed. Prior conflict and focus tests retained. |
| M3 live system monitoring | Installed CPU chart and snapshot verified. Reused accepted M3 hardware comparisons and M8 evidence after confirming unchanged sampler, display and relevant configuration. |
| M4 local persistence | Passed synthetic upgrade, database integrity, backup hash, shortcut and uninstall retention. Rust recovery, rollback and concurrency tests passed. |
| M5 Ollama | Local installed reply reported by operator. Transport tests passed. Installed check with the service absent deferred. |
| M6 assistant workflow | Passed targeted checks. Nonempty snapshot answer survived reinstall, an in-flight turn recovered as interrupted in SQLite and UI, and thread deletion persisted. Forced interruption is distinct from pressing Stop. Retained prior cancellation evidence. |
| M7 controlled operations | Operator-approved launch previously verified. Packaged native Deny and disabled policy now verified with matching audit outcomes and no dispatch. |
| M8 integration | Accepted historical measurements and manual checks reused. No new performance or soak claims. |
| M9 installation | Interactive setup, upgrade and removal verified. Silent reinstall restored synthetic data and shortcut. Follow-up confirmed the visible composer and reopened the saved conversation. |
| M10 final verification | Locked suite passed. Two earlier incomplete packaged runs were followed by a successful targeted run. Installed operation without Ollama was explicitly deferred. |

### Four M9 deferrals

| Check | v1.0.0 result |
| --- | --- |
| Without Ollama | **Deferred, unverified.** The shared host had an active endpoint. A second Windows profile cannot isolate loopback. |
| Installed chat and rendered UI | Passed. Operator verified the reply. Follow-up verified completed answer persistence, interruption recovery, deletion and rendering after reinstall. |
| Interactive installer screens | Passed for exercised paths. Real wizard controls were operated programmatically, including in-place upgrade and unchecked data removal. No assessment of every visual detail or alternative branch. |
| Graceful tray shutdown and visual cleanup | Passed with operator participation. Exit code 0, shell icon rectangle removed, no remaining windows and hotkey released. Forced fixture exits in other runs excluded. |

### Deferred verification

The installed no-Ollama check requires an isolated Windows environment with WebView2 and no listener on loopback port 11434. Confirm unavailable status, working navigation, monitoring, history and palette, disabled generation and no automatic downloads. The unavailable-service regression tests passed against isolated loopback endpoints. They do not establish installed UI behavior. Fully disconnected operation and fresh-machine compatibility remain unverified limitations.
