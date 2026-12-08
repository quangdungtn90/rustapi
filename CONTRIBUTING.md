# Contributing to RustAPI

Thank you for considering contributing to **RustAPI**! Bug reports, feature ideas, documentation improvements, and pull requests are all welcome.

## Development Prerequisites

- **Node.js** `>= 22`
- **Rust** stable `>= 1.94` (`rustup`)
- **Platform build tools**:
  - **Windows**: Visual Studio C++ Build Tools (MSVC + Windows SDK) & WebView2 Runtime
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Linux**: `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `libssl-dev`, `build-essential`

## Local Setup & Verification

```bash
# 1. Install frontend dependencies
npm install

# 2. Run the native desktop app in dev mode
npm run tauri dev

# 3. Before opening a PR, run all checks (must pass with 0 errors & 0 warnings)
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

## Core Architecture & Security Invariants

Please keep these invariants intact in every contribution:

1. **100% Offline-First & Zero Telemetry**: No cloud sync, mandatory login, analytics, or background phone-home calls.
2. **All Network I/O in Rust**: Never call browser `fetch()` or `new WebSocket()` in `src/`. All HTTP/SSE/WebSocket traffic must flow through Rust Tauri IPC commands (`src-tauri/src/`).
3. **WebSocket Isolation**: Keep `src-tauri/src/websocket/` independent from `src-tauri/src/http/`.
4. **SQLite Write Safety**: Every SQLite write transaction must use `crate::database::pool::begin_write_tx(pool)` (`BEGIN IMMEDIATE`).
5. **Secret Isolation**: Secret environment variables and proxy passwords belong exclusively in the OS Credential Vault (`secret_store.rs`) — never write plaintext secrets to SQLite, logs, history, backups, or code/cURL exports.
6. **Lightweight Performance**: Keep heavy editors/modals lazy-loaded and avoid adding heavy runtimes (e.g. embedded JS engines) or breaking the `< 500 kB` Vite chunk discipline.

## Submitting a Pull Request

1. Fork the repository and create a descriptive branch (`feat/...` or `fix/...`).
2. Add or update unit tests for Rust backend changes (`cargo test`).
3. Ensure `npm run build`, `cargo test`, and `cargo clippy --all-targets -- -D warnings` all pass.
4. Open a Pull Request describing what changed and why.
