use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use rustapi_lib::database::backup::{backup_database, validate_backup_file};
use rustapi_lib::database::pool::{DbManager, init_sqlite_pool, run_shutdown_optimize};
use rustapi_lib::database::repositories::history_repo;
use rustapi_lib::diagnostics::sample_process_memory;
use rustapi_lib::http::engine::HttpEngine;
use rustapi_lib::models::history::NewHistoryEntry;
use rustapi_lib::models::http::{
    AuthConfig, HttpMethod, HttpRequestInput, RequestBody, RequestSettings,
};
use rustapi_lib::models::settings::AppSettings;
use rustapi_lib::websocket::manager::{WebSocketManager, WsEventSink, WsResolvedMeta};
use rustapi_lib::websocket::models::{
    WsConnectInput, WsDirection, WsEvent, WsFrameKind, WsPayloadKind, WsSendInput,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::unbounded_channel;
use tokio_tungstenite::accept_hdr_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use uuid::Uuid;

fn bytes_to_mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn parse_content_length(header_text: &str) -> usize {
    for line in header_text.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
            && let Ok(n) = v.trim().parse::<usize>()
        {
            return n;
        }
    }
    0
}

/// Spawns a secondary origin server used to verify cross-origin redirect credential stripping.
async fn spawn_redirect_target_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind target");
    let addr = listener.local_addr().expect("target addr");

    let handle = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.set_nodelay(true);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let mut pending = Vec::with_capacity(4096);
                while let Ok(n) = socket.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    pending.extend_from_slice(&buf[..n]);
                    if let Some(pos) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                        let req_head = String::from_utf8_lossy(&pending[..pos]).to_lowercase();
                        let leaked_auth = req_head.contains("\r\nauthorization:");
                        let resp = if leaked_auth {
                            "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 11\r\nConnection: close\r\n\r\nAUTH LEAKED"
                        } else {
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 19\r\nConnection: close\r\n\r\n{\"redirect\":\"safe\"}"
                        };
                        let _ = socket.write_all(resp.as_bytes()).await;
                        break;
                    }
                }
            });
        }
    });

    (format!("http://{addr}"), handle)
}

/// Spawns a multi-route HTTP/1.1 keep-alive mock server covering normal JSON, POST echo,
/// cross-origin redirect, 3 MiB large body truncation, and slow responses for timeout/cancel.
async fn spawn_soak_http_server(
    redirect_target_base: String,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind soak http");
    let addr = listener.local_addr().expect("soak http addr");
    let target_base = Arc::new(redirect_target_base);

    let json_ok = Arc::new(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 27\r\nConnection: keep-alive\r\n\r\n{\"ok\":true,\"soak\":\"active\"}".to_vec(),
    );

    let handle = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.set_nodelay(true);
            let target = Arc::clone(&target_base);
            let ok_resp = Arc::clone(&json_ok);

            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let mut pending = Vec::with_capacity(4096);
                while let Ok(n) = socket.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    pending.extend_from_slice(&buf[..n]);

                    while let Some(pos) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                        let header_str = String::from_utf8_lossy(&pending[..pos]).to_string();
                        let content_len = parse_content_length(&header_str);
                        let total_needed = pos + 4 + content_len;
                        if pending.len() < total_needed {
                            break;
                        }
                        let path = header_str
                            .lines()
                            .next()
                            .and_then(|line| line.split_whitespace().nth(1))
                            .unwrap_or("/")
                            .to_string();
                        pending.drain(..total_needed);

                        match path.as_str() {
                            "/json" | "/echo" => {
                                if socket.write_all(&ok_resp).await.is_err() {
                                    return;
                                }
                            }
                            "/redirect" => {
                                let resp = format!(
                                    "HTTP/1.1 302 Found\r\nLocation: {target}/target\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n"
                                );
                                if socket.write_all(resp.as_bytes()).await.is_err() {
                                    return;
                                }
                            }
                            "/large" => {
                                let total_bytes = 3 * 1024 * 1024usize;
                                let head = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {total_bytes}\r\nConnection: close\r\n\r\n"
                                );
                                if socket.write_all(head.as_bytes()).await.is_err() {
                                    return;
                                }
                                let chunk = vec![b'A'; 64 * 1024];
                                for _ in 0..(total_bytes / chunk.len()) {
                                    if socket.write_all(&chunk).await.is_err() {
                                        return;
                                    }
                                }
                                let _ = socket.shutdown().await;
                                return;
                            }
                            "/slow" => {
                                tokio::time::sleep(Duration::from_secs(2)).await;
                                let _ = socket.write_all(&ok_resp).await;
                                return;
                            }
                            _ => {
                                let resp = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n";
                                if socket.write_all(resp).await.is_err() {
                                    return;
                                }
                            }
                        }
                    }
                }
            });
        }
    });

    (format!("http://{addr}"), handle)
}

