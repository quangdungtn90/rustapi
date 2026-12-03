# RustAPI

Ứng dụng Desktop API Client native chạy trên **Windows** và **macOS**, nhẹ, khởi động nhanh và hoạt động 100% offline, xây dựng bằng **Tauri 2 + Rust + Vue 3 + TypeScript + SQLite**.

> 📖 **Tài liệu hướng dẫn sử dụng chi tiết cho người dùng cuối (Windows & macOS)**: xem [docs/USER_GUIDE.md](docs/USER_GUIDE.md)

---

## Kiến trúc hệ thống

- **Frontend (Vue 3 + TypeScript + Pinia + `reka-ui` + CodeMirror 6 lazy-loaded)**: Giao diện đa tab, Request Editor, Response Viewer, WebSocket Client độc lập (virtual-scrolled), Command Palette (`Ctrl+K` / `⌘K`), Context Menu chuột phải kèm **Copy as cURL**, Tooltip, Toast notifications, Sidebar Collections / Environments / History / WebSocket và hộp thoại Settings (General + Runtime Diagnostics, Network & TLS, Backup & Restore). **Không dùng `fetch()` hay `new WebSocket()` của trình duyệt** (`0` lời gọi trong toàn bộ `src/`). CodeMirror 6 (`348 kB`), `CommandPalette`, `WebSocketView`, các sidebar phụ và modal được code-split và nạp lười theo nhu cầu.
- **Rust Backend (Tokio + Reqwest + Tokio-Tungstenite + SQLx/SQLite + Keyring + Tracing)**:
  - **Connection Pooling & Network Profiles (`HttpClientManager`, `tls_config.rs`)**: Dùng chung `reqwest::Client` (`native-tls` / Windows Schannel, HTTP/2, TCP keep-alive, pure-Rust `socks` cho SOCKS5/SOCKS5h) + cache giới hạn tối đa 8 custom profiles; gộp Custom CA PEM/CRT vào Windows root trust store (không tắt xác thực hệ thống).
  - **Independent WebSocket Engine (`src-tauri/src/websocket/`)**: Module tách biệt hoàn toàn khỏi `http/` (`0` phụ thuộc chéo), chạy trên `tokio-tungstenite` + Windows Schannel, stream sự kiện real-time qua `tauri::ipc::Channel<WsEvent>`, giới hạn tối đa `16` phiên, frame `16 MiB`, preview IPC `256 KiB` và tự đóng sạch khi thoát app.
  - **Cross-Origin Safe Redirects (`redirect_policy.rs`)**: Thực thi vòng redirect chuẩn RFC 9110 (`301/302/303/307/308`) và **tự động gỡ toàn bộ headers nhạy cảm** (bao gồm `Authorization`, `Cookie`, `Proxy-Authorization`, `X-Api-Key`, `X-Auth-Token` lẫn các custom auth header cấu hình trong tab Auth) khi chuyển sang origin khác.
  - **Streaming & Tiến độ trực tiếp (`response_reader.rs`, `body_builder.rs`, `engine.rs`)**: Đọc từng chunk với ngưỡng preview mặc định `2 MiB`; hỗ trợ stream trực tiếp response lớn/binary ra đĩa qua `BufWriter` (`64 KiB`) kèm `Channel` báo tiến độ có throttle (`80ms` / `256 KiB`), hiển thị tốc độ `MB/s`, hủy ngang tức thì + xóa file dở; gắn `Content-Length` và báo tiến độ cho Binary file upload.
  - **Bảo mật mặc định**: Bật kiểm tra chứng chỉ TLS mặc định, ẩn headers nhạy cảm khỏi `tracing` logs và `request_history`, cảnh báo `http://` và `ws://` không mã hóa tới remote host, `<iframe sandbox="">` vô hiệu hóa script khi xem trước HTML, từ chối cứng mọi file chứa `PRIVATE KEY` khi nhập CA, chặn external `$ref` khi nhập OpenAPI.
  - **OS Secret Vault (`secret_store.rs`)**: Lưu toàn bộ biến môi trường nhạy cảm (`env:{env_id}:var:{var_id}`) và mật khẩu Proxy Profile (`proxy:{proxy_id}:password`) trực tiếp vào **Windows Credential Manager** (`windows-native-keyring-store`) trên Windows hoặc **macOS Login Keychain** (`apple-native-keyring-store`) trên macOS với khóa tuần tự hóa `Mutex<()>` + `spawn_blocking`; không bao giờ lưu plaintext secret vào SQLite, logs, history hay file backup.
  - **SQLite WAL Persistence, Memory Pragmas & Live Restore (`DbManager`, `backup.rs`)**: Dữ liệu lưu cục bộ tại `%APPDATA%\com.rustapi.app\rustapi.db` (10 bảng qua migrations `0001` + `0002`), `WAL`, `foreign_keys = ON`, `busy_timeout = 10s`, `cache_size = -4000` (4 MiB/conn), `wal_autocheckpoint = 1000`, `idle_timeout = 60s`, chạy `PRAGMA optimize` khi đóng app; mọi write transaction dùng `BEGIN IMMEDIATE` (chống `SQLITE_BUSY_SNAPSHOT`), tự cắt gọn History (mặc định `500`), sao lưu nhất quán bằng `VACUUM INTO` và khôi phục sống (tương thích ngược với cả backup 7 bảng từ Phase 2, tự kiểm tra `PRAGMA integrity_check` + tạo `.bak.db` trước khi ghi đè).
  - **Runtime Diagnostics (`diagnostics.rs`)**: Đo thời gian khởi tạo từng pha trong `setup()` (`db_init_ms`, `http_init_ms`, `secret_store_init_ms`, `total_backend_init_ms`) và đọc RAM thực tiến trình Rust bằng Win32 `K32GetProcessMemoryInfo`, hiển thị trực tiếp trong **Settings → General → Runtime Diagnostics**.

