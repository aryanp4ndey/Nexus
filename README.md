# NEXUS

A local-first Windows desktop assistant for inspecting system load, asking a local model for help and opening approved applications from the keyboard.

**v1.0.0 · Accepted local Windows MVP** · Press **Ctrl+Alt+Space** while NEXUS is running. Monitor local resources, chat with an installed Ollama model and review requests to open Calculator or Notepad. [Release notes, setup and retention](docs/RELEASE-1.0.0.md) · [Verification evidence](PROGRESS.md)

All ten MVP milestones are accepted for local use. Installed operation without Ollama is deferred because the shared service could not be isolated safely. The unavailable-service regression tests passed. Fully disconnected operation and fresh-machine compatibility remain unverified. The installer is unsigned and local SQLite data and backups are unencrypted. Public distribution is outside this acceptance.

## Keyboard and tray

| Control | Behavior |
| --- | --- |
| Ctrl+Alt+Space | Toggle the floating palette from a Windows application |
| Type, ↑, ↓, Enter | Filter by title, category or keyword. Move through available commands and run a selection |
| Escape | Dismiss and attempt to return focus to the previous window |
| Switch to another window | Dismiss without reclaiming focus |
| Commands | Open the palette from the workspace, even during a hotkey conflict |
| Close or Alt+F4 on the workspace | Hide to tray when the icon is available. Without a tray the application exits |
| Tray or title-bar menu | Show NEXUS, open the palette, open Settings or quit the process |

Settings offers Ctrl+Alt, Ctrl+Shift or Alt+Shift with Space or A–Z. Choose **Apply** to register and save a shortcut. If another application owns it, choose a different combination or release it and retry. A failed replacement preserves the prior working binding. The shortcut alone is stored in the per-user app configuration directory in `palette-shortcut.txt`. Starting NEXUS again restores the existing workspace.

## Run on Windows

Use PowerShell in the repository root with the prerequisites below.

```powershell
pnpm install --frozen-lockfile
pnpm desktop
```

The development command starts Vite on `127.0.0.1:1420` and opens the workspace. Keep this port free. Choose **Quit NEXUS** from the tray or title-bar menu to end the development session. Quit a running release build before launching the development build. `pnpm dev` alone provides a browser preview without the native bridge.

Use the panel buttons to collapse navigation or the inspector. Refresh reads the current process details. In Settings, run the window access check. A successful result means the host denied the forbidden title read. Drafts are session-only. SQLite saves chats, settings, app policies and action audit events under the current Windows profile. The database and backups are **unencrypted**. Deleting a conversation does not erase separate audit events or backup copies. Copying a draft writes it to the Windows clipboard, which can outlive NEXUS.

## Verify and package

```powershell
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
Push-Location src-tauri
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
Pop-Location
pnpm installer
```

`pnpm build` produces web assets only. The installer command rebuilds those assets and produces the Windows executable in `src-tauri/target/release/` and a per-user NSIS setup executable in `src-tauri/target/release/bundle/nsis/`. The first build needs network access for uncached dependencies and packaging tools. The installer requires WebView2 to be installed separately. See the [acceptance matrix and limitations](docs/RELEASE-1.0.0.md#mvp-acceptance-matrix) before relying on this build.

## MVP scope

Use the floating palette to open the workspace, inspect a resource spike or start a conversation. Attach a one-time summary of the metrics to ask the selected local model a question. Review every app launch in a separate native prompt and inspect its outcome in Activity.

NEXUS connects only to the local Ollama service at `127.0.0.1:11434` and does not pull models. Start Ollama with a local completion model installed and choose **Refresh models**. Tool-capable models can propose a launch. A separate native prompt is required before each dispatch. Without Ollama the palette, monitoring and stored history remain available. The design has no mandatory account or paid API.

| Ten-day target | Scope |
| --- | --- |
| Windows 11 x64 | Tauri 2 workspace and native palette, global shortcut, tray and a per-user setup executable |
| System | CPU, memory, drive capacity, network throughput and NVIDIA GPU utilization and VRAM where supported |
| Assistant | Stream and stop local Ollama replies, choose an installed model, revisit or delete SQLite-backed conversations |
| Actions | A small fixed catalog, per-app disable controls, native confirmation for each launch and a local audit trail |

Voice, screen capture, semantic memory, workflow execution, arbitrary shell commands and terminal access are outside the release commitment. [Roadmap](ROADMAP.md) explains the order and what to cut if time runs short.

## Development baseline

Target Windows 11 x64 with Visual Studio C++ tools, Windows SDK, WebView2, stable Rust MSVC with rustfmt and Clippy, Node 22.19.0 and pnpm 11.10.0. The desktop preview runs without Ollama or a GPU. See the [machine report and reproducible checks](docs/ENVIRONMENT.md).

React, strict TypeScript, Tailwind CSS and Motion render the workspace. Rust owns native status and Tauri enforces window permissions. Both dependency graphs are locked. The [Windows workflow](.github/workflows/windows.yml) runs on pushes and pull requests when GitHub Actions is enabled.

## Project guide

| Location | What to look for |
| --- | --- |
| [Architecture](ARCHITECTURE.md) | Boundaries, data flow, security, trade-offs and interaction design |
| [Milestones](ROADMAP.md) | Daily deliverables and acceptance gates |
| [Progress](PROGRESS.md) | Verified results, gaps and next work |
| [Engineering instructions](AGENTS.md) | Rules for contributors and coding agents |
| [Frontend](src/README.md) · [Native host](src-tauri/README.md) | Current and planned module ownership |
| [Acceptance tests](tests/README.md) | Repeatable checks and future gates |

The repository is local. Choose a license, review third-party notices and decide on signing before public distribution.
