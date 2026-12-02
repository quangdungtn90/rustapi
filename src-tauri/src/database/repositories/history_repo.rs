use chrono::Utc;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::history::{HistoryDetail, HistoryQuery, HistorySummary, NewHistoryEntry};

const DEFAULT_HISTORY_LIMIT: u32 = 100;
const MAX_HISTORY_QUERY_LIMIT: u32 = 500;

/// Escapes `%`, `_`, and `\` so SQLite `LIKE ... ESCAPE '\'` matches literals cleanly.
fn escape_like_pattern(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 2);
    escaped.push('%');
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            other => escaped.push(other),
        }
    }
    escaped.push('%');
    escaped
}

/// Inserts a new history entry and prunes oldest rows beyond `max_items` in one atomic transaction.
pub async fn insert_and_prune(
    pool: &SqlitePool,
    entry: &NewHistoryEntry,
    max_items: u32,
) -> AppResult<HistorySummary> {
    let id = Uuid::now_v7().to_string();
    let executed_at = Utc::now().to_rfc3339();
    let retention_limit = i64::from(max_items.max(1));

    let mut tx = begin_write_tx(pool).await?;

    sqlx::query(
        "INSERT INTO request_history (
            id, request_id, method, url, status_code, status_text,
            duration_ms, ttfb_ms, response_size_bytes,
            request_snapshot_json, response_headers_json, error_message, executed_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&entry.request_id)
    .bind(&entry.method)
    .bind(&entry.url)
    .bind(entry.status_code)
    .bind(&entry.status_text)
    .bind(entry.duration_ms)
    .bind(entry.ttfb_ms)
    .bind(entry.response_size_bytes)
    .bind(&entry.request_snapshot_json)
    .bind(&entry.response_headers_json)
    .bind(&entry.error_message)
    .bind(&executed_at)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM request_history
         WHERE id NOT IN (
             SELECT id FROM request_history
             ORDER BY executed_at DESC, id DESC
             LIMIT ?
         )",
    )
    .bind(retention_limit)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(HistorySummary {
        id,
        request_id: entry.request_id.clone(),
        method: entry.method.clone(),
        url: entry.url.clone(),
        status_code: entry.status_code,
        status_text: entry.status_text.clone(),
        duration_ms: entry.duration_ms,
        ttfb_ms: entry.ttfb_ms,
        response_size_bytes: entry.response_size_bytes,
        error_message: entry.error_message.clone(),
        executed_at,
    })
}

/// Lists history summaries ordered newest-first using parameterized `QueryBuilder`.
pub async fn list(pool: &SqlitePool, query: &HistoryQuery) -> AppResult<Vec<HistorySummary>> {
    let limit = i64::from(
        query
            .limit
            .unwrap_or(DEFAULT_HISTORY_LIMIT)
            .clamp(1, MAX_HISTORY_QUERY_LIMIT),
    );
    let offset = i64::from(query.offset.unwrap_or(0));

    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT id, request_id, method, url, status_code, status_text, \
                duration_ms, ttfb_ms, response_size_bytes, error_message, executed_at \
         FROM request_history WHERE 1=1",
    );

    if let Some(search) = query.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = escape_like_pattern(search);
        qb.push(" AND LOWER(url) LIKE LOWER(")
            .push_bind(pattern)
            .push(") ESCAPE '\\'");
    }

    if let Some(method) = query.method.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND UPPER(method) = UPPER(")
            .push_bind(method.to_string())
            .push(")");
    }

    qb.push(" ORDER BY executed_at DESC, id DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let items = qb.build_query_as::<HistorySummary>().fetch_all(pool).await?;
    Ok(items)
}

