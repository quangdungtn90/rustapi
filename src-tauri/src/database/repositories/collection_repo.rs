use chrono::Utc;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::collection::{
    Collection, Folder, SaveRequestInput, SavedRequest, SavedRequestSummary,
};
use crate::models::http::{
    AuthConfig, HttpMethod, KeyValueItem, PostResponseConfig, RequestBody, RequestSettings,
};

#[derive(Debug, FromRow)]
struct CollectionRow {
    id: String,
    name: String,
    description: String,
    auth_json: String,
    sort_order: i64,
    created_at: String,
    updated_at: String,
}

impl From<CollectionRow> for Collection {
    fn from(r: CollectionRow) -> Self {
        let auth = serde_json::from_str::<AuthConfig>(&r.auth_json).unwrap_or(AuthConfig::None);
        Self {
            id: r.id,
            name: r.name,
            description: r.description,
            auth,
            sort_order: r.sort_order,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct FolderRow {
    id: String,
    collection_id: String,
    parent_folder_id: Option<String>,
    name: String,
    auth_json: String,
    sort_order: i64,
    created_at: String,
    updated_at: String,
}

impl From<FolderRow> for Folder {
    fn from(r: FolderRow) -> Self {
        let auth = serde_json::from_str::<AuthConfig>(&r.auth_json).unwrap_or(AuthConfig::None);
        Self {
            id: r.id,
            collection_id: r.collection_id,
            parent_folder_id: r.parent_folder_id,
            name: r.name,
            auth,
            sort_order: r.sort_order,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct SavedRequestRow {
    id: String,
    collection_id: String,
    folder_id: Option<String>,
    name: String,
    method: String,
    url: String,
    headers_json: String,
    query_params_json: String,
    auth_type: String,
    auth_config_json: String,
    body_type: String,
    body_content: String,
    settings_json: String,
    post_response_json: String,
    sort_order: i64,
    created_at: String,
    updated_at: String,
}

impl SavedRequestRow {
    fn into_saved_request(self) -> AppResult<SavedRequest> {
        let method = HttpMethod::parse_method(&self.method).unwrap_or(HttpMethod::Get);
        let headers: Vec<KeyValueItem> = serde_json::from_str(&self.headers_json).unwrap_or_default();
        let query_params: Vec<KeyValueItem> =
            serde_json::from_str(&self.query_params_json).unwrap_or_default();
        let auth = deserialize_auth(&self.auth_type, &self.auth_config_json);
        let body = deserialize_body(&self.body_type, &self.body_content);
        let settings: RequestSettings =
            serde_json::from_str(&self.settings_json).unwrap_or_default();
        let post_response: PostResponseConfig =
            serde_json::from_str(&self.post_response_json).unwrap_or_default();

        Ok(SavedRequest {
            id: self.id,
            collection_id: self.collection_id,
            folder_id: self.folder_id,
            name: self.name,
            method,
            url: self.url,
            headers,
            query_params,
            auth,
            body,
            settings,
            post_response,
            sort_order: self.sort_order,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

pub fn serialize_body(body: &RequestBody) -> AppResult<(&'static str, String)> {
    let body_type = body.body_type_str();
    let content = match body {
        RequestBody::None => String::new(),
        other => serde_json::to_string(other)
            .map_err(|e| AppError::Internal(format!("Failed to serialize request body: {e}")))?,
    };
    Ok((body_type, content))
}

fn deserialize_body(body_type: &str, body_content: &str) -> RequestBody {
    if body_type == "none" || body_content.is_empty() {
        return RequestBody::None;
    }
    if let Ok(parsed) = serde_json::from_str::<RequestBody>(body_content) {
        return parsed;
    }
    // Backwards-compatible fallback for plain raw JSON/text content
    match body_type {
        "json" => RequestBody::Json {
            content: body_content.to_string(),
        },
        "text" => RequestBody::Text {
            content: body_content.to_string(),
            content_type: None,
        },
        _ => RequestBody::None,
    }
}

pub fn serialize_auth(auth: &AuthConfig) -> AppResult<(&'static str, String)> {
    let auth_type = auth.auth_type_str();
    let json = serde_json::to_string(auth)
        .map_err(|e| AppError::Internal(format!("Failed to serialize auth config: {e}")))?;
    Ok((auth_type, json))
}

fn deserialize_auth(auth_type: &str, auth_config_json: &str) -> AuthConfig {
    if auth_type == "none" || auth_config_json.trim().is_empty() || auth_config_json.trim() == "{}" {
        return AuthConfig::None;
    }
    serde_json::from_str::<AuthConfig>(auth_config_json).unwrap_or(AuthConfig::None)
}

/// Fetches all collections, folders, and lightweight request summaries in 3 indexed queries.
pub async fn list_tree_rows(
    pool: &SqlitePool,
) -> AppResult<(Vec<Collection>, Vec<Folder>, Vec<SavedRequestSummary>)> {
    let collections: Vec<Collection> = sqlx::query_as::<_, CollectionRow>(
        "SELECT id, name, description, auth_json, sort_order, created_at, updated_at
         FROM collections
         ORDER BY sort_order ASC, created_at ASC, id ASC",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(Collection::from)
    .collect();

    let folders: Vec<Folder> = sqlx::query_as::<_, FolderRow>(
        "SELECT id, collection_id, parent_folder_id, name, auth_json, sort_order, created_at, updated_at
         FROM folders
         ORDER BY sort_order ASC, created_at ASC, id ASC",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(Folder::from)
    .collect();

    let requests = sqlx::query_as::<_, SavedRequestSummary>(
        "SELECT id, collection_id, folder_id, name, method, url, sort_order, updated_at
         FROM requests
         ORDER BY sort_order ASC, created_at ASC, id ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok((collections, folders, requests))
}

pub async fn get_collection_by_id(pool: &SqlitePool, id: &str) -> AppResult<Collection> {
    sqlx::query_as::<_, CollectionRow>(
        "SELECT id, name, description, auth_json, sort_order, created_at, updated_at
         FROM collections WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .map(Collection::from)
    .ok_or_else(|| AppError::NotFound(format!("Collection '{id}' not found")))
}

pub async fn collection_exists(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let exists: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM collections WHERE id = ?)")
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(exists == 1)
}

pub async fn create_collection(
    pool: &SqlitePool,
    name: &str,
    description: &str,
) -> AppResult<Collection> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    let next_order: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sort_order) + 1, 0) FROM collections")
            .fetch_one(&mut *tx)
            .await?;

    sqlx::query(
        "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(name)
    .bind(description)
    .bind(next_order)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Collection {
        id,
        name: name.to_string(),
        description: description.to_string(),
        auth: AuthConfig::None,
        sort_order: next_order,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub async fn update_collection(
    pool: &SqlitePool,
    id: &str,
    name: &str,
    description: &str,
    auth: Option<&AuthConfig>,
) -> AppResult<Collection> {
    let now = Utc::now().to_rfc3339();
    let mut tx = begin_write_tx(pool).await?;
    let res = if let Some(auth_cfg) = auth {
        let auth_json = serde_json::to_string(auth_cfg)
            .map_err(|e| AppError::Internal(format!("Failed to serialize collection auth: {e}")))?;
        sqlx::query(
            "UPDATE collections SET name = ?, description = ?, auth_json = ?, updated_at = ? WHERE id = ?",
        )
        .bind(name)
        .bind(description)
        .bind(&auth_json)
        .bind(&now)
        .bind(id)
        .execute(&mut *tx)
        .await?
    } else {
        sqlx::query(
            "UPDATE collections SET name = ?, description = ?, updated_at = ? WHERE id = ?",
        )
        .bind(name)
        .bind(description)
        .bind(&now)
        .bind(id)
        .execute(&mut *tx)
        .await?
    };

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Collection '{id}' not found")));
    }

    tx.commit().await?;
    get_collection_by_id(pool, id).await
}

pub async fn delete_collection(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let res = sqlx::query("DELETE FROM collections WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn get_folder_by_id(pool: &SqlitePool, id: &str) -> AppResult<Folder> {
    sqlx::query_as::<_, FolderRow>(
        "SELECT id, collection_id, parent_folder_id, name, auth_json, sort_order, created_at, updated_at
         FROM folders WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .map(Folder::from)
    .ok_or_else(|| AppError::NotFound(format!("Folder '{id}' not found")))
}

pub async fn create_folder(
    pool: &SqlitePool,
    collection_id: &str,
    parent_folder_id: Option<&str>,
    name: &str,
) -> AppResult<Folder> {
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    let next_order: i64 = match parent_folder_id {
        Some(parent_id) => {
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(sort_order) + 1, 0)
                 FROM folders
                 WHERE collection_id = ? AND parent_folder_id = ?",
            )
            .bind(collection_id)
            .bind(parent_id)
            .fetch_one(&mut *tx)
            .await?
        }
        None => {
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(sort_order) + 1, 0)
                 FROM folders
                 WHERE collection_id = ? AND parent_folder_id IS NULL",
            )
            .bind(collection_id)
            .fetch_one(&mut *tx)
            .await?
        }
    };

    sqlx::query(
        "INSERT INTO folders (id, collection_id, parent_folder_id, name, sort_order, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(collection_id)
    .bind(parent_folder_id)
    .bind(name)
    .bind(next_order)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Folder {
        id,
        collection_id: collection_id.to_string(),
        parent_folder_id: parent_folder_id.map(ToOwned::to_owned),
        name: name.to_string(),
        auth: AuthConfig::None,
        sort_order: next_order,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub async fn update_folder(
    pool: &SqlitePool,
    id: &str,
    name: &str,
    auth: Option<&AuthConfig>,
) -> AppResult<Folder> {
    let now = Utc::now().to_rfc3339();
    let mut tx = begin_write_tx(pool).await?;
    let res = if let Some(auth_cfg) = auth {
        let auth_json = serde_json::to_string(auth_cfg)
            .map_err(|e| AppError::Internal(format!("Failed to serialize folder auth: {e}")))?;
        sqlx::query("UPDATE folders SET name = ?, auth_json = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(&auth_json)
            .bind(&now)
            .bind(id)
            .execute(&mut *tx)
            .await?
    } else {
        sqlx::query("UPDATE folders SET name = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(&now)
            .bind(id)
            .execute(&mut *tx)
            .await?
    };

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Folder '{id}' not found")));
    }

    tx.commit().await?;
    get_folder_by_id(pool, id).await
}

/// Resolves inherited `AuthConfig` for a saved request by walking up its parent folders
/// and finally its owning collection, returning the first configured auth (or `AuthConfig::None`).
pub async fn resolve_inherited_auth(pool: &SqlitePool, request_id: &str) -> AppResult<AuthConfig> {
    let req_parent: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT collection_id, folder_id FROM requests WHERE id = ?")
            .bind(request_id)
            .fetch_optional(pool)
            .await?;

    let Some((collection_id, mut current_folder_id)) = req_parent else {
        return Ok(AuthConfig::None);
    };

    let mut depth = 0usize;
    while let Some(fid) = current_folder_id {
        if depth > 32 {
            break;
        }
        depth += 1;
        let row: Option<(Option<String>, String)> =
            sqlx::query_as("SELECT parent_folder_id, auth_json FROM folders WHERE id = ?")
                .bind(&fid)
                .fetch_optional(pool)
                .await?;
        let Some((parent_id, auth_json)) = row else {
            break;
        };
        let auth = serde_json::from_str::<AuthConfig>(&auth_json).unwrap_or(AuthConfig::None);
        if !matches!(auth, AuthConfig::Inherit | AuthConfig::None) {
            return Ok(auth);
        }
        current_folder_id = parent_id;
    }

    let col_auth_json: Option<String> =
        sqlx::query_scalar("SELECT auth_json FROM collections WHERE id = ?")
            .bind(&collection_id)
            .fetch_optional(pool)
            .await?;

    if let Some(json) = col_auth_json {
        let auth = serde_json::from_str::<AuthConfig>(&json).unwrap_or(AuthConfig::None);
        if !matches!(auth, AuthConfig::Inherit) {
            return Ok(auth);
        }
    }

    Ok(AuthConfig::None)
}

/// Checks whether `candidate_ancestor_id` equals `folder_id` or is any ancestor of `folder_id`.
pub async fn is_same_or_ancestor_folder(
    pool: &SqlitePool,
    candidate_ancestor_id: &str,
    folder_id: &str,
) -> AppResult<bool> {
    let found: i64 = sqlx::query_scalar(
        "WITH RECURSIVE ancestors(id, parent_folder_id) AS (
             SELECT id, parent_folder_id FROM folders WHERE id = ?
             UNION ALL
             SELECT f.id, f.parent_folder_id
             FROM folders f
             INNER JOIN ancestors a ON f.id = a.parent_folder_id
         )
         SELECT EXISTS(SELECT 1 FROM ancestors WHERE id = ?)",
    )
    .bind(folder_id)
    .bind(candidate_ancestor_id)
    .fetch_one(pool)
    .await?;

    Ok(found == 1)
}

/// Atomically moves a folder (and updates `collection_id` on all descendant folders and requests
/// when moving across collections).
pub async fn move_folder_subtree(
    pool: &SqlitePool,
    id: &str,
    target_collection_id: &str,
    target_parent_folder_id: Option<&str>,
    sort_order: Option<i64>,
) -> AppResult<Folder> {
    let now = Utc::now().to_rfc3339();
    let mut tx = begin_write_tx(pool).await?;

    let effective_order = match sort_order {
        Some(order) => order,
        None => match target_parent_folder_id {
            Some(parent_id) => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0)
                     FROM folders
                     WHERE collection_id = ? AND parent_folder_id = ?",
                )
                .bind(target_collection_id)
                .bind(parent_id)
                .fetch_one(&mut *tx)
                .await?
            }
            None => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0)
                     FROM folders
                     WHERE collection_id = ? AND parent_folder_id IS NULL",
                )
                .bind(target_collection_id)
                .fetch_one(&mut *tx)
                .await?
            }
        },
    };

    // Update collection_id on all descendant folders first (while parent links still form the subtree)
    sqlx::query(
        "WITH RECURSIVE subtree(id) AS (
             SELECT id FROM folders WHERE id = ?
             UNION ALL
             SELECT f.id FROM folders f
             INNER JOIN subtree s ON f.parent_folder_id = s.id
         )
         UPDATE folders
         SET collection_id = ?, updated_at = ?
         WHERE id IN (SELECT id FROM subtree)",
    )
    .bind(id)
    .bind(target_collection_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    // Update collection_id on all requests located inside any folder of this subtree
    sqlx::query(
        "WITH RECURSIVE subtree(id) AS (
             SELECT id FROM folders WHERE id = ?
             UNION ALL
             SELECT f.id FROM folders f
             INNER JOIN subtree s ON f.parent_folder_id = s.id
         )
         UPDATE requests
         SET collection_id = ?, updated_at = ?
         WHERE folder_id IN (SELECT id FROM subtree)",
    )
    .bind(id)
    .bind(target_collection_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    // Finally attach the root moved folder to its new parent & sort_order
    let res = sqlx::query(
        "UPDATE folders
         SET collection_id = ?, parent_folder_id = ?, sort_order = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(target_collection_id)
    .bind(target_parent_folder_id)
    .bind(effective_order)
    .bind(&now)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Folder '{id}' not found")));
    }

    tx.commit().await?;
    get_folder_by_id(pool, id).await
}

pub async fn delete_folder(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let res = sqlx::query("DELETE FROM folders WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn get_request_by_id(pool: &SqlitePool, id: &str) -> AppResult<SavedRequest> {
    let row = sqlx::query_as::<_, SavedRequestRow>(
        "SELECT id, collection_id, folder_id, name, method, url,
                headers_json, query_params_json, auth_type, auth_config_json,
                body_type, body_content, settings_json, post_response_json, sort_order, created_at, updated_at
         FROM requests
         WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Saved request '{id}' not found")))?;

    row.into_saved_request()
}

pub async fn list_requests_in_collection(
    pool: &SqlitePool,
    collection_id: &str,
) -> AppResult<Vec<SavedRequest>> {
    let rows = sqlx::query_as::<_, SavedRequestRow>(
        "SELECT id, collection_id, folder_id, name, method, url,
                headers_json, query_params_json, auth_type, auth_config_json,
                body_type, body_content, settings_json, post_response_json, sort_order, created_at, updated_at
         FROM requests
         WHERE collection_id = ?
         ORDER BY sort_order ASC, created_at ASC, id ASC",
    )
    .bind(collection_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(SavedRequestRow::into_saved_request)
        .collect()
}

pub async fn save_request(pool: &SqlitePool, input: &SaveRequestInput) -> AppResult<SavedRequest> {
    let now = Utc::now().to_rfc3339();
    let headers_json = serde_json::to_string(&input.headers)
        .map_err(|e| AppError::Internal(format!("Failed to serialize headers: {e}")))?;
    let query_params_json = serde_json::to_string(&input.query_params)
        .map_err(|e| AppError::Internal(format!("Failed to serialize query params: {e}")))?;
    let (auth_type, auth_config_json) = serialize_auth(&input.auth)?;
    let (body_type, body_content) = serialize_body(&input.body)?;
    let settings_json = serde_json::to_string(&input.settings)
        .map_err(|e| AppError::Internal(format!("Failed to serialize request settings: {e}")))?;
    let post_response_json = serde_json::to_string(&input.post_response)
        .map_err(|e| AppError::Internal(format!("Failed to serialize post_response: {e}")))?;

    let mut tx = begin_write_tx(pool).await?;

    let target_id = if let Some(existing_id) = input
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let res = sqlx::query(
            "UPDATE requests
             SET collection_id = ?, folder_id = ?, name = ?, method = ?, url = ?,
                 headers_json = ?, query_params_json = ?, auth_type = ?, auth_config_json = ?,
                 body_type = ?, body_content = ?, settings_json = ?, post_response_json = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(&input.collection_id)
        .bind(&input.folder_id)
        .bind(input.name.trim())
        .bind(input.method.as_str())
        .bind(&input.url)
        .bind(&headers_json)
        .bind(&query_params_json)
        .bind(auth_type)
        .bind(&auth_config_json)
        .bind(body_type)
        .bind(&body_content)
        .bind(&settings_json)
        .bind(&post_response_json)
        .bind(&now)
        .bind(existing_id)
        .execute(&mut *tx)
        .await?;

        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "Saved request '{existing_id}' not found"
            )));
        }
        existing_id.to_string()
    } else {
        let id = Uuid::now_v7().to_string();
        let next_order: i64 = match input.folder_id.as_deref() {
            Some(fid) => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0)
                     FROM requests
                     WHERE collection_id = ? AND folder_id = ?",
                )
                .bind(&input.collection_id)
                .bind(fid)
                .fetch_one(&mut *tx)
                .await?
            }
            None => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0)
                     FROM requests
                     WHERE collection_id = ? AND folder_id IS NULL",
                )
                .bind(&input.collection_id)
                .fetch_one(&mut *tx)
                .await?
            }
        };

        sqlx::query(
            "INSERT INTO requests (
                id, collection_id, folder_id, name, method, url,
                headers_json, query_params_json, auth_type, auth_config_json,
                body_type, body_content, settings_json, post_response_json, sort_order, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&input.collection_id)
        .bind(&input.folder_id)
        .bind(input.name.trim())
        .bind(input.method.as_str())
        .bind(&input.url)
        .bind(&headers_json)
        .bind(&query_params_json)
        .bind(auth_type)
        .bind(&auth_config_json)
        .bind(body_type)
        .bind(&body_content)
        .bind(&settings_json)
        .bind(&post_response_json)
        .bind(next_order)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        id
    };