/// Spawns a WebSocket echo server supporting normal close (`/echo`) and abrupt server TCP drop
/// after echoing N frames (`/drop-after-20`).
async fn spawn_soak_ws_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind soak ws");
    let addr = listener.local_addr().expect("soak ws addr");

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let _ = stream.set_nodelay(true);
            tokio::spawn(async move {
                let mut path = String::from("/echo");
                #[allow(clippy::result_large_err)]
                let callback = |req: &Request, resp: Response| {
                    path = req.uri().path().to_string();
                    Ok(resp)
                };
                let Ok(mut ws) = accept_hdr_async(stream, callback).await else {
                    return;
                };
                let drop_limit: Option<usize> = if path == "/drop-after-20" {
                    Some(20)
                } else {
                    None
                };
                let mut echoed = 0usize;
                while let Some(Ok(msg)) = ws.next().await {
                    match msg {
                        Message::Text(t) => {
                            if ws.send(Message::Text(t)).await.is_err() {
                                break;
                            }
                            echoed += 1;
                            if drop_limit.is_some_and(|lim| echoed >= lim) {
                                // Abruptly drop TCP stream without Close frame
                                drop(ws);
                                return;
                            }
                        }
                        Message::Close(cf) => {
                            let _ = ws.send(Message::Close(cf)).await;
                            break;
                        }
                        _ => {}
                    }
                }
            });
        }
    });

    (format!("ws://{addr}"), handle)
}