/// Loads full history detail (including redacted request snapshot and response headers) by ID.
pub async fn get_by_id(pool: &SqlitePool, id: &str) -> AppResult<HistoryDetail> {
    let record = sqlx::query_as::<_, HistoryDetail>(
        "SELECT id, request_id, method, url, status_code, status_text,
                duration_ms, ttfb_ms, response_size_bytes,
                request_snapshot_json, response_headers_json, error_message, executed_at
         FROM request_history
         WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    record.ok_or_else(|| AppError::NotFound(format!("History entry '{id}' not found")))
}

/// Deletes a single history record by ID. Returns `true` if a row was deleted.
pub async fn delete_by_id(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let result = sqlx::query("DELETE FROM request_history WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes all history entries and returns the number of removed rows.
pub async fn clear_all(pool: &SqlitePool) -> AppResult<u64> {
    let result = sqlx::query("DELETE FROM request_history")
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

/// Returns total number of stored history rows.
pub async fn count(pool: &SqlitePool) -> AppResult<i64> {
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM request_history")
        .fetch_one(pool)
        .await?;
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;

    fn sample_entry(method: &str, url: &str, status: Option<i64>) -> NewHistoryEntry {
        NewHistoryEntry {
            request_id: None,
            method: method.to_string(),
            url: url.to_string(),
            status_code: status,
            status_text: status.map(|_| "OK".to_string()),
            duration_ms: 42,
            ttfb_ms: Some(18),
            response_size_bytes: 512,
            request_snapshot_json: r#"{"method":"GET","headers":[]}"#.to_string(),
            response_headers_json: r#"[{"key":"content-type","value":"application/json"}]"#
                .to_string(),
            error_message: None,
        }
    }

    #[tokio::test]
    async fn inserts_lists_searches_and_loads_detail() {
        let pool = init_in_memory_pool().await.expect("pool init");

        let e1 = insert_and_prune(
            &pool,
            &sample_entry("GET", "https://api.example.com/v1/user_profile", Some(200)),
            100,
        )
        .await
        .expect("insert e1");

        let _e2 = insert_and_prune(
            &pool,
            &sample_entry("POST", "https://api.example.com/v1/orders", Some(201)),
            100,
        )
        .await
        .expect("insert e2");

        // All items newest first
        let all = list(&pool, &HistoryQuery::default()).await.expect("list all");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].method, "POST");
        assert_eq!(all[1].id, e1.id);

        // Literal underscore search must not behave as a SQL wildcard
        let by_underscore = list(
            &pool,
            &HistoryQuery {
                search: Some("user_profile".to_string()),
                ..HistoryQuery::default()
            },
        )
        .await
        .expect("search underscore");
        assert_eq!(by_underscore.len(), 1);
        assert_eq!(by_underscore[0].id, e1.id);

        // Method filter (case-insensitive)
        let posts_only = list(
            &pool,
            &HistoryQuery {
                method: Some("post".to_string()),
                ..HistoryQuery::default()
            },
        )
        .await
        .expect("filter method");
        assert_eq!(posts_only.len(), 1);
        assert_eq!(posts_only[0].method, "POST");

        // Lazy detail lookup
        let detail = get_by_id(&pool, &e1.id).await.expect("get_by_id");
        assert_eq!(detail.id, e1.id);
        assert!(detail.response_headers_json.contains("application/json"));

        // Delete & clear
        assert!(delete_by_id(&pool, &e1.id).await.expect("delete e1"));
        assert!(!delete_by_id(&pool, &e1.id).await.expect("delete missing"));
        assert_eq!(clear_all(&pool).await.expect("clear_all"), 1);
        assert_eq!(count(&pool).await.expect("count"), 0);
    }

    #[tokio::test]
    async fn prunes_oldest_entries_beyond_retention_limit() {
        let pool = init_in_memory_pool().await.expect("pool init");

        for i in 0..15 {
            let url = format!("https://api.example.com/items/{i:02}");
            insert_and_prune(&pool, &sample_entry("GET", &url, Some(200)), 10)
                .await
                .expect("insert");
        }

        assert_eq!(count(&pool).await.expect("count"), 10);

        let items = list(&pool, &HistoryQuery::default()).await.expect("list");
        assert_eq!(items.len(), 10);
        // Most recent (14) kept, oldest (00..04) pruned
        assert_eq!(items[0].url, "https://api.example.com/items/14");
        assert_eq!(items[9].url, "https://api.example.com/items/05");
    }

    #[tokio::test]
    async fn returns_not_found_for_unknown_history_id() {
        let pool = init_in_memory_pool().await.expect("pool init");
        let err = get_by_id(&pool, "does-not-exist").await.unwrap_err();
        assert_eq!(err.code(), "NOT_FOUND");
    }
}
