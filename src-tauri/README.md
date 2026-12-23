# Native host

One Rust crate. `src/lib.rs` creates the window and enforces navigation policy, `src/ipc/mod.rs` validates the protocol, and `src/runtime.rs` reads the host. `build.rs` declares app commands for permission generation. Review changes to `capabilities/desktop.json` explicitly.

After an intentional Rust contract change, regenerate TypeScript in PowerShell from this directory. Review the generated diff and run both test suites.

```powershell
$env:NEXUS_WRITE_BINDINGS = '1'
try { cargo test --locked bindings_match } finally { $env:NEXUS_WRITE_BINDINGS = $null }
```

The normal test runs in comparison mode. Future modules should remain testable without WebView2.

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
