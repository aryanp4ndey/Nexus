# Ten-day delivery plan

The ten days start with implementation. M0 covers the requested planning pass. Each day assumes one focused developer on Windows x64 with an existing local model. Timeboxes are estimates. Record actual results in [PROGRESS.md](PROGRESS.md). Only passing evidence closes a gate.

**M1–M10 accepted for the local v1.0.0 MVP on 24 December 2026.** The user explicitly deferred the installed no-Ollama check because safe isolation was unavailable. That check remains unverified. The [acceptance matrix](docs/RELEASE-1.0.0.md#mvp-acceptance-matrix) records the four M9 outcomes and local-use limitations. Public distribution has not been approved.

## Release promise

Summon NEXUS, inspect live load, ask a local model about an explicitly attached snapshot, stop or revisit the answer, then approve or decline a known application launch and review its audit trail. Repeat the non-AI paths with Ollama unavailable. Install on a clean Windows 11 x64 profile.

## Milestones

| Gate | Day | Deliverable | Independent acceptance evidence |
| --- | ---: | --- | --- |
| M0 | Before build | Local repository, device inventory, boundaries and plan | Documentation checks, Rust link probe and local Ollama observations in the [assessment](docs/ENVIRONMENT.md) |
| M1 | 1 | Scaffold Tauri 2, React, strict TS and tokens. Pin dependencies and lockfiles. Add Windows CI, one typed status round trip and try NSIS | From a fresh checkout run frontend and Rust checks. Launch a real webview, reject an unlisted command and record setup artifact or packaging blocker. T1 |
| M2 | 2 | Compact and expanded window, focus, tray recovery, global shortcut, deterministic local search | Unit-test ranking and keyboard behavior. Verify real global focus, conflict and Quit. T2 |
| M3 | 3 | CPU, memory, storage, network and optional NVIDIA sampling, live inspector | Test counter arithmetic with a fake clock. Compare real readings to Windows and NVIDIA tools. T3 |
| M4 | 4 | SQLite worker, schema, migrations, history, policy and audit repositories | Run temporary database tests with no UI or Ollama. Verify upgrade, rollback, deletion and pending recovery. T4 |
| M5 | 5 | Local model discovery, streaming transport and cancellation | Feed fragmented, malformed and delayed streams to the adapter. Run one real local generation and one stop. T5 |
| M6 | 6 | Connect chat, history and reviewed system snapshot to the workspace | Verify context and snapshot boundaries with a recording test transport. Restart, revisit and delete a real thread. T6 |
| M7 | 7 | Fixed app catalog, native prompts, policy, launch adapter and Activity view | Inject a fake launcher first. Then verify real deny and approved launch on Windows with audit evidence. T7 |
| M8 | 8 | Integrate the complete path, refine visual and keyboard behavior, freeze features | Exercise degraded states, DPI, reduced motion, release-build idle behavior and simultaneous streaming and sampling. T8 |
| M9 | 9 | Build per-user NSIS release candidate, validate installation and document support | Use a disposable clean profile or VM. Repeat core path with and without Ollama. Check uninstall and rebuild. T9 |
| M10 | 10 | Fix regressions, rerun gates, capture evidence and write release notes | Reproduce from lockfiles, report open defects, artifact hash, signing status and final test matrix. T10 |

See [acceptance cases](tests/README.md) for the procedures. M1 establishes the harness. M2, M3, M4 and M5 can each be tested in isolation. M6 combines M2–M5. M7 requires storage and the palette but has no model dependency. M8–M10 validate the assembled application.

## Risk and scope control

- **Day 1** identifies build downloads, WebView2 assumptions and access to a second test profile. Resolve packaging failures before visual refinements. If the build is unsigned, label it clearly and do not claim a trusted publisher.
- **Day 3** limits GPU work to the detected NVIDIA adapter. If the integration fails, ship the unavailable state and document the scope reduction. Do not approximate GPU load.
- **Day 6** protects the working chat path. Cut chart history, secondary controls and advanced model preferences before dropping cancellation, persistence or error recovery. Reduce the snapshot to a reviewed plain-text summary if necessary.
- **Day 7** limits launches to one target if required. Remove launching from the candidate if confirmation or audit ordering cannot be proven. Mark the corresponding release promise unmet.
- **Day 8 onward** reserves time for defects and packaging. No new integrations. A failing privacy, data-loss or authorization test blocks release. Missing clean-install evidence leaves a release candidate unverified.

## After the ten-day target

### Committed post-MVP product requirements

These capabilities define NEXUS's long-term identity as a JARVIS-inspired personal desktop AI assistant and are committed post-MVP product requirements (not implemented during M1–M10):

- Automatic multilingual detection and same-language responses.
- Natural Hindi, English and Hinglish code-switching.
- Real-time bidirectional voice conversations.
- Wake-word activation and interruptible speech.
- Permission-controlled live screen awareness and visual understanding.
- Context-aware computer and application control.
- Persistent intelligent memory.
- Proactive assistance and user-approved automation.
- Local-first processing, privacy controls and auditability.

### Phased post-MVP rollout

| Priority | Extension | Entry condition |
| --- | --- | --- |
| 1 | On-demand screenshot understanding | Local vision probe, window selection, preview, explicit send and in-memory disposal tests |
| 2 | Local TTS and push-to-talk dictation | Verify offline voices and recognition, visible microphone state, cancellation and transcript review |
| 3 | Opt-in persistent facts and retrieval | Provenance, inspect/edit/delete flows and isolation tests before embeddings |
| 4 | Declarative workflows and model suggestions | Catalog-only proposals, previews, per-step consent, audit and bounded execution |
| 5 | Developer tools and terminal integration | Separate risk review, workspace boundaries, process limits and secret handling |
| 6 | Wider GPU support and distribution | Additional hardware test matrix, signing strategy and upgrade validation |

## Phase II · JARVIS evolution (`P1–P7`)

The M1–M10 MVP roadmap above is complete and preserved as historical documentation. Phase II evolves NEXUS across seven security-gated milestones enforcing all nine committed post-MVP requirements:

| Gate | Milestone | Scope | Privacy & security gate |
| --- | --- | --- | --- |
| P1 | Voice Intelligence | **Conditionally accepted for private local use** — Native WASAPI/CPAL capture & streaming playback, Rubato resampling, Silero VAD v5 ONNX, in-process `WhisperCudaStt` (`b5907`), `EspeakPhonemizer` (GPLv3 eval-only) + `Kokoro-82M` incremental clause TTS, half-duplex & `Stop`/thread-switch cancellation (see `PROGRESS.md` for P1 latency/licensing/naturalness limits) | Explicit mic trigger, visible recording/speaking indicator, bounded buffers/queues, zero raw audio persisted, main-window-only voice IPC |
| P2 | Real-Time Conversation | Opt-in local wake word, interruptible TTS (barge-in), duplex turn-taking | Hardware/software mute kill-switch, rate-limited wake triggers, local-only wake engine |
| P3 | Visual Intelligence | Permission-controlled window/screen capture, preview-before-send, local VLM | Per-capture consent, window exclusion, immediate in-memory image disposal |
| P4 | Intelligent Memory | Hybrid local memory (SQLite FTS5 + local embeddings), opt-in fact extraction | Provenance links, inspect/edit/delete controls, encryption-at-rest evaluation |
| P5 | Advanced Computer Control | Expanded typed catalog, bounded multi-step plans | Per-step/plan native confirmation, fail-closed audit, no arbitrary shell |
| P6 | Proactive Intelligence | Reminders, anomaly nudges, user-approved automations | Quiet hours, cooldowns, opt-in triggers, full suggestion/action audit |
| P7 | Unified JARVIS Experience | End-to-end voice + vision + memory + control, Core reactivity, hardening | Full Phase II threat-model audit, signing strategy, clean-machine checks |

Select a source license with the owner and review dependency, icon, font and model redistribution terms before publication. Distribute no third-party model weights with NEXUS.
