-- RustAPI initial SQLite schema (all 7 core tables)

-- 1. Collections
CREATE TABLE IF NOT EXISTS collections (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    sort_order  INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- 2. Folders (supports arbitrary nesting depth via parent_folder_id)
CREATE TABLE IF NOT EXISTS folders (
    id               TEXT PRIMARY KEY NOT NULL,
    collection_id    TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    parent_folder_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
    name             TEXT NOT NULL,
    sort_order       INTEGER NOT NULL DEFAULT 0,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_folders_collection_parent
    ON folders(collection_id, parent_folder_id, sort_order);

-- 3. Saved Requests
CREATE TABLE IF NOT EXISTS requests (
    id                TEXT PRIMARY KEY NOT NULL,
    collection_id     TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    folder_id         TEXT REFERENCES folders(id) ON DELETE CASCADE,
    name              TEXT NOT NULL,
    method            TEXT NOT NULL CHECK (method IN ('GET','POST','PUT','PATCH','DELETE','HEAD','OPTIONS')),
    url               TEXT NOT NULL DEFAULT '',
    headers_json      TEXT NOT NULL DEFAULT '[]',
    query_params_json TEXT NOT NULL DEFAULT '[]',
    auth_type         TEXT NOT NULL DEFAULT 'none',
    auth_config_json  TEXT NOT NULL DEFAULT '{}',
    body_type         TEXT NOT NULL DEFAULT 'none',
    body_content      TEXT NOT NULL DEFAULT '',
    settings_json     TEXT NOT NULL DEFAULT '{}',
    sort_order        INTEGER NOT NULL DEFAULT 0,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_requests_collection_folder
    ON requests(collection_id, folder_id, sort_order);

-- 4. Environments (Local, Development, Staging, Production, etc.)
CREATE TABLE IF NOT EXISTS environments (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL UNIQUE,
    is_active  INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 5. Environment Variables (separates public values and OS Credential Store references)
CREATE TABLE IF NOT EXISTS environment_variables (
    id             TEXT PRIMARY KEY NOT NULL,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    key            TEXT NOT NULL,
    value          TEXT NOT NULL DEFAULT '',
    is_secret      INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
    secret_ref     TEXT,
    enabled        INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    UNIQUE(environment_id, key)
);
CREATE INDEX IF NOT EXISTS idx_env_vars_env_id
    ON environment_variables(environment_id);

-- 6. Request History (metadata + redacted request snapshot only; never stores large response bodies)
CREATE TABLE IF NOT EXISTS request_history (
    id                    TEXT PRIMARY KEY NOT NULL,
    request_id            TEXT REFERENCES requests(id) ON DELETE SET NULL,
    method                TEXT NOT NULL,
    url                   TEXT NOT NULL,
    status_code           INTEGER,
    status_text           TEXT,
    duration_ms           INTEGER NOT NULL DEFAULT 0,
    ttfb_ms               INTEGER,
    response_size_bytes   INTEGER NOT NULL DEFAULT 0,
    request_snapshot_json TEXT NOT NULL,
    response_headers_json TEXT NOT NULL DEFAULT '[]',
    error_message         TEXT,
    executed_at           TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_history_executed_at
    ON request_history(executed_at DESC);
CREATE INDEX IF NOT EXISTS idx_history_url_method
    ON request_history(method, url);

-- 7. App Settings (Key-Value JSON)
CREATE TABLE IF NOT EXISTS app_settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
