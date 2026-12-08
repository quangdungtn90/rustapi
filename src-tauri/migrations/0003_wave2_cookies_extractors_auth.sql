-- Wave 2: Auto Cookie Jar, Auth Inheritance on Collections/Folders, and Post-Response Extractors/Assertions

CREATE TABLE IF NOT EXISTS cookies (
    id          TEXT PRIMARY KEY NOT NULL,
    domain      TEXT NOT NULL,
    path        TEXT NOT NULL DEFAULT '/',
    name        TEXT NOT NULL,
    value       TEXT NOT NULL,
    expires_at  TEXT,
    secure      INTEGER NOT NULL DEFAULT 0,
    http_only   INTEGER NOT NULL DEFAULT 0,
    same_site   TEXT,
    updated_at  TEXT NOT NULL,
    UNIQUE(domain, path, name)
);

CREATE INDEX IF NOT EXISTS idx_cookies_domain ON cookies(domain);

ALTER TABLE collections ADD COLUMN auth_json TEXT NOT NULL DEFAULT '{"type":"none"}';
ALTER TABLE folders ADD COLUMN auth_json TEXT NOT NULL DEFAULT '{"type":"none"}';
ALTER TABLE requests ADD COLUMN post_response_json TEXT NOT NULL DEFAULT '{}';
