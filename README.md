# NEXUS

A local-first Windows desktop assistant for inspecting system load, asking a local model for help and opening approved applications from the keyboard.

**v0.1.0 · Desktop foundation preview** — A working Tauri 2 shell for Windows 11 x64. The inspector reads real host information from Rust. The Assistant lets you draft and copy text locally. AI responses, live resource monitoring, storage, shortcuts and launch actions are still planned. See [verification evidence](PROGRESS.md).

## Run on Windows

Use PowerShell in the repository root with the prerequisites below.

```powershell
pnpm install --frozen-lockfile
pnpm desktop
```

The development command starts Vite on `127.0.0.1:1420` and opens the native window. Keep this port free. Closing the window ends the development session. Running `pnpm dev` alone provides a browser preview without the native bridge.

Use the panel buttons to collapse navigation or the inspector. Refresh reads the current process details. In Settings, run the window access check. A successful result means the host denied the forbidden title read. Activity lists this session's checks. Closing or reloading clears drafts, preferences and activity. Copying a draft writes it to the Windows clipboard, which can outlive NEXUS.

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

`pnpm build` produces web assets only. The installer command rebuilds those assets and produces the Windows executable in `src-tauri/target/release/` and a per-user NSIS setup executable in `src-tauri/target/release/bundle/nsis/`. The first build needs network access for uncached dependencies and packaging tools. This preview is unsigned. Installation on a clean machine is pending.

## Planned MVP

Press a global shortcut to bring up a compact command palette. Search for an app, inspect a resource spike or start a conversation. Expand the same window to read a thread and compare current resource usage. Attach a one-time summary of the metrics to ask the selected local model a question. Review every launch in a separate native prompt and inspect its outcome in Activity.

The palette, live readings, saved threads and approved launches should remain available when Ollama is offline. The design has no mandatory account or paid API.

| Ten-day target | Scope |
| --- | --- |
| Windows 11 x64 | One Tauri 2 window, global shortcut, keyboard navigation and a per-user setup executable |
| System | CPU, memory, drive capacity, network throughput and NVIDIA GPU utilization and VRAM where supported |
| Assistant | Stream and stop local Ollama replies, choose an installed model, revisit or delete SQLite-backed conversations |
| Actions | A small fixed catalog, per-app disable controls, native confirmation for each launch and a local audit trail |

Voice, screen capture, semantic memory, workflow execution, model-proposed actions and terminal access are outside the release commitment. [Roadmap](ROADMAP.md) explains the order and what to cut if time runs short.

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
