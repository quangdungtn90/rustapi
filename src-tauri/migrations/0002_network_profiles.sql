-- Phase 3 network security profiles & WebSocket presets
-- Backwards-compatible with Phase 1/2 backups (auto-applied on restore).

-- 8. Reusable Proxy Profiles (passwords stored exclusively in OS Credential Manager)
CREATE TABLE IF NOT EXISTS proxy_profiles (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL UNIQUE,
    scheme       TEXT NOT NULL CHECK (scheme IN ('http', 'https', 'socks5', 'socks5h')),
    host         TEXT NOT NULL,
    port         INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
    username     TEXT NOT NULL DEFAULT '',
    has_password INTEGER NOT NULL DEFAULT 0 CHECK (has_password IN (0, 1)),
    secret_ref   TEXT,
    no_proxy     TEXT NOT NULL DEFAULT '',
    is_default   INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- 9. Custom Root / Intermediate CA Certificates (PEM validated, merged with OS trust store)
CREATE TABLE IF NOT EXISTS ca_certificates (
    id                 TEXT PRIMARY KEY NOT NULL,
    name               TEXT NOT NULL,
    pem_content        TEXT NOT NULL,
    fingerprint_sha256 TEXT NOT NULL UNIQUE,
    cert_count         INTEGER NOT NULL DEFAULT 1,
    enabled            INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);

-- 10. Saved WebSocket Endpoint Presets
CREATE TABLE IF NOT EXISTS ws_presets (
    id                TEXT PRIMARY KEY NOT NULL,
    name              TEXT NOT NULL,
    url               TEXT NOT NULL,
    headers_json      TEXT NOT NULL DEFAULT '[]',
    query_params_json TEXT NOT NULL DEFAULT '[]',
    auth_type         TEXT NOT NULL DEFAULT 'none',
    auth_config_json  TEXT NOT NULL DEFAULT '{}',
    subprotocols_json TEXT NOT NULL DEFAULT '[]',
    verify_tls        INTEGER NOT NULL DEFAULT 1 CHECK (verify_tls IN (0, 1)),
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);
