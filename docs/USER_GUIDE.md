# Hướng dẫn sử dụng RustAPI

**RustAPI** là ứng dụng Desktop API Client native chạy trên **Windows** và **macOS**, khởi động nhanh, tiêu thụ ít RAM và hoạt động **100% offline** (không yêu cầu đăng nhập, không đồng bộ đám mây, không thu thập dữ liệu).

---

## Mục lục

1. [Cài đặt & Khởi chạy (Windows & macOS)](#1-cài-đặt--khởi-chạy-windows--macos)
2. [Tổng quan giao diện & Phím tắt](#2-tổng-quan-giao-diện--phím-tắt)
3. [Gửi HTTP Request & Thao tác Tab](#3-gửi-http-request--thao-tác-tab)
4. [Xem Response, Tải file lớn & History](#4-xem-response-tải-file-lớn--history)
5. [Collections, Folders & Import / Export](#5-collections-folders--import--export)
6. [Environments, Biến `{{variables}}` & Biến Bí mật](#6-environments-biến-variables--biến-bí-mật)
7. [WebSocket Client độc lập](#7-websocket-client-độc-lập)
8. [Cài đặt, Proxy Profiles, Custom CA & Backup / Restore](#8-cài-đặt-proxy-profiles-custom-ca--backup--restore)
9. [Câu hỏi thường gặp & Xử lý sự cố](#9-câu-hỏi-thường-gặp--xử-lý-sự-cố)

---

## 1. Cài đặt & Khởi chạy (Windows & macOS)

### Trên Windows (x64)
- **Bộ cài NSIS** (`RustAPI_x.x.x_x64-setup.exe`) hoặc **MSI** (`RustAPI_x.x.x_x64_en-US.msi`): Chạy file cài đặt theo hướng dẫn trên màn hình.
- **Bản chạy trực tiếp (Portable)**: Chạy thẳng `rustapi.exe` (yêu cầu Windows có sẵn Microsoft Edge WebView2 Runtime — mặc định có sẵn trên Windows 10/11).
- **Vị trí lưu dữ liệu cục bộ**: `%APPDATA%\com.rustapi.app\rustapi.db` (bí mật lưu trong **Windows Credential Manager**).

### Trên macOS (Apple Silicon M1–M4 & Intel x64)
1. Tải đúng gói `.dmg` theo chip máy:
   - `aarch64` (`rustapi-macos-arm64`): máy Mac chip **Apple Silicon (M1 / M2 / M3 / M4)**.
   - `x64` (`rustapi-macos-x64`): máy Mac chip **Intel**.
2. Mở file `.dmg` và kéo **RustAPI.app** vào thư mục **Applications**.
3. **Mở lần đầu (khi bản build chưa ký Apple Developer ID)**:
   macOS Gatekeeper sẽ chặn ứng dụng tải từ Internet chưa ký (*"Apple could not verify / is damaged"*). Chỉ cần mở **Terminal** (`⌘ + Space` → gõ `Terminal`) và chạy 1 lần duy nhất:
   ```bash
   xattr -cr /Applications/RustAPI.app
   open /Applications/RustAPI.app
   ```
   *(Nếu máy vẫn hỏi lại chữ ký cục bộ, chạy thêm `codesign --force --deep --sign - /Applications/RustAPI.app` trước lệnh `open`.)*
4. **Vị trí lưu dữ liệu cục bộ**: `~/Library/Application Support/com.rustapi.desktop/rustapi.db` (bí mật lưu trong **macOS Login Keychain**).

---

## 2. Tổng quan giao diện & Phím tắt

### Bố cục chính
- **Thanh Activity Rail (mép trái)**:
  - **History** (biểu tượng đồng hồ): Lịch sử các request đã gửi.
  - **Collections** (biểu tượng thư mục): Quản lý Collection, Folder đa cấp, Saved Requests, Import/Export.
  - **Environments** (biểu tượng địa cầu): Quản lý bộ biến môi trường và biến Secret.
  - **WebSocket Client** (biểu tượng phích cắm): Giao diện kết nối `ws://` / `wss://` độc lập; có chấm xanh nhỏ khi có phiên đang kết nối chạy nền.
  - **Settings** (bánh răng góc dưới trái): Cài đặt chung, Proxy/Custom CA, Backup/Restore và Runtime Diagnostics.
  - **Thu gọn / Mở rộng Sidebar**: Bấm icon dưới cùng bên trái, hoặc kéo đường viền giữa Sidebar và vùng làm việc để đổi độ rộng.
- **Thanh Topbar (trên cùng)**:
  - Danh sách **Tabs** (HTTP hoặc WebSocket).
  - Nút **`Ctrl+K` / `⌘K`**: Mở **Command Palette** tìm kiếm nhanh toàn ứng dụng.
  - **Environment Switcher**: Chấm xanh + dropdown chọn nhanh Environment đang kích hoạt.
  - **Split Orientation**: Chuyển nhanh bố cục Request/Response ngang (Side-by-Side) ↔ dọc (Top-Bottom).
  - **Theme Toggle**: Chuyển nhanh giữa **Dark Theme** và **Light Theme** (tự lưu vào SQLite).

### Command Palette (`Ctrl+K` trên Windows / `⌘K` trên macOS)
Bấm `Ctrl+K` (`⌘K`) ở bất kỳ đâu để mở hộp tìm nhanh:
- Gõ tên hoặc URL để nhảy thẳng vào bất kỳ **Saved Request** nào trong mọi Collection/Folder.
- Đổi nhanh **Active Environment** chỉ bằng 1 phím `Enter`.
- Thực thi nhanh lệnh hệ thống: tạo Tab HTTP mới, tạo WebSocket Session mới, **Copy Active Request as cURL**, đổi Dark/Light Theme, đổi hướng Split, chuyển Sidebar, mở Settings.
- Dùng phím mũi tên `↑` / `↓` để chọn, `Enter` để chạy, `Esc` để đóng.

### Bảng phím tắt

| Windows | macOS | Chức năng |
| :--- | :--- | :--- |
| `Ctrl + K` | `⌘K` | Mở / đóng **Command Palette** |
| `Ctrl + Enter` | `⌘↵` | Gửi HTTP Request (hoặc Hủy) / Gửi WebSocket frame (hoặc Connect) |
| `Ctrl + S` | `⌘S` | Lưu HTTP Request hiện tại vào Collection |
| `Ctrl + L` | `⌘L` | Focus vào thanh nhập URL (HTTP hoặc WebSocket) |
| `Ctrl + T` | `⌘T` | Mở HTTP Tab mới / WebSocket Session mới |
| `Ctrl + W` | `⌘W` | Đóng Tab / WebSocket Session hiện tại |
| `Ctrl + F` | `⌘F` | Tìm kiếm trong JSON Body / Response Viewer |
| `Esc` | `Esc` | Đóng Modal / Dialog / Popover / Command Palette đang mở |

---

## 3. Gửi HTTP Request & Thao tác Tab

### Thanh URL & Method
1. Chọn HTTP Method (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`) từ dropdown có mã màu riêng.
2. Nhập URL (hỗ trợ `{{variables}}`, ví dụ `{{base_url}}/v1/users?page=1`).
   - Nếu nhập `http://` tới địa chỉ không phải `localhost` / `127.0.0.1`, thanh URL hiện nhãn cảnh báo màu vàng **`HTTP`** (nhắc nhở dữ liệu không mã hóa).
3. Bấm **Send** (`Ctrl+Enter` / `⌘↵`), hoặc bấm mũi tên nhỏ cạnh nút Send để chọn:
   - **Send & Download**: Stream thẳng toàn bộ response ra đĩa chỉ trong **1 lần gọi API duy nhất** (rất hữu ích khi tải file lớn `PDF`/`ZIP`/`Excel`).
   - **Send & Stream (SSE)**: Kết nối `text/event-stream` xem từng sự kiện theo thời gian thực (hữu ích cho AI/LLM streaming APIs), có bộ lọc, Copy All và nút **Stop**.
   Trong lúc request đang chạy, nút chuyển thành **Cancel** màu đỏ cho phép hủy tức thì.
4. **Smart Paste cURL & Code Snippet Generator**:
   - Dán trực tiếp lệnh `curl ...` (từ Chrome DevTools / Swagger / Terminal) vào ô nhập URL để tự động điền toàn bộ Method, URL, Params, Headers, Auth và Body.
   - Bấm nút **`</>` (Code Snippet)** cạnh nút Save để sinh code mẫu cho **7 ngôn ngữ**: `cURL`, `JavaScript (fetch)`, `TypeScript (axios)`, `Python (requests)`, `Rust (reqwest)`, `Go (net/http)`, `C# (HttpClient)` (giữ nguyên `{{variables}}` để không lộ bí mật).
   - **Tự khôi phục Tab (Session Restore)**: Các tab HTTP đang làm việc dở tự động được lưu nháp vào SQLite (không lưu response nặng) và khôi phục nguyên vẹn khi mở lại ứng dụng.

### Các tab cấu hình Request
- **Params**: Đồng bộ **2 chiều** tức thì với chuỗi `?a=1&b=2` trên thanh URL mà vẫn giữ nguyên cú pháp `{{var}}`. Có thể bật/tắt từng dòng bằng checkbox mà không cần xóa.
- **Headers**: Thêm/sửa/bật/tắt các HTTP request headers.
- **Auth**: Hỗ trợ 6 chế độ:
  - `No Auth`: Không chèn xác thực.
  - `Inherit from Parent`: Tự động kế thừa Auth từ Folder hoặc Collection cha (click chuột phải lên Collection/Folder → **Edit Auth...** để cấu hình 1 lần cho toàn bộ API bên trong).
  - `Bearer Token`: Tự thêm `Authorization: Bearer <token>`.
  - `Basic Auth`: Tự mã hóa chuẩn Base64 `Username:Password`.
  - `API Key`: Chèn vào **Header** hoặc **Query Params** theo tên khóa tùy chỉnh.
  - `Custom Headers`: Chèn nhiều header nhạy cảm tùy chọn.
  - *Bảo mật mặc định*: Nếu server trả về redirect sang một **origin khác** (khác scheme, host hoặc port), RustAPI **tự động gỡ toàn bộ headers nhạy cảm** (`Authorization`, `Cookie`, `Proxy-Authorization`, `X-Api-Key`, `X-Auth-Token` và mọi custom auth header) để chống rò rỉ credentials.
- **Body**:
  - `None`: Không gửi body.
  - `JSON`: Trình soạn thảo CodeMirror 6 với tô màu cú pháp, báo lỗi JSON không hợp lệ, nút **Beautify** tự căn lề, và nút **Expand All / Collapse All** + mũi tên thu gọn từng khối JSON ở lề trái.
  - `GraphQL`: Trình soạn thảo chia đôi **Query** và **Variables (JSON)**, tự đóng gói thành JSON payload chuẩn kèm `Content-Type: application/json` và hỗ trợ `{{variables}}`.
  - `Text`: Gửi văn bản thô kèm dropdown chọn `Content-Type` (`text/plain`, `application/xml`, `text/html`, `text/csv`, `application/javascript`).
  - `URL Encoded`: Bảng key-value mã hóa chuẩn `application/x-www-form-urlencoded`.
  - `Form Data`: Gửi `multipart/form-data`, mỗi dòng có thể chọn loại **`Text`** hoặc **`File`** (chọn tệp trực tiếp từ máy).
  - `Binary`: Chọn 1 file bất kỳ từ ổ đĩa (hiển thị dung lượng file ngay trên giao diện), Rust stream trực tiếp file lên server kèm `Content-Length` và thanh tiến độ upload trực tiếp.
- **Post-Response (Extractors & Assertions — chạy thuần Rust)**:
  - **Extract to Active Environment**: Tự động trích xuất giá trị từ `JSONPath` (vd `$.data.access_token`), `Header` hoặc `Cookie` để lưu thẳng vào biến Environment đang kích hoạt (tích biểu tượng ổ khóa **🔒** để ghi trực tiếp vào **OS Secret Vault**).
  - **Assertions (Declarative Tests)**: Kiểm tra nhanh `Status Code`, `Latency (ms)`, `JSONPath`, `Header`, `Body` với các toán tử (`==`, `!=`, `contains`, `!contains`, `<`, `<=`, `>`, `>=`, `exists`), hiển thị kết quả Pass/Fail ngay trên tab **Tests** của Response.
- **Settings (cấu hình riêng cho từng tab)**:
  - **Automatic Cookie Jar**: Mặc định **BẬT** — tự gửi cookie khớp domain/path/HTTPS từ Cookie Jar và tự lưu `Set-Cookie` từ response vào SQLite.
  - **Request Timeout (ms)**: Để trống để kế thừa mặc định toàn cục (Global Settings), hoặc nhập số tùy chỉnh (`100 – 300.000 ms`).
  - **Follow Redirects & Max Redirects**: Bật/tắt tự theo redirect 3xx và giới hạn số bước nhảy (`0 – 50 hops`).
  - **TLS Certificate Verification**: Mặc định **BẬT**. Chỉ tắt tạm thời khi test chứng chỉ tự ký cục bộ (khuyên dùng tính năng **Custom CA** ở Mục 8 thay vì tắt kiểm tra TLS).
  - **Max Response Preview (MiB)**: Giới hạn dung lượng nạp vào RAM để xem trước (mặc định `2 MiB`).
  - **Proxy Configuration**: Chọn 1 trong 4 chế độ — `Inherit Global Default`, `Direct (No Proxy)`, `Saved Profile` (chọn profile đã lưu), hoặc `Custom URL` (vd `http://127.0.0.1:8888`, `socks5h://127.0.0.1:1080`).

### Menu chuột phải trên HTTP Tab
Click chuột phải lên bất kỳ tab nào ở thanh Topbar để mở menu nhanh:
- **Duplicate Tab**: Nhân bản toàn bộ cấu hình tab hiện tại sang tab mới.
- **Copy URL**: Sao chép nhanh URL của tab.
- **Copy as cURL**: Sinh lệnh `curl` đầy đủ (method, headers, auth, body, `-L`, `-k`) và **giữ nguyên `{{variables}}`** để không làm lộ giá trị Secret ra clipboard.
- **Close Tab / Close Other Tabs / Close Tabs to the Right** (hoặc bấm chuột giữa để đóng nhanh 1 tab).

---

## 4. Xem Response, Tải file lớn & History

### Thanh thông tin Response (Meta Bar)
Sau khi nhận phản hồi, thanh trên cùng hiển thị:
- **Status Code** (xanh `2xx`, dương `3xx`, cam `4xx`, đỏ `5xx`) + **HTTP Version** (`HTTP/1.1`, `HTTP/2`).
- **Thời gian**: Tổng thời gian thực thi + **TTFB** (Time To First Byte).
- **Dung lượng** response và **chuỗi Redirect** (rê chuột lên badge redirect để xem toàn bộ các URL đã đi qua).
- **Cảnh báo biến thiếu**: Nếu request còn chứa `{{ten_bien}}` chưa định nghĩa trong Environment hiện tại, banner cảnh báo sẽ liệt kê chính xác các biến đó.
- Nút **Copy** (sao chép body đang hiển thị) và nút **Save / Download** (lưu body hoặc stream file lớn trực tiếp ra đĩa).

### Các chế độ xem Response
- **Body**:
  - **Pretty**: Tự động format JSON đẹp, tô màu cú pháp, thu gọn/mở rộng từng khối (icon chevron cạnh số dòng), nút **Expand All / Collapse All**, bật/tắt **Word Wrap**, **bộ lọc nhanh JSONPath** (biểu tượng phễu, vd `$.data.items[*].id`) và tìm kiếm **`Ctrl+F` / `⌘F`**.
  - **Raw**: Hiển thị nguyên văn chuỗi phản hồi.
  - **Preview**: Hiển thị trực tiếp hình ảnh binary (`png`, `jpg`, `webp`, `gif`...), SVG độc lập, HTML, hoặc **các thẻ hình ảnh / SVG nhúng trong JSON** (vd `data:image/...` hoặc `<svg>...</svg>`) bên trong **`<iframe sandbox="">`** (vô hiệu hóa hoàn toàn JavaScript và form để đảm bảo an toàn).
- **Headers**: Danh sách đầy đủ response headers kèm ô lọc nhanh và nút Copy giá trị từng dòng.
- **Cookies**: Bảng phân tích chi tiết các header `Set-Cookie` (Name, Value, Domain, Path, Expires/Max-Age, Secure, HttpOnly, SameSite).
- **Tests**: Hiển thị kết quả Pass/Fail của các Assertions và danh sách biến đã trích xuất sang Active Environment / OS Secret Vault.
- **Response Diff (Pin & Diff)**: Bấm **Pin** trên thanh Response Meta Bar để ghim một phản hồi làm Baseline, sau đó bấm **Diff** trên bất kỳ tab nào khác (hoặc so sánh trực tiếp giữa 2 tab `Dev` vs `Prod`) để xem khác biệt từng dòng (`+` / `-`) kèm tùy chọn *Only changes*.
- **Tự nhận diện tên file tải về**: Khi server gửi header `Content-Disposition` (`filename*=` chuẩn RFC 5987 hoặc `filename=`), RustAPI tự gợi ý đúng tên tệp gốc khi bấm Save / Download.

### Tải Response lớn trực tiếp ra đĩa (Streaming Download)
- Để bảo vệ RAM không bị tràn khi gọi endpoint trả về file hàng chục/trăm MB, RustAPI mặc định chỉ nạp trước **`2 MiB`** vào vùng preview và hiện banner thông báo kèm nút **Download Full Response**.
- Khi bấm tải và chọn vị trí lưu, Rust stream trực tiếp dữ liệu ra ổ đĩa (không giữ trong RAM), hiển thị thanh tiến độ **`%`**, dung lượng đã tải và tốc độ **`MB/s`**, kèm nút **Cancel** để hủy ngang (tự dọn sạch file tải dở).

### History Sidebar
- Mọi HTTP request sau khi chạy đều tự lưu vào SQLite (**tự che thành `***REDACTED***`** với mọi header nhạy cảm và biến Secret).
- Hỗ trợ tìm kiếm nhanh theo URL, lọc theo Method (`ALL`, `GET`, `POST`...), click vào 1 mục để mở lại cấu hình request trong tab mới, bấm nút **Play** để mở và gửi lại ngay, xóa từng mục hoặc **Clear All** (bấm 2 lần để xác nhận).

---

## 5. Collections, Folders & Import / Export

### Tổ chức Collections & Folders
1. Mở tab **Collections** ở Activity Rail bên trái.
2. Bấm **`+`** để tạo Collection mới.
3. Lưu request đang mở bằng nút **Save** hoặc `Ctrl+S` (`⌘S`) → đặt tên, chọn Collection & Folder (có thể tạo nhanh Collection mới ngay trong hộp thoại Save).
4. Khi **Smart Auto-Save** được bật trong Settings, mọi chỉnh sửa trên Saved Request sẽ tự động lưu vào SQLite sau `1.5 giây` ngừng gõ.

### Click chuột phải (Context Menu) trong cây Collections
Click chuột phải lên bất kỳ **Collection**, **Folder** hoặc **Request** nào để thao tác nhanh:
- **Trên Collection**: `New Request`, `New Folder`, **`Run Collection...`** (mở **Collection Runner** chạy tuần tự toàn bộ request với Iterations, Delay, Stop on Failure & Export Report JSON), **`Edit Auth...`** (thiết lập Auth kế thừa), `Rename Collection`, `Export Postman v2.1`, `Delete Collection`.
- **Trên Folder**: `New Request`, `New Subfolder`, **`Run Folder...`**, **`Edit Auth...`**, `Rename Folder`, `Move Folder...` (di chuyển cả cây thư mục con sang thư mục/Collection khác, tự chặn vòng lặp), `Delete Folder`.
- **Trên Request**: `Open Request`, **`Copy as cURL`**, `Rename`, `Duplicate`, `Move...`, `Delete Request`.

### Import & Export
- **Import**: Bấm nút mũi tên lên (**Import**) ở góc trên phải sidebar Collections để mở menu chọn:
  1. **Import cURL**: Dán lệnh cURL nhiều dòng (Bash / CMD / PowerShell) để mở thành tab mới (hoặc dùng `Ctrl+K` → *Import cURL from Clipboard*).
  2. **Postman Collection v2.1 (`.json`)**: Nhập nguyên cấu trúc thư mục đa cấp, request, headers, auth và body.
  3. **OpenAPI 3.x / Swagger 2.0 (`.yaml`, `.yml`, `.json`)**:
     - Hỗ trợ chuẩn OpenAPI `3.0.x`, `3.1.x` và Swagger `2.0`.
     - Tự gom request vào các Folder theo `tags`, chuyển `{id}` thành `{{id}}`, giải mã `$ref` nội bộ an toàn (chặn external `$ref` để bảo mật), tự sinh ví dụ JSON/FormData/UrlEncoded body và ánh xạ Security Schemes.
     - Tích chọn **`Create companion Environment (base_url)`** để tự tạo sẵn một Environment đi kèm chứa `base_url` của API spec đó.
- **Export**: Click chuột phải lên Collection (hoặc bấm icon Download khi hover) → **Export Postman v2.1** để xuất ra file `.postman_collection.json`.

---

## 6. Environments, Biến `{{variables}}` & Biến Bí mật

### Cách hoạt động
Environment giúp bạn viết request **1 lần duy nhất** bằng `{{tên_biến}}`, rồi chỉ cần đổi dropdown môi trường ở góc trên phải (`Dev` ↔ `Staging` ↔ `Prod`) mà không cần sửa từng request.

- **Phạm vi hỗ trợ `{{biến}}`**: URL, Query Params, Headers, Auth, Body (`JSON`, `Text`, `URL Encoded`, `Form Data`), Proxy URL và toàn bộ phần Handshake của WebSocket.
- **Phân giải 1 lượt ở Rust Backend**: Giá trị biến chỉ được thay thế ngay lúc gửi request; trên tab của bạn vẫn giữ nguyên chữ `{{biến}}`.
- **4 biến động dựng sẵn** (dùng trực tiếp không cần khai báo):
  - `{{$uuid}}` hoặc `{{$guid}}`: UUID v4 ngẫu nhiên mỗi lần gửi.
  - `{{$timestamp}}`: Unix timestamp theo giây.
  - `{{$isoTimestamp}}`: Thời gian UTC chuẩn ISO-8601 (vd `2026-12-03T08:15:00Z`).

### Ví dụ nhanh: Chuyển đổi `Dev` ↔ `Prod`
1. Mở sidebar **Environments** → bấm **`+`** tạo 2 môi trường `Dev` và `Prod`:
   - **`Dev`**: `base_url` = `http://localhost:3000`, `api_token` = `dev_key_123` (bấm icon ổ khóa đánh dấu **Secret 🔒**).
   - **`Prod`**: `base_url` = `https://api.myapp.com`, `api_token` = `live_sk_999` (**Secret 🔒**).
   - Bấm **Save** cho từng môi trường.
2. Tạo request: `POST` `{{base_url}}/v1/orders`, tab **Auth → Bearer Token**: `{{api_token}}`, header `X-Request-Id: {{$uuid}}`.
3. Chọn `Dev` ở dropdown góc trên phải → bấm **Send** để gọi localhost. Đổi sang `Prod` → bấm **Send** lại để gọi server production.

### Bảo mật cho biến Secret (🔒)
- Mọi biến có bật biểu tượng ổ khóa **Secret** được lưu trực tiếp trong **Windows Credential Manager** (Windows) hoặc **macOS Login Keychain** (macOS) — **không bao giờ lưu plaintext vào SQLite, History, log hay file Backup `.db`**.
- Có thể bấm icon hình con mắt để xem tạm giá trị bí mật trong lúc chỉnh sửa (tự xóa khỏi bộ nhớ hiển thị khi chuyển tab/đóng panel).
- Hỗ trợ **Import / Export Postman Environment (`.json`)**: khi export, các biến Secret tự động được xuất giá trị rỗng để tránh rò rỉ khóa.

---

## 7. WebSocket Client độc lập

1. Bấm biểu tượng **WebSocket** (phích cắm) trên Activity Rail bên trái.
2. Nhập địa chỉ `ws://` hoặc `wss://` (hỗ trợ `{{variables}}`), mở các tab cấu hình bên dưới để thêm:
   - **Params / Headers / Auth**: Tùy biến query params, handshake headers và xác thực gửi trong bước HTTP Upgrade.
   - **Subprotocols** & **Verify TLS**: Nhập danh sách subprotocols cách nhau bằng dấu phẩy; mặc định dùng chung các chứng chỉ **Custom CA** đã bật trong Settings.
3. Bấm **Connect** để mở kết nối; bấm **Save** nếu muốn lưu endpoint vào mục **Saved Presets** ở sidebar bên trái để gọi lại 1-click.
4. **Gửi & nhận khung dữ liệu**:
   - Hỗ trợ gửi **Text / JSON** (có nút Beautify & kiểm tra cú pháp JSON), **Binary (Base64)**, và **Ping** (client tự động trả **Pong** khi server gửi Ping).
   - Tab **Handshake** hiển thị đầy đủ HTTP 101 Switching Protocols response headers.
   - **Message Log**: Dùng virtual scroll hiển thị mượt tối đa `2.000` tin nhắn/phiên; hỗ trợ lọc theo chiều (`All` / `Incoming` / `Outgoing` / `System`), tìm kiếm theo nội dung, công tắc **Auto-scroll** và nút **Clear**.
   - Click vào bất kỳ dòng tin nhắn nào để mở **Detail Inspector** (tự pretty-print JSON ở chế độ chỉ đọc + nút **Copy**).
5. **Chạy nền song song**: Bạn có thể mở nhiều phiên WebSocket cùng lúc và chuyển tự do về các tab HTTP — kết nối WebSocket vẫn giữ sống ở nền (có chấm xanh báo trên Activity Rail) và tự ngắt sạch khi thoát ứng dụng.

---

## 8. Cài đặt, Proxy Profiles, Custom CA & Backup / Restore

Bấm biểu tượng **Settings (bánh răng)** ở góc dưới trái:

### Tab General
- Bật/tắt **Smart Auto-Save Saved Requests**, **Verify TLS Certificates by Default**, **Warn on Remote Plaintext HTTP**.
- Tinh chỉnh **Default Timeout (ms)**, **Max Redirects**, **Max Preview (MiB)** và **History Retention Limit** (`10 – 10.000` mục).
- **Runtime Diagnostics (Rust Host)**: Hiển thị thời gian khởi tạo từng pha của backend (ms), mức tiêu thụ RAM thực của tiến trình Rust, số phiên WebSocket đang mở và số HTTP connection pool đang hoạt động.

### Tab Network & TLS
- **Proxy Profiles**:
  - Thêm nhiều cấu hình Proxy tái sử dụng (`http`, `https`, `socks5`, `socks5h` phân giải DNS qua proxy), danh sách bỏ qua `No Proxy` (vd `localhost,127.0.0.1,.internal.local`).
  - Hỗ trợ xác thực Username/Password (mật khẩu lưu an toàn trong **Windows Credential Manager / macOS Keychain**, hiển thị nhãn **`Vault Auth`**).
  - Bấm biểu tượng ngôi sao (**Set as Global Default**) để áp dụng mặc định cho mọi request chọn chế độ `Inherit Global Default`.
- **Custom CA Certificates (HTTPS & WSS)**:
  - Bấm **Import PEM / CRT** để nhập chứng chỉ Root/Intermediate CA nội bộ (`.pem`, `.crt`, `.cer`, hỗ trợ chuỗi nhiều chứng chỉ).
  - Chứng chỉ được **gộp chung** vào kho tin cậy hệ điều hành cho cả HTTP và WebSocket (giúp gọi server nội bộ HTTPS/WSS an toàn mà không cần tắt Verify TLS).
  - Bật/tắt từng chứng chỉ bằng công tắc Switch. RustAPI **từ chối cứng** mọi tệp có chứa `PRIVATE KEY`.

### Tab Cookies (Cookie Jar Manager)
- Xem, tìm kiếm theo domain/tên, thêm thủ công, xóa từng cookie hoặc **Clear All** toàn bộ cookie lưu trong SQLite Cookie Jar.
- Cookie đánh dấu `Secure` chỉ bao giờ được gửi qua `https://`, và mọi `Max-Age=0` từ server sẽ tự động xóa cookie tương ứng.

### Tab Backup & Restore
- **Backup Database (`.db`)**: Xuất toàn bộ dữ liệu (Collections, Folders, Requests, Environments, History, Settings, Proxy Profiles, CA Certs, WS Presets) ra 1 file `.db` duy nhất nhất quán bằng SQLite `VACUUM INTO`.
- **Restore Database (`.db`)**: Khôi phục trực tiếp mà không cần khởi động lại ứng dụng. RustAPI tự chạy `PRAGMA integrity_check` kiểm tra tính toàn vẹn file backup, tự tạo bản dự phòng `.bak.db` trước khi ghi đè, và tự nâng cấp schema nếu bạn khôi phục từ bản backup đời cũ.
- *Lưu ý bảo mật*: Các giá trị biến **Secret** và **Proxy Password** không bao giờ được ghi vào file `.db` backup.

---

## 9. Câu hỏi thường gặp & Xử lý sự cố

- **macOS báo `"RustAPI" is damaged and can't be opened` hoặc không xác minh được nhà phát triển?**
  Xem [Mục 1 (macOS)](#trên-macos-apple-silicon-m1m4--intel-x64): mở Terminal chạy `xattr -cr /Applications/RustAPI.app` (chỉ cần làm 1 lần sau khi kéo vào Applications).
- **Gọi API nội bộ HTTPS/WSS bị lỗi chứng chỉ TLS?**
  Vào **Settings → Network & TLS → Custom CA Certificates**, nhập file Root/Intermediate CA `.pem`/`.crt` của công ty và bật công tắc. Tránh tắt `Verify TLS` toàn cục trừ khi debug tạm thời trên `localhost`.
- **Thấy cảnh báo `Unresolved variables: {{...}}` sau khi gửi request?**
  Kiểm tra 3 điểm: (1) Đã chọn đúng Environment ở dropdown góc trên phải chưa; (2) Tên biến có gõ khớp chính xác chữ hoa/thường chưa; (3) Ô checkbox bật dòng biến đó trong panel Environments đã được tích chưa (và đã bấm **Save**).
- **Response lớn bị cắt ở `2 MiB`?**
  Đây là cơ chế chống tràn RAM mặc định. Bấm **Download Full Response** trên banner vàng để stream trọn vẹn file ra ổ đĩa, hoặc tăng **Max Preview (MiB)** trong Settings (tối đa `20 MiB`).
- **Chuyển dữ liệu RustAPI sang máy tính khác như thế nào?**
  Vào **Settings → Backup & Restore → Backup Database (`.db`)**, mang file `.db` sang máy mới rồi dùng **Restore Database (`.db`)**. Sau đó nhập lại các biến Secret và mật khẩu Proxy vào OS Credential Manager / Keychain của máy mới.
