# Windows development assessment

Measured on 2026-12-23, local time UTC+05:30. This is one development machine. These observations do not establish minimum requirements or compatibility across Windows releases.

## Starting point

The selected workspace contained zero entries, including hidden files. Git reported no enclosing repository. No existing source, manifests, lockfiles, automation, tests, license or repository instructions were present. Git was initialized locally on `main`. No remote was configured.

| Device or runtime | Observed | Consequence |
| --- | --- | --- |
| OS | Windows 11 Pro x64, registry 26H2, build 26300.10253 | Test on a second clean Windows 11 x64 environment before claiming portability |
| CPU | Intel Core i7-14700F, 20 cores, 28 logical processors | Use background workers. Measure idle cost on the actual build |
| Memory | 32 GiB installed, about 18.5 GiB free at inspection | Start with one inference request at a time |
| GPU | GeForce RTX 5060 Ti, driver 610.88, 16,311 MiB reported, 15,204 MiB free at sampling | NVIDIA-first monitoring is testable here. System NVML DLL present. Native adapter untested |
| Storage | One NVMe SSD, about 50.2 GiB free on C and 151.6 GiB on D | Keep builds on D. Watch caches on C during packaging |
| Display | 2560 × 1080 active | Add smaller viewport, DPI and keyboard checks |

Disk and memory readings fluctuate. No sustained load, thermal, microphone or screen-capture tests ran.

## Toolchain and gaps

| Area | Evidence | Decision |
| --- | --- | --- |
| Shell and Git | PowerShell 7.7.0, Git 2.50.0.windows.1, local commit identity available | Keep PowerShell instructions and LF text files |
| JS | Node 22.19.0, npm 10.9.3, pnpm 11.10.0 | Node satisfies the [Vite guide](https://vite.dev/guide/) baseline. Pin pnpm and verify the chosen template's engine constraints in M1 |
| Native | Rust and Cargo 1.97.1, stable x86_64-pc-windows-msvc, x64 and i686 targets, rustfmt and Clippy installed | Temporary x64 Rust program compiled, linked, ran and printed `msvc-x64-ok` |
| Windows build | VS Community 2022 17.14.36717.8, MSVC 14.44.35207 x64 compiler and linker, Windows SDK 10.0.26100.0, x64 kernel32.lib and SignTool present | Normal shell lacked cl and link on PATH. Rust located its linker. C++ dependency compilation remains untested |
| Webview | WebView2 Runtime 159.0.4402.78 in registry and on disk | [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/) appear present. A real webview launch is an M1 gate |
| Tauri and UI | No global Tauri CLI on PATH, cached Tauri 2.11.5 crate sources, no project dependencies | Add project-local CLI 2, Tauri API, React, TypeScript, Vite, Tailwind, Motion, test tooling and Rust dependencies in M1 or when first used. Cache contents do not resolve versions |
| Packaging | No makensis or WiX candle on PATH. No default per-user Tauri bundler cache found | Attempt [NSIS packaging](https://v2.tauri.app/distribute/windows-installer/) on day 1. Verify build-tool downloads, WebView2 prerequisite handling and signing separately. WiX is outside the target |
| Database | No sqlite3 executable on PATH | Plan bundled SQLite via rusqlite. Verify compilation and migrations without a system CLI |
| Optional | Python 3.12.10, uv 0.12.7, CMake 4.2.3 from MinGW, VS Code command available | No Python sidecar. Avoid mixing MinGW and MSVC. Check generator selection if a native dependency needs CMake |

No project packages were installed or fetched. Registry access, the full dependency graph, bundling, certificate availability and a clean test machine remain unverified. No confirmed missing machine-wide prerequisite prevents starting M1.

## Ollama

The restricted shell could not query CIM or connect to the service. Approved host checks verified hardware and the listener on `127.0.0.1:11434`, client and server 0.40.25, six entries in `/api/tags` and zero loaded models initially in `/api/ps`. The table uses approximate local layer sizes. Capability labels come from `/api/show` where queried.

| Installed tag | GiB | Observed capability or check |
| --- | ---: | --- |
| qwen3.5:4b | 3.16 | Completion, vision, tools, thinking. Text response verified |
| qwen3.5:2b | 2.55 | Inventory only |
| qwen3.5:0.8b | 0.96 | Inventory only |
| qwen3:14b | 8.64 | Completion, tools, thinking. Metadata only |
| gemma4:12b | 7.04 | Completion, vision, audio, tools, thinking. Metadata only |
| nomic-embed-text:latest | 0.26 | Inventory only. Exclude embeddings from chat |

### Inference observations

Three synthetic [chat requests](https://docs.ollama.com/api/chat) to `qwen3.5:4b` with streaming on, thinking off, 4096 context, maximum 12 generated tokens and temperature zero each returned HTTP 200, `READY` and a terminal done record. The first prompt asked for only the word READY. The next two included a trial number.

| Trial | Server load | Server total | Client time to first content |
| --- | ---: | ---: | ---: |
| Initial, no model resident | 38,452 ms | 54,674 ms | Not instrumented |
| Later request | 2,988 ms | 3,082 ms | 3,096 ms |
| Immediate repeat | 2 ms | 51 ms | 42 ms |

After the initial request, `/api/ps` reported both size and VRAM allocation as 3,133,302,373 bytes with 4096 context. Favor this model for the first integration test. The timings justify a cancellable wait state. They do not predict normal chat latency, quantify throughput or establish why the first run was slow. No vision, tool calling or quality evaluation ran.

The probe used loopback with proxies and redirects disabled. The inspected environment did not report `OLLAMA_NO_CLOUD=1` and the default user server.json was absent. Server-wide cloud isolation remains unverified. No configuration was changed. For strict local use, verify [Ollama local-only mode](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features) and repeat with external networking disabled.

## Repeat selected checks

Run in a normal PowerShell session. The last two commands require a running local server. The GPU query requires NVIDIA tooling.

```powershell
Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, OSArchitecture
Get-CimInstance Win32_Processor | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors
Get-CimInstance Win32_PhysicalMemory | Measure-Object Capacity -Sum
Get-PSDrive -PSProvider FileSystem | Select-Object Name, Free
nvidia-smi --query-gpu=name,driver_version,memory.total,memory.free --format=csv
git --version
node --version
pnpm.cmd --version
rustup show
rustc -Vv
cargo -V
& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationVersion
Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\*' | Where-Object name -Match 'WebView' | Select-Object name, pv
Invoke-RestMethod -Uri 'http://127.0.0.1:11434/api/version' -NoProxy -MaximumRedirection 0 -TimeoutSec 5
(Invoke-RestMethod -Uri 'http://127.0.0.1:11434/api/tags' -NoProxy -MaximumRedirection 0 -TimeoutSec 5).models | Select-Object name, size
```
