use chrono::{DateTime, Duration, Utc};
use sqlx::SqlitePool;
use url::Url;
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::cookie::{StoredCookie, UpsertCookieInput};
use crate::models::http::ResponseCookie;

fn normalize_domain(raw: &str) -> String {
    raw.trim().trim_start_matches('.').to_ascii_lowercase()
}

fn normalize_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.starts_with('/') {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

pub async fn list_cookies(
    pool: &SqlitePool,
    domain_filter: Option<&str>,
) -> AppResult<Vec<StoredCookie>> {
    let filter = domain_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_ascii_lowercase()));

    let rows = if let Some(pattern) = filter {
        sqlx::query_as::<_, StoredCookie>(
            "SELECT id, domain, path, name, value, expires_at, secure, http_only, same_site, updated_at
             FROM cookies
             WHERE LOWER(domain) LIKE ? OR LOWER(name) LIKE ?
             ORDER BY domain ASC, path ASC, name ASC",
        )
        .bind(&pattern)
        .bind(&pattern)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, StoredCookie>(
            "SELECT id, domain, path, name, value, expires_at, secure, http_only, same_site, updated_at
             FROM cookies
             ORDER BY domain ASC, path ASC, name ASC",
        )
        .fetch_all(pool)
        .await?
    };

    Ok(rows)
}

pub async fn upsert_cookie(
    pool: &SqlitePool,
    input: &UpsertCookieInput,
) -> AppResult<StoredCookie> {
    let domain = normalize_domain(&input.domain);
    let name = input.name.trim().to_string();
    if domain.is_empty() {
        return Err(AppError::Validation("Cookie domain cannot be empty".to_string()));
    }
    if name.is_empty() {
        return Err(AppError::Validation("Cookie name cannot be empty".to_string()));
    }
    let path = normalize_path(&input.path);
    let now = Utc::now().to_rfc3339();
    let id = Uuid::now_v7().to_string();

    let mut tx = begin_write_tx(pool).await?;
    sqlx::query(
        "INSERT INTO cookies (id, domain, path, name, value, expires_at, secure, http_only, same_site, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(domain, path, name) DO UPDATE SET
             value = excluded.value,
             expires_at = excluded.expires_at,
             secure = excluded.secure,
             http_only = excluded.http_only,
             same_site = excluded.same_site,
             updated_at = excluded.updated_at",
    )
    .bind(&id)
    .bind(&domain)
    .bind(&path)
    .bind(&name)
    .bind(&input.value)
    .bind(&input.expires_at)
    .bind(input.secure)
    .bind(input.http_only)
    .bind(&input.same_site)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let saved = sqlx::query_as::<_, StoredCookie>(
        "SELECT id, domain, path, name, value, expires_at, secure, http_only, same_site, updated_at
         FROM cookies
         WHERE domain = ? AND path = ? AND name = ?",
    )
    .bind(&domain)
    .bind(&path)
    .bind(&name)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(saved)
}

pub async fn delete_cookie(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let mut tx = begin_write_tx(pool).await?;
    let res = sqlx::query("DELETE FROM cookies WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
}

pub async fn clear_cookies(pool: &SqlitePool, domain: Option<&str>) -> AppResult<u64> {
    let mut tx = begin_write_tx(pool).await?;
    let res = if let Some(d) = domain.map(normalize_domain).filter(|s| !s.is_empty()) {
        sqlx::query("DELETE FROM cookies WHERE domain = ?")
            .bind(d)
            .execute(&mut *tx)
            .await?
    } else {
        sqlx::query("DELETE FROM cookies").execute(&mut *tx).await?
    };
    tx.commit().await?;
    Ok(res.rows_affected())
}

fn domain_matches(request_host: &str, cookie_domain: &str) -> bool {
    let host = request_host.to_ascii_lowercase();
    let domain = cookie_domain.to_ascii_lowercase();
    if host == domain {
        return true;
    }
    host.ends_with(&format!(".{domain}"))
}

fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    if cookie_path == "/" {
        return true;
    }
    if request_path == cookie_path {
        return true;
    }
    if request_path.starts_with(cookie_path) {
        return cookie_path.ends_with('/')
            || request_path.as_bytes().get(cookie_path.len()) == Some(&b'/');
    }
    false
}

fn is_expired(expires_at: Option<&str>, now: DateTime<Utc>) -> bool {
    let Some(raw) = expires_at.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return dt.with_timezone(&Utc) <= now;
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        return dt.with_timezone(&Utc) <= now;
    }
    false
}

/// Returns all non-expired cookies applicable to `url_str`, respecting domain, path, and `Secure`.
pub async fn find_matching_cookies(pool: &SqlitePool, url_str: &str) -> AppResult<Vec<StoredCookie>> {
    let Ok(parsed) = Url::parse(url_str) else {
        return Ok(Vec::new());
    };
    let Some(host) = parsed.host_str() else {
        return Ok(Vec::new());
    };
    let is_https = parsed.scheme().eq_ignore_ascii_case("https");
    let req_path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };

    let all = sqlx::query_as::<_, StoredCookie>(
        "SELECT id, domain, path, name, value, expires_at, secure, http_only, same_site, updated_at
         FROM cookies
         ORDER BY LENGTH(path) DESC, updated_at ASC",
    )
    .fetch_all(pool)
    .await?;

    let now = Utc::now();
    let matched = all
        .into_iter()
        .filter(|c| {
            if c.secure && !is_https {
                return false;
            }
            if is_expired(c.expires_at.as_deref(), now) {
                return false;
            }
            domain_matches(host, &c.domain) && path_matches(req_path, &c.path)
        })
        .collect();

    Ok(matched)
}

