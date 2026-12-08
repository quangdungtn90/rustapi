use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use rustapi_lib::database::pool::{begin_write_tx, init_sqlite_pool};
use rustapi_lib::database::repositories::history_repo;
use rustapi_lib::diagnostics::sample_process_memory;
use rustapi_lib::http::engine::{DownloadProgressSink, HttpEngine};
use rustapi_lib::models::history::NewHistoryEntry;
use rustapi_lib::models::http::{
    AuthConfig, HttpMethod, HttpRequestInput, RequestBody, RequestSettings,
};
use rustapi_lib::models::settings::AppSettings;
use rustapi_lib::services::collection_service;
use rustapi_lib::websocket::manager::{WebSocketManager, WsEventSink, WsResolvedMeta};
use rustapi_lib::websocket::models::{
    WsConnectInput, WsDirection, WsEvent, WsFrameKind, WsPayloadKind, WsSendInput,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::unbounded_channel;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

fn percentile_ms(sorted_us: &[u128], p: f64) -> f64 {
    if sorted_us.is_empty() {
        return 0.0;
    }
    let idx = ((sorted_us.len() - 1) as f64 * p).round() as usize;
    sorted_us[idx.min(sorted_us.len() - 1)] as f64 / 1000.0
}

fn bytes_to_mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Spawns a persistent HTTP/1.1 keep-alive JSON responder on `127.0.0.1:0`.
async fn spawn_keepalive_json_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    let body = r#"{"status":"ok","engine":"rustapi","items":[1,2,3,4,5]}"#;
    let response_bytes = Arc::new(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
            body.len(),
            body
        )
        .into_bytes(),
    );

    let handle = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.set_nodelay(true);
            let resp = Arc::clone(&response_bytes);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let mut pending = Vec::with_capacity(4096);
                while let Ok(n) = socket.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    pending.extend_from_slice(&buf[..n]);
                    while let Some(pos) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                        pending.drain(..pos + 4);
                        if socket.write_all(&resp).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });

    (format!("http://{addr}"), handle)
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test perf_benchmarks -- --ignored --nocapture --test-threads=1"]
async fn bench_http_engine_keepalive_throughput() {
    let (base_url, server) = spawn_keepalive_json_server().await;
    let engine = Arc::new(HttpEngine::new().expect("engine"));
    let defaults = AppSettings::default();

    let template = HttpRequestInput {
        execution_id: None,
        request_id: None,
        method: HttpMethod::Get,
        url: format!("{base_url}/v1/bench"),
        query_params: vec![],
        headers: vec![],
        auth: AuthConfig::None,
        body: RequestBody::None,
        settings: RequestSettings::default(),
            post_response: Default::default(),
    };

    // Warm up TCP keep-alive pool
    for _ in 0..100 {
        let out = engine.execute(&template, &defaults).await.expect("warmup");
        assert_eq!(out.status_code, 200);
    }

    // 1. Sequential keep-alive latency & throughput (1,000 requests)
    let seq_count = 1_000usize;
    let mut seq_latencies_us = Vec::with_capacity(seq_count);
    let seq_start = Instant::now();
    for _ in 0..seq_count {
        let t0 = Instant::now();
        let out = engine.execute(&template, &defaults).await.expect("seq req");
        assert_eq!(out.status_code, 200);
        seq_latencies_us.push(t0.elapsed().as_micros());
    }
    let seq_elapsed = seq_start.elapsed();
    seq_latencies_us.sort_unstable();
    let seq_rps = seq_count as f64 / seq_elapsed.as_secs_f64();

    // 2. Concurrent keep-alive throughput (2,000 requests across 16 workers)
    let workers = 16usize;
    let per_worker = 125usize; // 2,000 total
    let conc_total = workers * per_worker;
    let conc_start = Instant::now();
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let eng = Arc::clone(&engine);
        let req = template.clone();
        let def = defaults.clone();
        handles.push(tokio::spawn(async move {
            let mut lats = Vec::with_capacity(per_worker);
            for _ in 0..per_worker {
                let t0 = Instant::now();
                let out = eng.execute(&req, &def).await.expect("conc req");
                assert_eq!(out.status_code, 200);
                lats.push(t0.elapsed().as_micros());
            }
            lats
        }));
    }
    let mut conc_latencies_us = Vec::with_capacity(conc_total);
    for h in handles {
        conc_latencies_us.extend(h.await.expect("worker join"));
    }
    let conc_elapsed = conc_start.elapsed();
    conc_latencies_us.sort_unstable();
    let conc_rps = conc_total as f64 / conc_elapsed.as_secs_f64();

    assert_eq!(engine.active_request_count(), 0);
    assert_eq!(engine.custom_client_cache_len(), 0);

    println!(
        "[BENCH HTTP Sequential] {seq_count} reqs in {:.2}ms => {:.0} req/s | p50={:.3}ms p95={:.3}ms p99={:.3}ms",
        seq_elapsed.as_secs_f64() * 1000.0,
        seq_rps,
        percentile_ms(&seq_latencies_us, 0.50),
        percentile_ms(&seq_latencies_us, 0.95),
        percentile_ms(&seq_latencies_us, 0.99),
    );
    println!(
        "[BENCH HTTP Concurrent x{workers}] {conc_total} reqs in {:.2}ms => {:.0} req/s | p50={:.3}ms p95={:.3}ms p99={:.3}ms",
        conc_elapsed.as_secs_f64() * 1000.0,
        conc_rps,
        percentile_ms(&conc_latencies_us, 0.50),
        percentile_ms(&conc_latencies_us, 0.95),
        percentile_ms(&conc_latencies_us, 0.99),
    );

    server.abort();
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test perf_benchmarks -- --ignored --nocapture --test-threads=1"]
async fn bench_streaming_disk_download_50mb() {
    let total_bytes: u64 = 50 * 1024 * 1024; // 50 MiB
    let chunk_size: usize = 64 * 1024; // 64 KiB
    let chunks_to_send = (total_bytes as usize) / chunk_size;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut req_buf = [0u8; 2048];
            let _ = socket.read(&mut req_buf).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {total_bytes}\r\nConnection: close\r\n\r\n"
            );
            let _ = socket.write_all(header.as_bytes()).await;
            let chunk = vec![0xABu8; chunk_size];
            for _ in 0..chunks_to_send {
                if socket.write_all(&chunk).await.is_err() {
                    break;
                }
            }
            let _ = socket.shutdown().await;
        }
    });

    let engine = HttpEngine::new().expect("engine");
    let dest = std::env::temp_dir().join(format!("rustapi-bench-50mb-{}.bin", Uuid::now_v7()));
    let dest_str = dest.to_string_lossy().to_string();

    let mem_before = sample_process_memory();
    let progress_events = Arc::new(AtomicUsize::new(0));
    let counter_ref = Arc::clone(&progress_events);
    let sink: DownloadProgressSink = Arc::new(move |_ev| {
        counter_ref.fetch_add(1, Ordering::Relaxed);
    });

    let t0 = Instant::now();
    let out = engine
        .download_to_file_with_progress(
            &HttpRequestInput {
                execution_id: Some("bench-dl-50mb".to_string()),
                request_id: None,
                method: HttpMethod::Get,
                url: format!("http://{addr}/large.bin"),
                query_params: vec![],
                headers: vec![],
                auth: AuthConfig::None,
                body: RequestBody::None,
                settings: RequestSettings {
                    timeout_ms: Some(60_000),
                    ..RequestSettings::default()
                },
            post_response: Default::default(),
            },
            &AppSettings::default(),
            &dest_str,
            &[],
            Some(sink),
        )
        .await
        .expect("50 MiB stream download");
    let elapsed = t0.elapsed();
    let mem_after = sample_process_memory();

    assert_eq!(out.bytes_written, total_bytes);
    let mib_per_sec = bytes_to_mib(total_bytes) / elapsed.as_secs_f64();
    let delta_private_mib = bytes_to_mib(mem_after.private_bytes.saturating_sub(mem_before.private_bytes));

    println!(
        "[BENCH Stream 50 MiB -> Disk] {:.2}ms => {:.1} MiB/s | throttled_events={} | private_ram_delta={:.2} MiB (after={:.2} MiB)",
        elapsed.as_secs_f64() * 1000.0,
        mib_per_sec,
        progress_events.load(Ordering::Relaxed),
        delta_private_mib,
        bytes_to_mib(mem_after.private_bytes),
    );
    // Streaming download must never buffer the 50 MiB payload in RAM
    assert!(
        delta_private_mib < 25.0,
        "Streaming 50 MiB unexpectedly grew private RAM by {delta_private_mib:.2} MiB"
    );

    let _ = tokio::fs::remove_file(&dest).await;
    server.abort();
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test perf_benchmarks -- --ignored --nocapture --test-threads=1"]
async fn bench_websocket_roundtrip_throughput() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind ws");
    let addr = listener.local_addr().expect("addr");

    let server = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await
            && let Ok(mut ws) = accept_async(stream).await
        {
            while let Some(Ok(msg)) = ws.next().await {
                match msg {
                    Message::Text(t) => {
                        if ws.send(Message::Text(t)).await.is_err() {
                            break;
                        }
                    }
                    Message::Close(cf) => {
                        let _ = ws.send(Message::Close(cf)).await;
                        break;
                    }
                    _ => {}
                }
            }
        }
    });

    let manager = WebSocketManager::new();
    let (tx, mut rx) = unbounded_channel::<WsEvent>();
    let sink: WsEventSink = Arc::new(move |ev| {
        let _ = tx.send(ev);
    });

    manager
        .connect_with_sink(
            WsConnectInput {
                session_id: "bench-ws".to_string(),
                url: format!("ws://{addr}/echo"),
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

    // Wait for Connected event
    while let Some(ev) = rx.recv().await {
        if matches!(ev, WsEvent::Connected { .. }) {
            break;
        }
    }

    // 1. RTT Latency over 500 sequential roundtrips
    let rtt_samples = 500usize;
    let mut rtts_us = Vec::with_capacity(rtt_samples);
    for i in 0..rtt_samples {
        let payload = format!(r#"{{"seq":{i},"kind":"rtt"}}"#);
        let t0 = Instant::now();
        manager
            .send(WsSendInput {
                session_id: "bench-ws".to_string(),
                kind: WsPayloadKind::Text,
                payload,
            })
            .await
            .expect("send rtt");
        while let Some(ev) = rx.recv().await {
            if matches!(
                ev,
                WsEvent::Message {
                    direction: WsDirection::Incoming,
                    kind: WsFrameKind::Text,
                    ..
                }
            ) {
                rtts_us.push(t0.elapsed().as_micros());
                break;
            }
        }
    }
    rtts_us.sort_unstable();

    // 2. Pipelined throughput (5,000 frames sent & echoed back)
    let burst_total = 5_000usize;
    let burst_start = Instant::now();
    let recv_task = tokio::spawn(async move {
        let mut received = 0usize;
        while received < burst_total {
            if let Some(ev) = rx.recv().await
                && matches!(
                    ev,
                    WsEvent::Message {
                        direction: WsDirection::Incoming,
                        kind: WsFrameKind::Text,
                        ..
                    }
                )
            {
                received += 1;
            }
        }
        rx
    });

    for i in 0..burst_total {
        manager
            .send(WsSendInput {
                session_id: "bench-ws".to_string(),
                kind: WsPayloadKind::Text,
                payload: format!(r#"{{"seq":{i},"payload":"rustapi-ws-bench"}}"#),
            })
            .await
            .expect("send burst");
    }
    let _rx = tokio::time::timeout(Duration::from_secs(15), recv_task)
        .await
        .expect("burst receive timeout")
        .expect("recv join");
    let burst_elapsed = burst_start.elapsed();
    let frames_per_sec = (burst_total * 2) as f64 / burst_elapsed.as_secs_f64(); // out + in

    manager
        .disconnect("bench-ws", Some(1000), Some("bench done".to_string()))
        .await;
    assert_eq!(manager.active_session_count().await, 0);

    println!(
        "[BENCH WebSocket] {burst_total} roundtrips ({} total frames) in {:.2}ms => {:.0} frames/s | RTT p50={:.3}ms p95={:.3}ms",
        burst_total * 2,
        burst_elapsed.as_secs_f64() * 1000.0,
        frames_per_sec,
        percentile_ms(&rtts_us, 0.50),
        percentile_ms(&rtts_us, 0.95),
    );

    server.abort();
}

#[tokio::test]
#[ignore = "run via: cargo test --manifest-path src-tauri/Cargo.toml --release --test perf_benchmarks -- --ignored --nocapture --test-threads=1"]
async fn bench_sqlite_wal_tree_and_concurrent_writes() {
    let temp_dir = std::env::temp_dir().join(format!("rustapi-sql-bench-{}", Uuid::now_v7()));
    let db_path = temp_dir.join("rustapi.db");
    let pool = init_sqlite_pool(&db_path).await.expect("init wal db");

    // Seed 10 collections x 10 nested folders (100 folders) x 500 saved requests
    let now = "2026-12-02T00:00:00Z";
    let mut tx = begin_write_tx(&pool).await.expect("seed tx");
    for c in 0..10 {
        let col_id = format!("col-{c}");
        sqlx::query(
            "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at)
             VALUES (?, ?, '', ?, ?, ?)",
        )
        .bind(&col_id)
        .bind(format!("Collection {c}"))
        .bind(c as i64)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .expect("insert col");

        let mut prev_folder: Option<String> = None;
        for f in 0..10 {
            let fld_id = format!("fld-{c}-{f}");
            // Mix root folders and 3-level nesting
            let parent = if f % 3 == 0 { None } else { prev_folder.clone() };
            sqlx::query(
                "INSERT INTO folders (id, collection_id, parent_folder_id, name, sort_order, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&fld_id)
            .bind(&col_id)
            .bind(&parent)
            .bind(format!("Folder {f}"))
            .bind(f as i64)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await
            .expect("insert folder");
            prev_folder = Some(fld_id.clone());

            for r in 0..5 {
                let req_id = format!("req-{c}-{f}-{r}");
                sqlx::query(
                    "INSERT INTO requests
                        (id, collection_id, folder_id, name, method, url, created_at, updated_at)
                     VALUES (?, ?, ?, ?, 'GET', 'https://api.example.com/v1/items', ?, ?)",
                )
                .bind(&req_id)
                .bind(&col_id)
                .bind(&fld_id)
                .bind(format!("Endpoint {r}"))
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await
                .expect("insert req");
            }
        }
    }
    tx.commit().await.expect("commit seed");

    // 1. Benchmark O(N) 3-query get_collections_tree() across 50 iterations
    let tree_iters = 50usize;
    let mut tree_us = Vec::with_capacity(tree_iters);
    for _ in 0..tree_iters {
        let t0 = Instant::now();
        let trees = collection_service::get_collections_tree(&pool)
            .await
            .expect("tree load");
        assert_eq!(trees.len(), 10);
        tree_us.push(t0.elapsed().as_micros());
    }
    tree_us.sort_unstable();

    // 2. Benchmark 50-way concurrent WAL write transactions (BEGIN IMMEDIATE)
    let conc_writers = 50usize;
    let write_start = Instant::now();
    let mut handles = Vec::with_capacity(conc_writers);
    for i in 0..conc_writers {
        let p = pool.clone();
        handles.push(tokio::spawn(async move {
            let entry = NewHistoryEntry {
                request_id: None,
                method: "GET".to_string(),
                url: format!("https://api.example.com/bench/{i}"),
                status_code: Some(200),
                status_text: Some("OK".to_string()),
                duration_ms: 12,
                ttfb_ms: Some(4),
                response_size_bytes: 512,
                request_snapshot_json: "{}".to_string(),
                response_headers_json: "[]".to_string(),
                error_message: None,
            };
            history_repo::insert_and_prune(&p, &entry, 500)
                .await
                .expect("concurrent WAL insert must not fail with 517");
        }));
    }
    for h in handles {
        h.await.expect("writer join");
    }
    let write_elapsed = write_start.elapsed();
    let writes_per_sec = conc_writers as f64 / write_elapsed.as_secs_f64();

    println!(
        "[BENCH SQLite Tree 10c/100f/500r] {tree_iters} runs => p50={:.3}ms p95={:.3}ms",
        percentile_ms(&tree_us, 0.50),
        percentile_ms(&tree_us, 0.95),
    );
    println!(
        "[BENCH SQLite WAL Concurrent x{conc_writers}] {:.2}ms => {:.0} tx/s (0 SQLITE_BUSY_SNAPSHOT errors)",
        write_elapsed.as_secs_f64() * 1000.0,
        writes_per_sec,
    );

    pool.close().await;
    let _ = std::fs::remove_dir_all(&temp_dir);
}