---

## Tính năng đã hoàn thành

### Phase 1 — MVP
- **HTTP Request Engine**: Hỗ trợ đủ 7 methods (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`), đồng bộ 2 chiều URL ↔ Query Params (giữ nguyên hiển thị `{{variables}}`), Headers, Body (`None`, `JSON` kèm Beautify & kiểm tra cú pháp, `Text`, `Form Data` text/file, `URL Encoded`, `Binary` stream từ đĩa), Request Settings (Timeout, Follow Redirects, Max Redirects, Verify TLS, Max Preview Size, Proxy) và hủy request tức thì (`Cancel`).
- **Response Viewer**: Status Code, HTTP Version, Total Time & TTFB, Size, Redirect chain, cảnh báo biến `{{var}}` chưa định nghĩa, Pretty JSON (CodeMirror 6 syntax highlighting + Expand/Collapse folding + `Ctrl+F` search + Word Wrap), Raw, Preview (ảnh inline, HTML sandboxed), Headers, Cookies (`Set-Cookie`), Copy Body, Save / Download Full Response.
- **History & Giao diện Desktop**: Đa Request Tab, Dark/Light Theme lưu SQLite, chuyển bố cục split ngang/dọc & kéo thả panel mượt bằng `requestAnimationFrame`, Sidebar History tích hợp SQLite (tìm kiếm URL, lọc Method, mở lại, gửi lại 1-click, xóa từng mục & Clear All).

### Phase 2 — API Management
- **Collections & Cây Folder đa cấp**: Tạo/đổi tên/xóa Collections & Folders lồng nhau không giới hạn cấp, lưu/cập nhật/nhân bản/di chuyển/xóa Request, chống cycle khi di chuyển Folder, di chuyển subtree xuyên Collection trong 1 transaction, tìm kiếm lọc cây tức thì, `Ctrl+S` lưu request và Smart Auto-Save (`1.5s` debounce).
- **Environments & `{{variables}}`**: Quản lý nhiều Environment, đổi nhanh môi trường active trên topbar, phân giải 1 lượt (chống đệ quy vô hạn) trên URL/Params/Headers/Auth/Body/Proxy URL kèm biến động `{{$uuid}}`, `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`; biến Secret lưu trong Windows Credential Manager kèm nút Reveal tạm thời.
- **Authentication Helpers**: `No Auth`, `Bearer Token`, `Basic Auth` (Base64), `API Key` (Header hoặc Query Params) và `Custom Headers`.
- **Import/Export Postman v2.1 & Backup/Restore**: Import/Export Postman Collection v2.1 và Postman Environment JSON (tự lược bỏ secret khi export), Backup (`VACUUM INTO`) và Live Restore SQLite.

### Phase 3 — Advanced
- **Independent WebSocket Client**: Kết nối `ws://` / `wss://` đa phiên song song, giữ kết nối sống nền khi chuyển sang HTTP tabs, hỗ trợ custom handshake headers, query params, `AuthConfig`, `{{variables}}`, subprotocols, gửi/nhận Text/JSON, Base64 Binary, RFC 6455 Ping/Pong, xem HTTP 101 Handshake headers, lọc & tìm kiếm message stream (ring-buffer `2.000` dòng/phiên) kèm inspector JSON pretty-print, và lưu **WebSocket Presets** vào SQLite.
- **Streaming Progress & Binary Transfer**: Tiến độ trực tiếp theo từng pha khi gửi/nhận HTTP (Uploading binary body → Headers received / TTFB → Receiving preview), hiển thị dung lượng file Binary đã chọn, và dải tiến độ tải file lớn trực tiếp ra đĩa (`%`, `bytes/total`, tốc độ `MB/s`, nút **Cancel** hủy ngang + dọn file dở).
- **Custom CA Certificates & Reusable Proxy Profiles**: Quản lý nhiều Proxy Profiles (`http`, `https`, `socks5`, `socks5h`, `No Proxy` bypass, Global Default, mật khẩu lưu trong Windows Credential Manager), chọn chế độ Proxy per-request (`Inherit Global Default` / `Direct` / `Saved Profile` / `Custom URL`), nhập/bật-tắt/xóa Custom CA `.pem`/`.crt`/`.cer` (áp dụng chung cho cả HTTPS và WSS).
- **Import OpenAPI 3.x & Swagger 2.0 (JSON / YAML)**: Hỗ trợ OpenAPI `3.0.x`, `3.1.x` và Swagger `2.0`, giải mã `$ref` nội bộ an toàn (chống vòng lặp, chặn external `$ref`), phân nhóm Folder theo Tags, chuyển `{param}` → `{{param}}`, sinh JSON/FormData/UrlEncoded body mẫu từ schema, ánh xạ Security Schemes và tự tạo Companion Environment chứa `base_url`.

### Phase 4 — Optimization & Hardening
- **Vite 8 / Rolldown Code-Splitting & Lazy Views**: Tách hoàn toàn CodeMirror 6 + Lezer (`348.28 kB` / `112.97 kB` gzip) sang chunk lazy qua `AsyncCodeEditor.vue`; lazy-load `WebSocketView` (`v-if="wsVisited"` + `v-show`), `WebSocketSidebar`, `CollectionsTree`, `EnvironmentPanel`, `SaveRequestModal`, `AppSettingsModal`; tải ưu tiên các store hiển thị trước (`settings`, `history`, `environments`) và trì hoãn `collections`/`network` qua `requestIdleCallback`.
- **DOM & Memory Hygiene**: Virtual scroll tự viết không phụ thuộc ngoài (`useVirtualList.ts`, chiều cao hàng cố định `28px`, overscan `8`) giảm DOM WebSocket log từ `2.000` xuống `~35` nodes; xóa bản sao reactive `displayedBodyText` bằng callback `getCopyText()`; `markRaw` + giới hạn trần `200` mục cho History store; giải phóng tường minh payload khi đóng HTTP Tab / WebSocket Session; dọn sạch 100% timer (`setTimeout`/`setInterval`), `requestIdleCallback`, `ResizeObserver`, DOM listener và CodeMirror `EditorView` trong `onBeforeUnmount`.
- **SQLite Memory Pragmas & Runtime Diagnostics**: Giới hạn `cache_size = -4000`, `wal_autocheckpoint = 1000`, `idle_timeout = 60s`, chạy `PRAGMA optimize` khi đóng app; thêm `get_runtime_diagnostics` (Win32 `K32GetProcessMemoryInfo` + `StartupMetrics`).
- **Reproducible Benchmarks & Automated Soak Suite**: Bộ benchmark `--release` (`perf_benchmarks.rs`), bộ soak test chống rò rỉ bộ nhớ/token/session/WAL (`soak_tests.rs`) và script đo ứng dụng Desktop thật trên Windows (`scripts/benchmark-release.ps1`).

### Phím tắt

| Phím tắt (Win / macOS) | Chức năng (HTTP / WebSocket) |
| :--- | :--- |
| `Ctrl + K` / `⌘K` | Mở / đóng Command Palette (tìm Request, đổi Environment, lệnh nhanh) |
| `Ctrl + Enter` / `⌘↵` | Gửi request (hoặc Hủy) / Gửi WebSocket frame (hoặc Connect) |
| `Ctrl + S` / `⌘S` | Lưu HTTP request hiện tại vào Collection |
| `Ctrl + L` / `⌘L` | Focus vào thanh nhập URL (HTTP hoặc WebSocket) |
| `Ctrl + T` / `⌘T` | Mở HTTP Request Tab mới / WebSocket Session mới |
| `Ctrl + W` / `⌘W` | Đóng Tab / WebSocket Session hiện tại |
| `Ctrl + F` / `⌘F` | Tìm kiếm trong JSON Body / Response Viewer |
| `Esc` | Đóng Dialog / Popover / Command Palette |

---

## Yêu cầu môi trường (Windows)

- Node.js `>= 22`
- Rust stable `>= 1.94` (`rustup`)
- Microsoft Visual Studio C++ Build Tools (MSVC + Windows SDK)
- Microsoft Edge WebView2 Runtime

## Lệnh phát triển, Kiểm thử & Benchmark

```powershell
# Cài dependencies Frontend
npm.cmd install

# Kiểm tra TypeScript & build Frontend (code-split, 0 cảnh báo > 500 kB)
npm.cmd run build

# Chạy toàn bộ unit tests & smoke soak test Rust (~0.5s)
cargo test --manifest-path src-tauri/Cargo.toml

# Kiểm tra lint nghiêm ngặt (0 warnings)
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Chạy bộ Performance Benchmarks ở chế độ --release (HTTP / 50 MiB Stream / WebSocket / SQLite WAL)
cargo test --manifest-path src-tauri/Cargo.toml --release --test perf_benchmarks -- --ignored --nocapture --test-threads=1

# Chạy bộ Soak Tests chống memory/handle leak ở chế độ --release (5.000 HTTP / 200 WS / 2.500 SQLite)
cargo test --manifest-path src-tauri/Cargo.toml --release --test soak_tests -- --ignored --nocapture --test-threads=1

# Chạy ứng dụng Desktop ở chế độ Dev
npm.cmd run tauri dev

# Đóng gói bản Release native Windows (luôn chạy trước khi benchmark rustapi.exe)
npm.cmd run tauri build

# Đo Startup Latency & RAM thực tế (PrivWS / Commit) trên rustapi.exe + msedgewebview2.exe
powershell -ExecutionPolicy Bypass -File .\scripts\benchmark-release.ps1
```

> **Lưu ý**: Lệnh `cargo test --release` sẽ biên dịch lại `target\release\rustapi.exe` mà không kèm cờ `custom-protocol` của Tauri. Hãy luôn chạy lại `npm.cmd run tauri build` trước khi chạy `scripts\benchmark-release.ps1` hoặc khởi chạy trực tiếp `rustapi.exe`.

---

## Số đo Hiệu năng & Kiểm chứng Phase 4 (Windows x64)

### 1. So sánh Tối ưu Frontend & Kiến trúc (Phase 3 vs Phase 4)

| Chỉ số | Phase 3 Baseline | Phase 4 Optimized | Cải thiện |
| :--- | :--- | :--- | :--- |
| **Initial Boot JS (`index.html`)** | `612.32 kB` (`194.82 kB` gzip) | **`188.90 kB` (`64.63 kB` gzip)** | **−69.1% raw / −66.8% gzip** |
| **Initial Boot CSS** | `70.48 kB` (`10.13 kB` gzip) | **`36.01 kB` (`6.22 kB` gzip)** | **−48.9% raw / −38.6% gzip** |
| **CodeMirror 6 chunk lúc khởi động** | Tải ngay trong bundle chính | **Lazy (`348.28 kB` / `112.97 kB` gzip)** | **0 byte lúc mở app** |
| **Cảnh báo Vite `> 500 kB`** | Có cảnh báo | **`0` cảnh báo** | Loại bỏ hoàn toàn |
| **WebSocket Log DOM (2.000 frames)** | `2.000` DOM nodes | **`~35` DOM nodes** (`useVirtualList`) | **−98.2% DOM nodes** |
| **Rust Backend Cold Init (`setup()`)** | Chưa đo | **`2 ms`** (`db=2ms`, `http=0ms`, `secret=0ms`) | Dưới xa ngưỡng `< 50 ms` |

### 2. Hiệu năng Rust Core (`--release`, `perf_benchmarks.rs`) & Soak Testing (`soak_tests.rs`)

| Bài đo (`--release`) | Kết quả thực đo |
| :--- | :--- |
| **HTTP Keep-Alive (Sequential, 1.000 req)** | **30.460 req/s** (`32.83 ms`) · `p50=0.032 ms`, `p95=0.035 ms`, `p99=0.040 ms` |
| **HTTP Keep-Alive (Concurrent ×16, 2.000 req)** | **35.878 req/s** (`55.74 ms`) · `p50=0.403 ms`, `p95=0.477 ms`, `p99=1.957 ms` |
| **Streaming 50 MiB → Disk (`BufWriter`)** | **1.038,6 MiB/s** (`48.14 ms`) · `127` throttled events · Private RAM delta **`+0.25 MiB`** |
| **WebSocket Roundtrip (5.000 RT / 10.000 frames)** | **198.570 frames/s** (`50.36 ms`) · `RTT p50=0.026 ms`, `p95=0.031 ms` |
| **SQLite WAL Tree (10c / 100f / 500r)** | `p50=2.388 ms`, `p95=3.654 ms` (`O(N)` 3-query) |
| **SQLite WAL Concurrent Writes (50-way)** | **1.294 tx/s** (`38.65 ms`) · **`0` lỗi `SQLITE_BUSY_SNAPSHOT`** |
| **Soak HTTP (5.000 chu kỳ hỗn hợp)** | `3.52 s` · `active_tokens=0`, `custom_cache=1` · Post-warmup Private RAM **`+0.65 MiB`** |
| **Soak WebSocket (200 phiên / 4.000 RT)** | `1.44 s` · `remaining_sessions=0` · Post-warmup Private RAM **`+0.00 MiB`** |
| **Soak SQLite (2.500 writes + 5 Backups)** | `2.99 s` · `rows=500`, `max_wal=3.98 MiB`, `backups_ok=5/5` · Private RAM **`+2.71 MiB`** |

### 3. Kích thước & RAM Desktop Thực tế (`npm.cmd run tauri build` + `benchmark-release.ps1`)

| Chỉ số | Kết quả đo thực tế (Windows x64) |
| :--- | :--- |
| **Standalone executable (`rustapi.exe`, release LTO + strip)** | `7.81 MiB` (`8,185,344 bytes`) |
| **Windows NSIS Installer (`RustAPI_0.1.0_x64-setup.exe`)** | `2.91 MiB` (`3,055,899 bytes`) |
| **Windows MSI Installer (`RustAPI_0.1.0_x64_en-US.msi`)** | `3.93 MiB` (`4,124,672 bytes`) |
| **Window Ready Latency (median warm / cold Run 1)** | `46.6 – 52.5 ms` warm (`min=41.4 ms`) / `932.0 ms` cold OS cache |
| **Rust Host Idle RAM (`rustapi.exe`)** | **`PrivWS = 5.64 MiB`** (`Commit = 7.76 MiB`) |
| **WebView2 Renderer Idle RAM (Vue 3 UI)** | **`PrivWS = 19.33 MiB`** (`Commit = 29.47 MiB`) |
| **Combined Full App Idle RAM (Rust + toàn bộ cây WebView2)** | **`PrivWS = 114.63 – 119.49 MiB`** (Task Manager Memory) |
| **Rust test suite (`cargo test`) & Clippy** | `67 passed; 0 failed` (`~0.5 s`) · `0` Clippy warnings |
| **Tauri IPC Commands & Audits** | `56` commands · `0` JS `fetch`/`WebSocket` · `0` `ws→http` · `100%` `BEGIN IMMEDIATE` |

---

## Lộ trình phát triển

- [x] **Phase 1 — MVP** (Task 1.0 – Task 1.7: Toolchain, Tauri 2 + Vue 3, SQLite/SQLx, HTTP Engine, IPC, Request Editor, Response Viewer, History Sidebar & Verification)
- [x] **Phase 2 — API Management** (Task 2.1 – Task 2.5: Collections & multi-level Folders, Environments & `{{variables}}` + Windows Credential Manager, Authentication Helpers, Import/Export Postman v2.1 & Environment JSON, SQLite Backup/Restore & Release Build)
- [x] **Phase 3 — Advanced** (Task 3.1 – Task 3.5: Independent WebSocket Client `tokio-tungstenite`, Streaming Download/Upload Progress Channels, Custom CA Certificates & SOCKS5/HTTP Proxy Profiles, OpenAPI 3.x / Swagger 2.0 JSON/YAML Import & Release Build)
- [x] **Phase 4 — Optimization & Hardening** (Task 4.1 – Task 4.5: Vite 8 / Rolldown Code-Splitting tách lazy CodeMirror 6 & secondary views, Virtual Scroll cho WebSocket Log, SQLite Memory Pragmas & Win32 Runtime Diagnostics, Reproducible Release Benchmarks, Automated Soak Testing chống memory/handle leak & Final Release Build)
