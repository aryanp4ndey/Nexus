# NEXUS

A local-first Windows desktop assistant for inspecting system load, asking a local model for help and opening approved applications from the keyboard.

**Planning complete · No runnable build yet.** The repository contains the design, environment assessment and acceptance plan. The first implementation milestone will establish a buildable Windows shell. See [progress and evidence](PROGRESS.md) before relying on any feature.

## The first release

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

Target Windows 11 x64 with Visual Studio C++ tools, Windows SDK, WebView2, stable Rust MSVC, Node 22.12+ on the 22.x line and pnpm 11. Use a separately installed Ollama with a local chat model for AI tests. GPU hardware is optional. See the [machine report and reproducible checks](docs/ENVIRONMENT.md).

React and strict TypeScript will render the interface. Rust will own access to Windows, the local database and Ollama. Dependencies and lockfiles will arrive with the first build. There are no install, dev or test scripts yet.

## Project guide

| Location | What to look for |
| --- | --- |
| [Architecture](ARCHITECTURE.md) | Boundaries, data flow, security, trade-offs and interaction design |
| [Milestones](ROADMAP.md) | Daily deliverables and acceptance gates |
| [Progress](PROGRESS.md) | Verified results, gaps and next work |
| [Engineering instructions](AGENTS.md) | Rules for contributors and coding agents |
| [Frontend](src/README.md) · [Native host](src-tauri/README.md) | Planned module ownership |
| [Acceptance tests](tests/README.md) | Repeatable checks for a future build |

The repository is local. Choose a license, review third-party notices and decide on signing before public distribution.