/// Persists `Set-Cookie` headers received from `request_url` into SQLite.
/// Deletes matching cookies when `Max-Age <= 0` or `Expires` is in the past.
pub async fn store_response_cookies(
    pool: &SqlitePool,
    request_url: &str,
    response_cookies: &[ResponseCookie],
) -> AppResult<()> {
    if response_cookies.is_empty() {
        return Ok(());
    }
    let Ok(parsed) = Url::parse(request_url) else {
        return Ok(());
    };
    let Some(req_host) = parsed.host_str() else {
        return Ok(());
    };
    let req_host_lower = req_host.to_ascii_lowercase();
    let now = Utc::now();
    let now_iso = now.to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    for c in response_cookies {
        let name = c.name.trim();
        if name.is_empty() {
            continue;
        }

        // Only accept cookies for the request host or a valid parent domain of the request host
        let domain = match c.domain.as_deref().map(normalize_domain).filter(|d| !d.is_empty()) {
            Some(candidate) if domain_matches(&req_host_lower, &candidate) => candidate,
            Some(_) => continue,
            None => req_host_lower.clone(),
        };

        let path = c
            .path
            .as_deref()
            .map(normalize_path)
            .unwrap_or_else(|| "/".to_string());

        let expires_at: Option<String> = if let Some(max_age) = c.max_age {
            if max_age <= 0 {
                sqlx::query("DELETE FROM cookies WHERE domain = ? AND path = ? AND name = ?")
                    .bind(&domain)
                    .bind(&path)
                    .bind(name)
                    .execute(&mut *tx)
                    .await?;
                continue;
            }
            Some((now + Duration::seconds(max_age)).to_rfc3339())
        } else if let Some(ref raw_exp) = c.expires {
            if let Ok(dt) = DateTime::parse_from_rfc2822(raw_exp.trim())
                .or_else(|_| DateTime::parse_from_rfc3339(raw_exp.trim()))
            {
                let utc_dt = dt.with_timezone(&Utc);
                if utc_dt <= now {
                    sqlx::query("DELETE FROM cookies WHERE domain = ? AND path = ? AND name = ?")
                        .bind(&domain)
                        .bind(&path)
                        .bind(name)
                        .execute(&mut *tx)
                        .await?;
                    continue;
                }
                Some(utc_dt.to_rfc3339())
            } else {
                None
            }
        } else {
            None
        };

        let id = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO cookies (id, domain, path, name, value, expires_at, secure, http_only, same_site, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(domain, path, name) DO UPDATE SET
                 value = excluded.value,
                 expires_at = excluded.expires_at,
                 secure = excluded.secure,
                 http_only = excluded.http_only,
                 same_site = excluded.same_site,
                 updated_at = excluded.updated_at",
        )
        .bind(&id)
        .bind(&domain)
        .bind(&path)
        .bind(name)
        .bind(&c.value)
        .bind(&expires_at)
        .bind(c.secure)
        .bind(c.http_only)
        .bind(&c.same_site)
        .bind(&now_iso)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;

    #[tokio::test]
    async fn stores_matches_enforces_secure_and_deletes_cookies() {
        let pool = init_in_memory_pool().await.expect("pool init");

        let resp_cookies = vec![
            ResponseCookie {
                name: "sid".to_string(),
                value: "secret123".to_string(),
                domain: Some(".example.com".to_string()),
                path: Some("/api".to_string()),
                expires: None,
                max_age: Some(3600),
                http_only: true,
                secure: true,
                same_site: Some("Lax".to_string()),
            },
            ResponseCookie {
                name: "theme".to_string(),
                value: "dark".to_string(),
                domain: None,
                path: Some("/".to_string()),
                expires: None,
                max_age: None,
                http_only: false,
                secure: false,
                same_site: None,
            },
        ];

        store_response_cookies(&pool, "https://api.example.com/api/login", &resp_cookies)
            .await
            .expect("store cookies");

        // HTTPS matching path gets both cookies
        let https_matches = find_matching_cookies(&pool, "https://api.example.com/api/users")
            .await
            .expect("https matches");
        assert_eq!(https_matches.len(), 2);

        // HTTP must NOT receive the Secure cookie
        let http_matches = find_matching_cookies(&pool, "http://api.example.com/api/users")
            .await
            .expect("http matches");
        assert_eq!(http_matches.len(), 1);
        assert_eq!(http_matches[0].name, "theme");

        // Unrelated domain gets 0 cookies
        let other_matches = find_matching_cookies(&pool, "https://other.com/api/users")
            .await
            .expect("other matches");
        assert!(other_matches.is_empty());

        // Max-Age=0 deletes cookie
        store_response_cookies(
            &pool,
            "https://api.example.com/api/logout",
            &[ResponseCookie {
                name: "sid".to_string(),
                value: "".to_string(),
                domain: Some("example.com".to_string()),
                path: Some("/api".to_string()),
                expires: None,
                max_age: Some(0),
                http_only: true,
                secure: true,
                same_site: None,
            }],
        )
        .await
        .expect("delete cookie via max-age 0");

        let after_logout = find_matching_cookies(&pool, "https://api.example.com/api/users")
            .await
            .expect("after logout");
        assert_eq!(after_logout.len(), 1);
        assert_eq!(after_logout[0].name, "theme");
    }
}
