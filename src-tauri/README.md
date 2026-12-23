# Native host

Planned Tauri application root. Start with one Rust crate. Keep domain decisions testable without a WebView2 runtime.

| Future path | Owner |
| --- | --- |
| `src/lib.rs` | Wire dependencies, lifecycle, one window and cancellation |
| `src/ipc/` | Request validation, scoped replies and public error types |
| `src/monitor/` | Sampling, counters, units and optional NVML adapter |
| `src/chat/` | Local model catalog, inference transport, streaming and context limits |
| `src/actions/` | Target catalog, permissions, single-use approval and audit ordering |
| `src/platform/` | Windows adapters for focus, shortcuts, native dialogs and process launch |
| `src/storage/` and `migrations/` | Database worker, queries and ordered schema upgrades |
| `capabilities/` | Explicit permissions for the packaged window |
| `tests/` | Public Rust integration tests with temporary storage |

Use small interfaces for time, OS actions, model transport and storage failures. Only platform adapters should require live device access. See [acceptance cases](../tests/README.md).
