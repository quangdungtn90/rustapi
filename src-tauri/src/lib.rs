pub mod commands;
pub mod database;
pub mod diagnostics;
pub mod error;
pub mod http;
pub mod models;
pub mod security;
pub mod services;
pub mod state;
pub mod websocket;

use std::time::Instant;

use tauri::{Manager, WindowEvent};
use tracing_subscriber::{EnvFilter, fmt};

use crate::database::pool::{init_sqlite_pool, run_shutdown_optimize};
use crate::diagnostics::StartupMetrics;
use crate::http::engine::HttpEngine;
use crate::security::secret_store::create_platform_secret_store;
use crate::state::AppState;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rustapi_lib=info,warn"));

    let _ = fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_thread_ids(false)
        .try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        "Starting RustAPI desktop backend"
    );

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let boot_start = Instant::now();
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to resolve app data directory: {e}"))?;
            let db_path = data_dir.join("rustapi.db");

            let db_start = Instant::now();
            let db_pool = tauri::async_runtime::block_on(init_sqlite_pool(&db_path))
                .map_err(|e| format!("Database initialization failed: {e}"))?;
            let db_init_ms = db_start.elapsed().as_millis() as u64;

            let http_start = Instant::now();
            let http_engine = HttpEngine::new()
                .map_err(|e| format!("HTTP engine initialization failed: {e}"))?;
            let http_init_ms = http_start.elapsed().as_millis() as u64;

            let secret_start = Instant::now();
            let secret_store = create_platform_secret_store()
                .map_err(|e| format!("Secret store initialization failed: {e}"))?;
            let secret_store_init_ms = secret_start.elapsed().as_millis() as u64;

            let total_backend_init_ms = boot_start.elapsed().as_millis() as u64;
            let startup = StartupMetrics {
                db_init_ms,
                http_init_ms,
                secret_store_init_ms,
                total_backend_init_ms,
            };

            tracing::info!(
                db_init_ms,
                http_init_ms,
                secret_store_init_ms,
                total_backend_init_ms,
                "RustAPI backend ready"
            );

            app.manage(AppState::new_with_startup(
                Some(db_path),
                db_pool,
                http_engine,
                secret_store,
                startup,
            ));

            // Attach the standard native macOS application menu (App / Edit / Window) so Cmd+C,
            // Cmd+V, Cmd+X, Cmd+A, and Cmd+Z work natively inside WKWebView inputs.
            #[cfg(target_os = "macos")]
            {
                let menu = tauri::menu::Menu::default(app.handle())?;
                app.set_menu(menu)?;
            }

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::get_app_info,
            commands::system::get_runtime_diagnostics,
            commands::http::execute_http_request,
            commands::http::cancel_http_request,
            commands::http::save_response_body,
            commands::http::download_http_response,
            commands::http::stream_http_sse,
            commands::http::get_file_metadata,
            commands::history::list_history,
            commands::history::get_history_detail,
            commands::history::delete_history_item,
            commands::history::clear_history,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::get_workspace_session,
            commands::settings::save_workspace_session,
            commands::collections::get_collections_tree,
            commands::collections::create_collection,
            commands::collections::update_collection,
            commands::collections::delete_collection,
            commands::collections::create_folder,
            commands::collections::update_folder,
            commands::collections::move_folder,
            commands::collections::delete_folder,
            commands::collections::get_saved_request,
            commands::collections::save_request,
            commands::collections::move_request,
            commands::collections::duplicate_request,
            commands::collections::delete_saved_request,
            commands::collections::run_collection_batch,
            commands::collections::cancel_collection_run,
            commands::cookies::list_cookies,
            commands::cookies::upsert_cookie,
            commands::cookies::delete_cookie,
            commands::cookies::clear_cookies,
            commands::environments::list_environments,
            commands::environments::get_environment,
            commands::environments::create_environment,
            commands::environments::rename_environment,
            commands::environments::delete_environment,
            commands::environments::set_active_environment,
            commands::environments::save_environment_variables,
            commands::environments::reveal_environment_secret,
            commands::import_export::import_postman_collection,
            commands::import_export::export_postman_collection,
            commands::import_export::import_openapi_spec,
            commands::import_export::import_har_file,
            commands::import_export::import_postman_environment,
            commands::import_export::export_postman_environment,
            commands::import_export::backup_database,
            commands::import_export::restore_database,
            commands::websocket::ws_connect,
            commands::websocket::ws_send,
            commands::websocket::ws_disconnect,
            commands::websocket::ws_list_sessions,
            commands::network::list_proxy_profiles,
            commands::network::save_proxy_profile,
            commands::network::set_default_proxy_profile,
            commands::network::delete_proxy_profile,
            commands::network::list_ca_certificates,
            commands::network::import_ca_certificate,
            commands::network::toggle_ca_certificate,
            commands::network::delete_ca_certificate,
            commands::network::list_ws_presets,
            commands::network::save_ws_preset,
            commands::network::delete_ws_preset,
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Destroyed = event {
                let state = window.state::<AppState>();
                let ws = state.ws.clone();
                let db = state.db.clone();
                tauri::async_runtime::spawn(async move {
                    ws.disconnect_all().await;
                    let pool = db.pool().await;
                    run_shutdown_optimize(&pool).await;
                });
            }
        })
        .run(tauri::generate_context!())
        .expect("Failed to start RustAPI Tauri application");
}