    tx.commit().await?;
    get_request_by_id(pool, &target_id).await
}

pub async fn move_request(
    pool: &SqlitePool,
    id: &str,
    target_collection_id: &str,
    target_folder_id: Option<&str>,
    sort_order: Option<i64>,
) -> AppResult<SavedRequest> {
    let now = Utc::now().to_rfc3339();
    let mut tx = begin_write_tx(pool).await?;

    let effective_order = match sort_order {
        Some(order) => order,
        None => match target_folder_id {
            Some(fid) => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0)
                     FROM requests
                     WHERE collection_id = ? AND folder_id = ?",
                )
                .bind(target_collection_id)
                .bind(fid)
                .fetch_one(&mut *tx)
                .await?
            }
            None => {
                sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0)
                     FROM requests
                     WHERE collection_id = ? AND folder_id IS NULL",
                )
                .bind(target_collection_id)
                .fetch_one(&mut *tx)
                .await?
            }
        },
    };

    let res = sqlx::query(
        "UPDATE requests
         SET collection_id = ?, folder_id = ?, sort_order = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(target_collection_id)
    .bind(target_folder_id)
    .bind(effective_order)
    .bind(&now)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Saved request '{id}' not found")));
    }

    tx.commit().await?;
    get_request_by_id(pool, id).await
}

pub async fn duplicate_request(pool: &SqlitePool, id: &str) -> AppResult<SavedRequest> {
    let source = get_request_by_id(pool, id).await?;
    let copy_name = format!("{} (Copy)", source.name);

    let input = SaveRequestInput {
        id: None,
        collection_id: source.collection_id,
        folder_id: source.folder_id,
        name: copy_name,
        method: source.method,
        url: source.url,
        query_params: source.query_params,
        headers: source.headers,
        auth: source.auth,
        body: source.body,
        settings: source.settings,
        post_response: source.post_response,
    };

    save_request(pool, &input).await
}

pub async fn delete_request(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let res = sqlx::query("DELETE FROM requests WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}