fn make_history_entry(seq: usize) -> NewHistoryEntry {
    let payload_pad = "x".repeat(1536);
    NewHistoryEntry {
        request_id: None,
        method: "POST".to_string(),
        url: format!("https://api.example.com/v1/soak/{seq}"),
        status_code: Some(200),
        status_text: Some("OK".to_string()),
        duration_ms: 14,
        ttfb_ms: Some(5),
        response_size_bytes: 2048,
        request_snapshot_json: format!(r#"{{"seq":{seq},"pad":"{payload_pad}"}}"#),
        response_headers_json: r#"[{"key":"content-type","value":"application/json"}]"#.to_string(),
        error_message: None,
    }
}

/// Fast smoke soak test executed in regular `cargo test` (< 0.5s) to catch regressions early.
#[tokio::test]
async fn smoke_soak_http_ws_and_sqlite_zero_leaks() {
    let (target_url, target_srv) = spawn_redirect_target_server().await;
    let (http_url, http_srv) = spawn_soak_http_server(target_url).await;
    let (ws_url, ws_srv) = spawn_soak_ws_server().await;

    let engine = HttpEngine::new().expect("engine");
    let defaults = AppSettings::default();

    // 40 mixed HTTP calls including redirect + timeout
    for i in 0..40usize {
        if i == 10 {
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{http_url}/redirect"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::Bearer {
                            token: "soak-secret-token".to_string(),
                        },
                        body: RequestBody::None,
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("redirect must succeed");
            assert_eq!(out.status_code, 200);
        } else if i == 20 {
            let err = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: Some("smoke-timeout".to_string()),
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{http_url}/slow"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
                        body: RequestBody::None,
                        settings: RequestSettings {
                            timeout_ms: Some(40),
                            ..RequestSettings::default()
                        },
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await;
            assert!(err.is_err());
        } else {
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{http_url}/json"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
                        body: RequestBody::None,
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("json");
            assert_eq!(out.status_code, 200);
        }
    }
    assert_eq!(engine.active_request_count(), 0);
    assert!(engine.custom_client_cache_len() <= 8);

    // 5 WebSocket session churns
    let ws_manager = WebSocketManager::new();
    for i in 0..5usize {
        let sid = format!("smoke-ws-{i}");
        let (tx, mut rx) = unbounded_channel::<WsEvent>();
        let sink: WsEventSink = Arc::new(move |ev| {
            let _ = tx.send(ev);
        });
        ws_manager
            .connect_with_sink(
                WsConnectInput {
                    session_id: sid.clone(),
                    url: format!("{ws_url}/echo"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    subprotocols: vec![],
                    verify_tls: Some(true),
                    timeout_ms: Some(5_000),
                },
                WsResolvedMeta::default(),
                true,
                &[],
                sink,
            )
            .await
            .expect("ws connect");
        while let Some(ev) = rx.recv().await {
            if matches!(ev, WsEvent::Connected { .. }) {
                break;
            }
        }
        ws_manager
            .send(WsSendInput {
                session_id: sid.clone(),
                kind: WsPayloadKind::Text,
                payload: format!("hello-{i}"),
            })
            .await
            .expect("ws send");
        while let Some(ev) = rx.recv().await {
            if matches!(
                ev,
                WsEvent::Message {
                    direction: WsDirection::Incoming,
                    ..
                }
            ) {
                break;
            }
        }
        ws_manager.disconnect(&sid, Some(1000), None).await;
    }
    assert_eq!(ws_manager.active_session_count().await, 0);
    assert!(ws_manager.list_sessions().await.is_empty());

    // 40 SQLite WAL inserts pruned to 20
    let temp_dir = std::env::temp_dir().join(format!("rustapi-smoke-soak-{}", Uuid::now_v7()));
    let db_path = temp_dir.join("rustapi.db");
    let pool = init_sqlite_pool(&db_path).await.expect("pool");
    for i in 0..40usize {
        history_repo::insert_and_prune(&pool, &make_history_entry(i), 20)
            .await
            .expect("insert_and_prune");
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM request_history")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(count, 20);
    run_shutdown_optimize(&pool).await;
    pool.close().await;
    let _ = std::fs::remove_dir_all(&temp_dir);

    http_srv.abort();
    target_srv.abort();
    ws_srv.abort();
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test soak_tests -- --ignored --nocapture --test-threads=1"]
async fn soak_http_engine_5000_cycles_no_memory_or_token_leak() {
    let (target_url, target_srv) = spawn_redirect_target_server().await;
    let (base_url, http_srv) = spawn_soak_http_server(target_url).await;
    let engine = Arc::new(HttpEngine::new().expect("engine"));
    let defaults = AppSettings::default();

    let total_cycles = 5_000usize;
    let start = Instant::now();

    let mut mem_at_500 = 0u64;
    let mut mem_at_2500 = 0u64;
    let mut redirect_count = 0usize;
    let mut cancel_timeout_count = 0usize;
    let mut large_truncated_count = 0usize;

    for i in 1..=total_cycles {
        if i % 250 == 0 {
            // 3 MiB response truncated to 2 MiB preview (tests preview cap + memory drop)
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{base_url}/large"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
                        body: RequestBody::None,
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("large truncated");
            assert_eq!(out.status_code, 200);
            assert!(out.is_truncated, "3 MiB body must truncate at 2 MiB preview");
            large_truncated_count += 1;
        } else if i % 100 == 0 {
            // Alternate deliberate client timeout and explicit in-flight cancellation
            if (i / 100) % 2 == 0 {
                let exec_id = format!("soak-cancel-{i}");
                let eng = Arc::clone(&engine);
                let cancel_id = exec_id.clone();
                let cancel_task = tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(15)).await;
                    let _ = eng.cancel(&cancel_id);
                });
                let res = engine
                    .execute(
                        &HttpRequestInput {
                            execution_id: Some(exec_id),
                            request_id: None,
                            method: HttpMethod::Get,
                            url: format!("{base_url}/slow"),
                            query_params: vec![],
                            headers: vec![],
                            auth: AuthConfig::None,
                            body: RequestBody::None,
                            settings: RequestSettings {
                                timeout_ms: Some(5_000),
                                ..RequestSettings::default()
                            },
            post_response: Default::default(),
                        },
                        &defaults,
                    )
                    .await;
                let _ = cancel_task.await;
                assert!(res.is_err(), "cancelled request must fail cleanly");
            } else {
                let res = engine
                    .execute(
                        &HttpRequestInput {
                            execution_id: Some(format!("soak-timeout-{i}")),
                            request_id: None,
                            method: HttpMethod::Get,
                            url: format!("{base_url}/slow"),
                            query_params: vec![],
                            headers: vec![],
                            auth: AuthConfig::None,
                            body: RequestBody::None,
                            settings: RequestSettings {
                                timeout_ms: Some(25),
                                ..RequestSettings::default()
                            },
            post_response: Default::default(),
                        },
                        &defaults,
                    )
                    .await;
                assert!(res.is_err(), "timed-out request must fail cleanly");
            }
            cancel_timeout_count += 1;
        } else if i % 50 == 0 {
            // Cross-origin redirect with Bearer auth (target returns 500 if auth leaks)
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{base_url}/redirect"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::Bearer {
                            token: format!("secret-token-{i}"),
                        },
                        body: RequestBody::None,
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("cross-origin redirect");
            assert_eq!(out.status_code, 200);
            redirect_count += 1;
        } else if i % 200 == 1 {
            // Vary non-default TLS flag to exercise bounded custom client cache (cap <= 8)
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{base_url}/json"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
                        body: RequestBody::None,
                        settings: RequestSettings {
                            verify_tls: Some(false),
                            ..RequestSettings::default()
                        },
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("custom client req");
            assert_eq!(out.status_code, 200);
        } else if i % 2 == 0 {
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Post,
                        url: format!("{base_url}/echo"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
                        body: RequestBody::Json {
                            content: format!(r#"{{"cycle":{i},"payload":"rustapi-soak"}}"#),
                        },
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("post json");
            assert_eq!(out.status_code, 200);
        } else {
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method: HttpMethod::Get,
                        url: format!("{base_url}/json"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
                        body: RequestBody::None,
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("get json");
            assert_eq!(out.status_code, 200);
        }

        if i == 500 {
            mem_at_500 = sample_process_memory().private_bytes;
        } else if i == 2_500 {
            mem_at_2500 = sample_process_memory().private_bytes;
        }
    }

    let mem_at_5000 = sample_process_memory().private_bytes;
    let growth_mib = bytes_to_mib(mem_at_5000.saturating_sub(mem_at_500));
    let active_tokens = engine.active_request_count();
    let custom_cache = engine.custom_client_cache_len();

    println!(
        "[SOAK HTTP 5,000 cycles] {:.2}s | redirects={} cancel/timeout={} large_trunc={} | active_tokens={} custom_cache={} | PrivateRAM @500={:.2}MiB @2500={:.2}MiB @5000={:.2}MiB (post-warmup delta={:+.2}MiB)",
        start.elapsed().as_secs_f64(),
        redirect_count,
        cancel_timeout_count,
        large_truncated_count,
        active_tokens,
        custom_cache,
        bytes_to_mib(mem_at_500),
        bytes_to_mib(mem_at_2500),
        bytes_to_mib(mem_at_5000),
        (mem_at_5000 as f64 - mem_at_500 as f64) / (1024.0 * 1024.0),
    );

    assert_eq!(active_tokens, 0, "CancellationRegistry leaked active tokens");
    assert!(
        custom_cache <= 8,
        "Custom HTTP client cache exceeded bound 8: {custom_cache}"
    );
    assert!(
        growth_mib < 15.0,
        "HTTP 5,000-cycle soak exceeded 15 MiB post-warmup RAM growth: {growth_mib:.2} MiB"
    );

    http_srv.abort();
    target_srv.abort();
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test soak_tests -- --ignored --nocapture --test-threads=1"]
async fn soak_websocket_200_session_churn_no_leak() {
    let (ws_base, ws_srv) = spawn_soak_ws_server().await;
    let manager = WebSocketManager::new();

    let total_sessions = 200usize;
    let frames_per_session = 20usize;
    let start = Instant::now();

    let mut mem_at_25 = 0u64;
    let mut mem_at_100 = 0u64;
    let mut total_roundtrips = 0usize;

    for i in 1..=total_sessions {
        let mode = i % 3;
        let (sid, route) = match mode {
            0 => (format!("soak-clean-{i}"), "/echo"),
            1 => (format!("soak-drop-{i}"), "/drop-after-20"),
            _ => ("soak-reconnect-shared".to_string(), "/echo"),
        };

        let (tx, mut rx) = unbounded_channel::<WsEvent>();
        let sink: WsEventSink = Arc::new(move |ev| {
            let _ = tx.send(ev);
        });

        manager
            .connect_with_sink(
                WsConnectInput {
                    session_id: sid.clone(),
                    url: format!("{ws_base}{route}"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    subprotocols: vec![],
                    verify_tls: Some(true),
                    timeout_ms: Some(5_000),
                },
                WsResolvedMeta::default(),
                true,
                &[],
                sink,
            )
            .await
            .expect("soak ws connect");

        // Wait for Connected
        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(ev) = rx.recv().await {
                if matches!(ev, WsEvent::Connected { .. }) {
                    break;
                }
            }
        })
        .await
        .expect("connected event timeout");

        for f in 0..frames_per_session {
            manager
                .send(WsSendInput {
                    session_id: sid.clone(),
                    kind: WsPayloadKind::Text,
                    payload: format!(r#"{{"session":{i},"frame":{f},"data":"soak-payload"}}"#),
                })
                .await
                .expect("soak ws send");

            tokio::time::timeout(Duration::from_secs(5), async {
                while let Some(ev) = rx.recv().await {
                    if matches!(
                        ev,
                        WsEvent::Message {
                            direction: WsDirection::Incoming,
                            kind: WsFrameKind::Text,
                            ..
                        }
                    ) {
                        break;
                    }
                }
            })
            .await
            .expect("incoming frame timeout");
            total_roundtrips += 1;
        }

        match mode {
            0 => {
                manager
                    .disconnect(&sid, Some(1000), Some("soak normal close".to_string()))
                    .await;
            }
            1 => {
                // Server abruptly dropped after 20 echoed frames; wait for Closed/Error cleanup
                let _ = tokio::time::timeout(Duration::from_secs(3), async {
                    while let Some(ev) = rx.recv().await {
                        if matches!(ev, WsEvent::Closed { .. } | WsEvent::Error { .. }) {
                            break;
                        }
                    }
                })
                .await;
            }
            _ => {
                // Leave "soak-reconnect-shared" open so the next mode-2 iteration tests same-ID reconnect replacement
            }
        }

        if i == 25 {
            mem_at_25 = sample_process_memory().private_bytes;
        } else if i == 100 {
            mem_at_100 = sample_process_memory().private_bytes;
        }
    }

    // Close the final shared reconnect session cleanly
    manager
        .disconnect("soak-reconnect-shared", Some(1000), Some("soak end".to_string()))
        .await;

    // Allow any final reader task teardown to settle (bounded poll <= 1s)
    for _ in 0..50 {
        if manager.active_session_count().await == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let mem_at_200 = sample_process_memory().private_bytes;
    let growth_mib = bytes_to_mib(mem_at_200.saturating_sub(mem_at_25));
    let remaining = manager.list_sessions().await;

    println!(
        "[SOAK WS 200 sessions / {} roundtrips] {:.2}s | remaining_sessions={} | PrivateRAM @25={:.2}MiB @100={:.2}MiB @200={:.2}MiB (post-warmup delta={:+.2}MiB)",
        total_roundtrips,
        start.elapsed().as_secs_f64(),
        remaining.len(),
        bytes_to_mib(mem_at_25),
        bytes_to_mib(mem_at_100),
        bytes_to_mib(mem_at_200),
        (mem_at_200 as f64 - mem_at_25 as f64) / (1024.0 * 1024.0),
    );

    assert!(
        remaining.is_empty(),
        "WebSocketManager leaked {} active sessions",
        remaining.len()
    );
    assert!(
        growth_mib < 15.0,
        "WS 200-session soak exceeded 15 MiB post-warmup RAM growth: {growth_mib:.2} MiB"
    );

    ws_srv.abort();
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test soak_tests -- --ignored --nocapture --test-threads=1"]
async fn soak_sqlite_history_retention_and_wal_bound() {
    let temp_dir = std::env::temp_dir().join(format!("rustapi-sql-soak-{}", Uuid::now_v7()));
    let db_path = temp_dir.join("rustapi.db");
    let pool = init_sqlite_pool(&db_path).await.expect("init wal db");
    let db_manager = DbManager::new(Some(db_path.clone()), pool.clone());

    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let total_writes = 2_500usize;
    let retention_cap = 500u32;
    let start = Instant::now();

    let mut mem_at_500 = 0u64;
    let mut max_wal_bytes = 0u64;
    let mut backups_verified = 0usize;

    for i in 1..=total_writes {
        history_repo::insert_and_prune(&pool, &make_history_entry(i), retention_cap)
            .await
            .expect("insert_and_prune");

        if i % 100 == 0
            && let Ok(meta) = std::fs::metadata(&wal_path)
        {
            max_wal_bytes = max_wal_bytes.max(meta.len());
        }

        if i % 500 == 0 {
            if i == 500 {
                mem_at_500 = sample_process_memory().private_bytes;
            }
            let backup_file = temp_dir.join(format!("backup-{i}.db"));
            let res = backup_database(&db_manager, &backup_file)
                .await
                .expect("VACUUM INTO backup");
            assert!(res.bytes_written > 0);
            validate_backup_file(&backup_file)
                .await
                .expect("backup integrity_check == ok");
            backups_verified += 1;
            let _ = std::fs::remove_file(&backup_file);
        }
    }

    let final_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM request_history")
        .fetch_one(&pool)
        .await
        .expect("count history");
    let final_wal_bytes = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    max_wal_bytes = max_wal_bytes.max(final_wal_bytes);

    let mem_end = sample_process_memory().private_bytes;
    let growth_mib = bytes_to_mib(mem_end.saturating_sub(mem_at_500));

    println!(
        "[SOAK SQLite 2,500 writes + 5 VACUUM INTO backups] {:.2}s | final_rows={} (cap={}) | max_wal={:.2}MiB final_wal={:.2}MiB | backups_ok={} | PrivateRAM @500={:.2}MiB @2500={:.2}MiB (delta={:+.2}MiB)",
        start.elapsed().as_secs_f64(),
        final_rows,
        retention_cap,
        bytes_to_mib(max_wal_bytes),
        bytes_to_mib(final_wal_bytes),
        backups_verified,
        bytes_to_mib(mem_at_500),
        bytes_to_mib(mem_end),
        (mem_end as f64 - mem_at_500 as f64) / (1024.0 * 1024.0),
    );

    assert_eq!(
        final_rows,
        i64::from(retention_cap),
        "history retention cap violated"
    );
    assert_eq!(backups_verified, 5);
    assert!(
        max_wal_bytes < 16 * 1024 * 1024,
        "WAL file grew unbounded: {:.2} MiB",
        bytes_to_mib(max_wal_bytes)
    );
    assert!(
        growth_mib < 15.0,
        "SQLite soak exceeded 15 MiB post-warmup RAM growth: {growth_mib:.2} MiB"
    );

    run_shutdown_optimize(&pool).await;
    pool.close().await;
    let _ = std::fs::remove_dir_all(&temp_dir);
}
