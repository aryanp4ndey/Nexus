CREATE TABLE IF NOT EXISTS threads (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL CHECK (length(title) <= 200),
    created_at_utc TEXT NOT NULL,
    updated_at_utc TEXT NOT NULL,
    metadata_json TEXT CHECK (metadata_json IS NULL OR length(metadata_json) <= 16384)
);

CREATE INDEX IF NOT EXISTS idx_threads_updated
    ON threads(updated_at_utc DESC, id DESC);

CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL CHECK (seq >= 1),
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
    content TEXT NOT NULL CHECK (length(content) <= 131072),
    model TEXT CHECK (model IS NULL OR length(model) <= 128),
    status TEXT NOT NULL CHECK (status IN ('pending', 'streaming', 'completed', 'interrupted', 'failed')),
    created_at_utc TEXT NOT NULL,
    metadata_json TEXT CHECK (metadata_json IS NULL OR length(metadata_json) <= 16384),
    UNIQUE(thread_id, seq)
);

CREATE INDEX IF NOT EXISTS idx_messages_thread_seq
    ON messages(thread_id, seq ASC);

CREATE TABLE IF NOT EXISTS preferences (
    key TEXT PRIMARY KEY CHECK (key IN ('reduced_motion', 'selected_model', 'preferred_language')),
    value_json TEXT NOT NULL CHECK (length(value_json) <= 4096),
    updated_at_utc TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_policy (
    catalog_id TEXT PRIMARY KEY CHECK (catalog_id IN ('notepad', 'calculator')),
    policy TEXT NOT NULL CHECK (policy IN ('disabled', 'ask')),
    updated_at_utc TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_events (
    id TEXT PRIMARY KEY,
    request_id TEXT NOT NULL,
    created_at_utc TEXT NOT NULL,
    source TEXT NOT NULL CHECK (length(source) <= 64),
    action TEXT NOT NULL CHECK (length(action) <= 64),
    catalog_id TEXT CHECK (catalog_id IS NULL OR length(catalog_id) <= 64),
    stage TEXT NOT NULL CHECK (length(stage) <= 64),
    result_code TEXT NOT NULL CHECK (length(result_code) <= 64)
);

CREATE INDEX IF NOT EXISTS idx_audit_request_time
    ON audit_events(request_id, created_at_utc DESC);

CREATE INDEX IF NOT EXISTS idx_audit_time
    ON audit_events(created_at_utc DESC, id DESC);
