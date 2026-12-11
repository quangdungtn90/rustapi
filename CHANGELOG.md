# Changelog

All notable changes to **RustAPI** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-11

### Added
- **HAR 1.2 Recording Import (`.har`)**: Import dozens of API calls directly from Chrome, Edge, or Firefox DevTools recordings into a new Collection in one click (via Collections → **Import (↑) → HAR Recording (DevTools)** or Command Palette `Ctrl+K` / `⌘K`).
  - **API-Only Smart Filter (enabled by default, toggleable)**: Automatically skips static assets (`.js`, `.css`, images, fonts, audio/video, `.wasm`), browser HTML document navigations, and CORS `OPTIONS` preflight requests while preserving XHR/fetch endpoints (including API-served SVGs).
  - **Clean Request Extraction**: Deduplicates identical `(method, url, body)` entries, groups requests into folders by hostname or path segment, strips HTTP/2 pseudo-headers & transport headers, extracts `Bearer`/`Basic` auth into `AuthConfig`, and auto-detects GraphQL payloads.

### Fixed
- **CI macOS Release Bundling**: Removed empty `APPLE_*` signing environment variables from `.github/workflows/release.yml` when unconfigured so macOS ARM64 & Intel `.dmg` installers bundle and publish cleanly on tag releases.

## [0.1.0] - 2026-12-08

### Added

#### Core HTTP, GraphQL, SSE & WebSocket Engines (Rust)
- **HTTP/HTTPS Engine (`reqwest` + `native-tls`)**: Full support for `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, HTTP/2, connection pooling, two-way URL ↔ Query Params sync preserving `{{variables}}`, Headers, Auth (`No Auth`, `Inherit from Parent`, `Bearer`, `Basic`, `API Key`, `Custom Headers`), and Bodies (`None`, `JSON`, `GraphQL`, `Text`, `URL Encoded`, `Form Data`, `Binary` streaming upload).
- **Send & Download (1-Shot Streaming) + `Content-Disposition`**: Stream large responses directly to disk via 64 KiB `BufWriter` in a single request with live `%` and `MB/s` progress, cancellation + partial file cleanup, and RFC 5987 `filename*=` / `filename=` parsing with path-traversal sanitization.
- **SSE (Server-Sent Events) Live Stream**: Real-time `text/event-stream` viewer over Tauri `Channel<T>` (ideal for AI/LLM streaming APIs) with live filtering, 1,000-event ring buffer, Copy All, and Stop Stream.
- **Independent WebSocket Client (`tokio-tungstenite`)**: Multi-session background `ws://` / `wss://` client completely isolated from HTTP, supporting Text/JSON, Base64 Binary, Ping/Pong, custom handshake headers/auth/subprotocols, virtual-scrolled 2,000-message ring buffer, and saved WebSocket Presets.
- **GraphQL Mode**: Split `Query` + `Variables (JSON)` editor with `{{variables}}` resolution.

#### API Management, Automation & Productivity
- **Collections, Multi-Level Folders & Auth Inheritance**: Unlimited nested folders, cycle-safe subtree moves, `Edit Auth...` on Collections/Folders inherited automatically by child requests, and Smart Auto-Save (`1.5s` debounce).
- **Collection Runner**: Run an entire Collection or Folder sequentially with configurable Iterations, Delay (ms), Stop on Failure, live progress, cancellation, and JSON report export.
- **Declarative Post-Response Extractors & Assertions (Zero JS Runtime)**: Extract JSONPath, Header, or Cookie values directly into the active Environment (or OS Secret Vault when marked Secret) and run Status / Latency / JSONPath / Header / Body assertions in sub-millisecond Rust.
- **Automatic Cookie Jar & Cookie Manager**: Domain/path/HTTPS-aware SQLite Cookie Jar with per-request toggle and Settings → Cookies management UI.
- **Import / Export & Code Generation**:
  - **Import cURL** with Smart Paste on the URL bar (supporting Bash, zsh, PowerShell, and Chrome DevTools Windows CMD `^"...^"` / `^\^"` quoting), Collections Import dialog, and `Ctrl+K` / `⌘K` clipboard import.
  - **7-Language Code Snippet Generator**: `cURL`, `JavaScript (fetch)`, `TypeScript (axios)`, `Python (requests)`, `Rust (reqwest)`, `Go (net/http)`, `C# (HttpClient)`.
  - **Postman Collection v2.1 & Environment JSON** import/export, plus **OpenAPI 3.0/3.1 & Swagger 2.0** (JSON/YAML) import with companion Environment creation.
- **Response Viewer Upgrades**: Lazy-loaded CodeMirror 6 JSON folding (Expand/Collapse All), JSONPath Quick Filter, sandboxed SVG/Base64-in-JSON Preview (`<iframe sandbox="">`), and **Response Diff** (Pin Baseline + Tab-to-Tab LCS line diff).
- **Session Restore & Modern UI**: Automatic SQLite workspace tab session persistence across restarts, `reka-ui` accessible controls, Dark/Light themes, Command Palette (`Ctrl+K` / `⌘K`), Context Menus, and Toast notifications.

#### Security & Offline-First Storage
- **100% Offline SQLite WAL**: Zero accounts, zero telemetry, `BEGIN IMMEDIATE` write transactions, `VACUUM INTO` consistent backups, and live integrity-checked database restore.
- **OS Secret Vault**: Environment secrets and Proxy passwords stored exclusively in Windows Credential Manager (Windows) or macOS Login Keychain (macOS), never plaintext in SQLite, logs, history, or backups.
- **Network Security**: TLS verification enabled by default, Custom CA PEM/CRT merged with OS trust store (`PRIVATE KEY` rejected), reusable HTTP/HTTPS/SOCKS5/SOCKS5h Proxy Profiles, and automatic cross-origin sensitive header stripping on redirects.
