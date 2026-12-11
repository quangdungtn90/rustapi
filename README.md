<div align="center">

# ⚡ RustAPI

**A 3 MB, 100% offline-first native Desktop API Client built with Rust, Tauri 2, Vue 3, and SQLite.**

*No forced logins. No cloud sync. No telemetry. No Electron bloat.*

[![Latest Release](https://img.shields.io/github/v/release/quangdungtn90/rustapi?style=flat-square&color=3b82f6)](https://github.com/quangdungtn90/rustapi/releases/latest)
[![Build Status](https://img.shields.io/github/actions/workflow/status/quangdungtn90/rustapi/release.yml?style=flat-square&label=CI%20Build)](https://github.com/quangdungtn90/rustapi/actions)
[![License: MIT](https://img.shields.io/badge/License-MIT-22c55e?style=flat-square)](LICENSE)
[![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-6366f1?style=flat-square)](https://github.com/quangdungtn90/rustapi/releases)
[![Downloads](https://img.shields.io/github/downloads/quangdungtn90/rustapi/total?style=flat-square&color=f59e0b)](https://github.com/quangdungtn90/rustapi/releases)

**[Download Latest Release](https://github.com/quangdungtn90/rustapi/releases/latest)** · **[Hướng dẫn sử dụng (Tiếng Việt)](docs/USER_GUIDE.md)** · **[Changelog](CHANGELOG.md)** · **[Contributing](CONTRIBUTING.md)**

<br />

![RustAPI Desktop UI](docs/screenshots/rustapi-dark.png)

</div>

---

## Why RustAPI?

Modern API clients shouldn't require a cloud account, ship a 150 MB Chromium binary, or consume 1 GB of RAM just to send a JSON request. **RustAPI** runs all HTTP, GraphQL, SSE, WebSocket, and SQLite I/O natively in **Rust**, paired with a snappy, lazy-loaded **Vue 3 + `reka-ui`** interface.

| Metric / Capability | **RustAPI** (Tauri 2 + Rust) | Electron API Clients (Postman / Insomnia) |
| :--- | :--- | :--- |
| **Windows Installer Size** | **`3.06 MiB`** (NSIS) / `4.11 MiB` (MSI) | `150 – 250+ MiB` |
| **Rust Backend Cold Init** | **`2 ms`** (`db=2ms`, `http=0ms`, `vault=0ms`) | `1,500 – 4,000+ ms` |
| **Idle Memory (Windows Task Manager)** | **`~115 MiB` total** (`5.6 MiB` Rust Host) | `500 MiB – 1.2 GiB` |
| **Account / Cloud Sync / Telemetry** | **100% Offline · Zero Telemetry** | Account required / telemetry on by default |
| **Secret Storage** | **OS Credential Vault** (Win CredManager / macOS Keychain) | Plaintext local files or cloud sync |
| **Post-Response Extractors & Tests** | **Native Rust Declarative Engine (`< 1 ms`, 0 JS runtime)** | Embedded Node.js / V8 sandbox |

---

## Key Features

### HTTP, GraphQL, SSE & WebSocket
- **Full HTTP/HTTPS Client**: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, HTTP/2, connection pooling, two-way URL ↔ Query Params sync preserving `{{variables}}`, Headers, and Bodies (`None`, `JSON`, `GraphQL`, `Text`, `URL Encoded`, `Form Data` text/file, `Binary` streaming upload).
- **Send & Download (1-Shot Streaming)**: Stream large files (`PDF`, `ZIP`, `Excel`, etc.) directly to disk via a 64 KiB `BufWriter` in a single request with live `%` and `MB/s` speed, instant cancellation, and RFC 5987 `Content-Disposition` filename detection.
- **SSE Live Stream (`text/event-stream`)**: Built-in Server-Sent Events viewer for AI/LLM streaming endpoints with real-time filtering, Copy All, and Stop Stream.
- **GraphQL Mode**: Split `Query` + `Variables (JSON)` editor with `{{variables}}` resolution.
- **Independent WebSocket Client**: Multi-session background `ws://` / `wss://` client (`tokio-tungstenite`) with custom handshake headers/auth/subprotocols, Text/JSON/Binary/Ping frames, virtual-scrolled 2,000-message log, and saved Presets.

### Productivity & Automation
- **Declarative Post-Response Extractors & Assertions**: Automatically capture `access_token`, headers, or cookies via JSONPath (`$.data.token`) into your active Environment (or directly into the **OS Secret Vault** 🔒), and verify Status, Latency, JSONPath, Headers, or Body with Pass/Fail badges — zero JS runtime overhead.
- **Collection Runner**: Batch-execute an entire Collection or Folder sequentially with Iterations, Delay (ms), Stop on Failure, automatic variable/cookie chaining, and JSON report export.
- **Automatic Cookie Jar & Cookie Manager**: Domain, path, and HTTPS-aware SQLite Cookie Jar with per-request toggle and Settings → Cookies manager.
- **Auth Inheritance**: Configure `Bearer`, `Basic`, or `API Key` once on a Collection or Folder and inherit automatically across child requests.
- **Smart Paste cURL & 7-Language Code Snippets**: Paste any `curl` command (Bash, zsh, PowerShell, or Chrome DevTools Windows CMD `^"...^"` syntax) directly into the URL bar, or generate clean snippets for `cURL`, `JavaScript (fetch)`, `TypeScript (axios)`, `Python (requests)`, `Rust (reqwest)`, `Go (net/http)`, and `C# (HttpClient)`.
- **Response Viewer & Diff**: Lazy-loaded CodeMirror 6 JSON folding (Expand/Collapse All), JSONPath Quick Filter, sandboxed SVG/Base64-in-JSON Preview (`<iframe sandbox="">`), and **Response Diff** (Pin Baseline + Tab-to-Tab LCS diff).
- **Import / Export & Backup**: Import **HAR 1.2** recordings from Chrome/Edge/Firefox DevTools (with default API-only filter & deduplication), import/export **Postman Collection v2.1** & **Environment JSON**, import **OpenAPI 3.0/3.1 & Swagger 2.0** (JSON/YAML), automatic SQLite Tab Session Restore, and WAL-safe `VACUUM INTO` Database Backup & Live Restore.
- **Command Palette (`Ctrl+K` / `⌘K`)**, Dark & Light themes, Context Menus, and custom `reka-ui` controls.

---

## Quick Install

Download the latest native package from [**GitHub Releases**](https://github.com/quangdungtn90/rustapi/releases/latest):

- **Windows (x64)**: Run `RustAPI_x.x.x_x64-setup.exe` (NSIS) or `RustAPI_x.x.x_x64_en-US.msi` (MSI).
- **macOS (Apple Silicon M1–M4 & Intel x64)**: Open the `.dmg` (`aarch64` or `x64`) and drag **RustAPI.app** to **Applications**.
  > **First launch (unsigned build)**: macOS Gatekeeper may warn on unnotarized apps. Run once in Terminal:
  > ```bash
  > xattr -cr /Applications/RustAPI.app && open /Applications/RustAPI.app
  > ```
- **Linux (x64)**: Download the `.AppImage` (make executable with `chmod +x`) or install the `.deb` package (`sudo dpkg -i rustapi_*.deb`).

---

## Security Architecture

- **Zero Browser Network Calls**: Strictly `0` `fetch()` or `new WebSocket()` calls in `src/`; all I/O runs in Rust.
- **OS Secret Vault**: Secret variables and Proxy passwords are stored exclusively in **Windows Credential Manager** (Windows) or **macOS Login Keychain** (macOS) — never written in plaintext to SQLite, logs, history, backups, or cURL/code exports.
- **Cross-Origin Redirect Protection**: Automatically strips `Authorization`, `Cookie`, `Proxy-Authorization`, `X-Api-Key`, `X-Auth-Token`, and custom auth headers when redirected across origins.
- **TLS & Sandboxing**: TLS certificate verification is ON by default; Custom CA `.pem`/`.crt` bundles merge with the OS trust store (`PRIVATE KEY` files rejected); external OpenAPI `$ref` is blocked; HTML & SVG previews render inside `<iframe sandbox="">`.

---

## Verified Benchmarks (`--release`, Windows x64)

| Benchmark | Measured Result |
| :--- | :--- |
| **HTTP Keep-Alive (Sequential, 1,000 reqs)** | **30,460 req/s** (`p50 = 0.032 ms`, `p99 = 0.040 ms`) |
| **HTTP Keep-Alive (Concurrent ×16, 2,000 reqs)** | **35,878 req/s** (`p50 = 0.403 ms`, `p99 = 1.957 ms`) |
| **Streaming 50 MiB → Disk (`BufWriter`)** | **1,038.6 MiB/s** (`48.14 ms`, Private RAM delta **`+0.25 MiB`**) |
| **WebSocket Roundtrip (10,000 frames)** | **198,570 frames/s** (`RTT p50 = 0.026 ms`, `p95 = 0.031 ms`) |
| **SQLite WAL Tree (10c / 100f / 500r)** | `p50 = 2.388 ms`, `p95 = 3.654 ms` (`O(N)` 3-query) |
| **SQLite WAL 50-Way Concurrent Writes** | **1,294 tx/s** (`0` `SQLITE_BUSY_SNAPSHOT`, 100% `BEGIN IMMEDIATE`) |
| **Automated Soak Suite (5,000 HTTP / 200 WS / 2,500 SQLite)** | `0` leaked tokens/sessions · Post-warmup RAM delta `< 2.8 MiB` |
| **Rust Unit & Smoke Tests / Clippy** | **71 passed, 0 failed** · **`0` Clippy warnings** |

---

## Build from Source

```bash
# Prerequisites: Node.js >= 22, Rust stable >= 1.94
npm install

# Run desktop app in development mode
npm run tauri dev

# Verify frontend build, Rust tests, and strict Clippy
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Build optimized native release bundle
npm run tauri build
```

---

## License

Released under the [MIT License](LICENSE). If you find **RustAPI** useful, consider giving it a ⭐ on GitHub!
