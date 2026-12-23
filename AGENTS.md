# Working on NEXUS

These instructions apply to the whole repository. Start with [progress](PROGRESS.md), the active gate in [the roadmap](ROADMAP.md) and [the architecture](ARCHITECTURE.md). Keep the planning phase separate from the implementation phase.

## Work in verifiable increments

- Pick the smallest change that satisfies one acceptance case. Preserve unrelated work and inspect the diff before handing it off. Keep commits focused.
- Update PROGRESS.md with the date, scope, exact checks, results, skipped checks, blockers and next step. Label proposals and measurements separately. Change ROADMAP.md when scope moves. Record changed boundaries and their consequences in ARCHITECTURE.md.
- Prefer the existing Rust host and React client. Add a dependency only for a concrete requirement. Use pnpm, commit pnpm-lock.yaml and Cargo.lock with the first manifests, and use frozen or locked installs thereafter. Avoid machine-wide tooling requirements.
- Keep strict TypeScript, typed Rust errors and a narrow, versioned IPC contract. Validate all external input in Rust. Keep blocking calls off the UI and async runtime threads. Give background work bounded queues and a shutdown path.
- Keep production screens tied to live data. Show loading, unsupported, stale, denied and retry states distinctly. Fixtures belong in tests. Preserve keyboard access, visible focus, contrast and reduced motion.

## Protect the user

- Run as a standard user. Keep Windows actions, database access and model transport inside Rust. Deny unlisted commands and targets. Never accept executable paths, arguments, scripts or arbitrary URLs from the webview or a model.
- Require explicit native confirmation for each sensitive operation. Verify the exact target again before execution. If authorization or the durable pre-action record fails, execute nothing. Cover denial, cancellation, replay, expiry and failure in tests.
- Treat model output, clipboard content, screenshots and pasted text as untrusted data. Never interpret them as commands or raw HTML. Never enable cloud fallback, background capture or silent downloads.
- Keep secrets, signing material, personal files and runtime databases out of Git. Keep message content and identifiers that reveal the user out of diagnostics. Use synthetic test inputs and disposable app data.

## Verification

Until the first scaffold exists, check Markdown links, tracking rules and Git whitespace. Never imply application tests ran in this phase.

Once manifests exist, define and document these gates with the scaffold. Run from the repository root unless stated otherwise.

- UI changes require `pnpm lint`, `pnpm typecheck`, `pnpm test` in non-watch mode and `pnpm build`.
- Native changes require `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` from `src-tauri/`.
- Contract changes require both suites plus an actual desktop round trip. Changes to Windows behavior require the relevant [native checks](tests/README.md). Browser tests alone cannot verify a hotkey, native prompt or installer.
- Before release, reproduce the Windows build from lockfiles, run installation and offline checks, record the artifact checksum and state signing status. Never publish or push without explicit authorization.
