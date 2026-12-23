# Desktop interface

Planned Vite source root. Keep one React tree with compact and expanded layouts. Use a single typed IPC entry point.

| Future path | Owner |
| --- | --- |
| `app/` | Window mode, focus restoration, error boundary and top-level navigation |
| `features/palette/` | Search, deterministic ranking and keyboard selection |
| `features/chat/` | Composer, thread list, streaming state and optional metrics attachment |
| `features/system/` | Accessible current readings and bounded history plots |
| `features/activity/` | Permissions, audit entries and retry guidance |
| `shared/ipc/` | Rust-derived payload types, command wrappers, scoped streams and cleanup |
| `shared/ui/` | Tokens, typography, key hints, focus styles and motion settings |

Keep feature tests beside their components. Use synthetic transports in tests only. A missing host must render a clear unavailable state. See [architecture](../ARCHITECTURE.md).
