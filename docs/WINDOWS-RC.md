# NEXUS v0.9.0 · Windows release candidate

Historical M9 evidence. See the [v1.0.0 verification record](RELEASE-1.0.0.md#mvp-acceptance-matrix) for current status. For local testing on Windows 11 x64. Silent installation, upgrade and removal passed on two temporary accounts. M9 closed with four checks deferred to M10. The [evidence ledger](../PROGRESS.md#m9-windows-release-candidate) records the build environment, checksum and test scope.

## Before setup

- Use an ordinary Windows account. The per-user NSIS package includes the desktop application. It does not bundle development tools, Ollama, models or WebView2.
- An installed [Microsoft WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) is required. The candidate checks the registered version before setup. If it is absent, install or repair the runtime through an approved channel before retrying. A registry entry alone cannot verify runtime health. The older v0.8.0 setup can download a runtime if missing, so confirm it is present before testing either version.
- Compare the SHA-256 below with the trusted build record. The candidate is unsigned. A matching hash checks file identity without establishing publisher identity. If Windows or organizational policy blocks setup, stop and record the warning. Leave SmartScreen, antivirus and policy settings intact.

```powershell
Get-FileHash .\NEXUS_0.9.0_x64-setup.exe -Algorithm SHA256
Get-AuthenticodeSignature .\NEXUS_0.9.0_x64-setup.exe | Select-Object Status
```

| Installer | SHA-256 |
| --- | --- |
| v0.8.0 upgrade baseline | `D7C702ED8DC5155F6485AE907B4C7B2375D19C1BA01C140EEF855E613A45FB05` |
| v0.9.0 candidate | `7802C78CE1633DA286B26B6B3FAA8EEBA8ACA4EA7747483DF3B5C1913C013056` |

## Install, upgrade and remove

1. Choose **Quit NEXUS** in the tray or title-bar menu. Closing the workspace normally hides it. The candidate checks the same-session application mutex before maintenance. If a process or file is still in use, cancel setup and resolve the conflict normally. Never approve a forced shutdown. Use the interactive installer for this candidate.
2. Run the verified setup file. Keep the default per-user location, normally `%LOCALAPPDATA%\NEXUS`. For a v0.8.0 upgrade choose the option that continues **without uninstalling** and keep the same location. Avoid downgrades and parallel installations sharing a profile.
3. Launch NEXUS and check the inspector for version 0.9.0 and **Release**. Verify the shortcut, Settings and Activity. A second launch should restore the same workspace.
4. To uninstall, quit first and use **Settings → Apps → Installed apps → NEXUS → Uninstall**. Leave **Delete the application data** unchecked to retain local data. Selecting it explicitly requests removal of both profile directories below, including local backups. Do not use the deletion option during acceptance.

### Data and privacy

The identifier remains `dev.nexus.workspace`. The v0.8.0 and v0.9.0 storage schema is version 1. Before an upgrade, keep an independent copy of the following directories in a safe location while NEXUS is fully closed.

| Location | Contents |
| --- | --- |
| `%LOCALAPPDATA%\dev.nexus.workspace` | `nexus.db`, any SQLite sidecars, `backups`, recovery files and WebView2 data |
| `%APPDATA%\dev.nexus.workspace` | `palette-shortcut.txt` when a custom shortcut has been saved |

The database contains conversations, preferences, app policies and Activity records. SQLite files and backups are unencrypted. Unsaved drafts are session-only. Restore remains unavailable to the webviews. If data appears missing, quit and preserve the original files before investigating. Avoid overwriting them or sharing the profile in a bug report.

## Optional local inference

Without Ollama, use monitoring, history, the command palette and Settings. Chat requires a local completion model. If desired, follow the [Ollama Windows guide](https://docs.ollama.com/windows). Check installed models with [`ollama ls`](https://docs.ollama.com/cli). Choose a model that fits the computer and review its license and size before acquiring it separately.

Start the local service on `127.0.0.1:11434`, choose **Refresh models**, then select an installed completion model. NEXUS rejects remote-backed models and does not download weights. A model with tool support is required for app proposals. Each launch still needs native approval. A missing GPU reading does not prevent desktop use.

## T9 manual acceptance

The [silent run](../PROGRESS.md#t9-silent-installation-evidence--2026-12-24) covered package registration, responsive windows, database creation, running-instance refusals, synthetic data preservation, shortcut registration and removal. The table retains the full acceptance procedure. Silent mode skips wizard pages. Direct database seeding does not exercise in-app editing or chat. Check rendered screens, tray quit, palette and live inference separately. The shared Ollama endpoint stayed active during this run.

Use two disposable Windows profiles or two independent clean VM snapshots. Use only synthetic data. Never run these checks against your normal Windows account. Record Windows build, architecture, WebView2 version, installed NEXUS version and pass/fail for each case. Keep personal paths and conversations out of reports.

| Case | Steps and expected evidence |
| --- | --- |
| A · Clean install | With no previous NEXUS data, install v0.9.0. Launch from Start without developer tools. Confirm version, responsive inspector, tray, palette, close and relaunch. Record any installer warnings. |
| A · Service absent | On a test system without an active Ollama endpoint, confirm an unavailable indication, no automatic downloads, working navigation and live metrics. If a service is shared with another user, leave it running and use an isolated machine for this case. |
| A · Running instance | With NEXUS hidden in the tray, start setup again. Expect a quit instruction and no forced termination. Check the original app is still usable, then quit normally. Repeat with uninstall. Cancel any force-close prompt. |
| B · Seed v0.8.0 | Install the preserved v0.8.0 package with WebView2 present. Using an existing local model, send a synthetic message and rename the thread. Change reduced motion, a shortcut and model selection. Disable Calculator, confirm the policy event in Activity and create a backup. Quit. Note the backup name and SHA-256. |
| B · Upgrade | Upgrade in place to v0.9.0. Confirm the saved thread and answer, preferences, shortcut, disabled policy, historical Activity and unchanged backup hash. Verify no action replay. With the local model available, stream a new reply, stop it, restart and check interrupted history. |
| B · Remove and reinstall | Quit and uninstall with data deletion unchecked. Confirm no app process, orphaned tray entry, active hotkey, program shortcut or Installed apps entry remains. Check both data directories and backup hash. Reinstall v0.9.0 and verify the same synthetic records. |

The user accepted the scripted lifecycle and explicitly deferred four cases to M10. Installed operation without Ollama, installed chat and rendered UI, interactive installer screens, and graceful packaged tray shutdown and visual cleanup are unverified. Retain the full procedure above for final verification. A new profile on an existing computer shares installed runtimes and system software. Only a separate clean-machine test can establish fresh-machine compatibility.
