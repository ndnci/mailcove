-- Mailcove initial schema. All timestamps are Unix epoch milliseconds (INTEGER).
-- Identifiers are UUIDv7 strings (time-ordered, safe to expose).

CREATE TABLE users (
    id              TEXT PRIMARY KEY,
    email           TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name            TEXT NOT NULL DEFAULT '',
    password_hash   TEXT,
    role            TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    oidc_issuer     TEXT,
    oidc_subject    TEXT,
    disabled        INTEGER NOT NULL DEFAULT 0,
    ui_mode         TEXT NOT NULL DEFAULT 'simple' CHECK (ui_mode IN ('simple', 'advanced')),
    locale          TEXT NOT NULL DEFAULT 'en',
    created_at      INTEGER NOT NULL,
    last_login_at   INTEGER
);
CREATE UNIQUE INDEX users_oidc ON users (oidc_issuer, oidc_subject) WHERE oidc_subject IS NOT NULL;

CREATE TABLE sessions (
    token_hash      TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at      INTEGER NOT NULL,
    expires_at      INTEGER NOT NULL,
    last_seen_at    INTEGER NOT NULL,
    user_agent      TEXT NOT NULL DEFAULT '',
    ip              TEXT NOT NULL DEFAULT ''
);
CREATE INDEX sessions_user ON sessions (user_id);
CREATE INDEX sessions_expiry ON sessions (expires_at);

CREATE TABLE projects (
    id              TEXT PRIMARY KEY,
    slug            TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    color           TEXT NOT NULL DEFAULT '#1565d8',
    retention_hours INTEGER,
    max_messages    INTEGER,
    created_at      INTEGER NOT NULL
);

CREATE TABLE project_members (
    project_id      TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role            TEXT NOT NULL CHECK (role IN ('admin', 'member', 'viewer')),
    created_at      INTEGER NOT NULL,
    PRIMARY KEY (project_id, user_id)
);
CREATE INDEX project_members_user ON project_members (user_id);

CREATE TABLE inboxes (
    id                  TEXT PRIMARY KEY,
    project_id          TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    slug                TEXT NOT NULL,
    name                TEXT NOT NULL,
    kind                TEXT NOT NULL CHECK (kind IN ('default', 'standard', 'temporary')),
    smtp_username       TEXT UNIQUE,
    smtp_password_hash  TEXT,
    recipient_patterns  TEXT NOT NULL DEFAULT '[]',
    simulation          TEXT NOT NULL DEFAULT '{}',
    expires_at          INTEGER,
    created_at          INTEGER NOT NULL,
    UNIQUE (project_id, slug)
);
CREATE INDEX inboxes_expiry ON inboxes (expires_at) WHERE expires_at IS NOT NULL;

CREATE TABLE messages (
    id                  TEXT PRIMARY KEY,
    project_id          TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    inbox_id            TEXT NOT NULL REFERENCES inboxes (id) ON DELETE CASCADE,
    message_id          TEXT NOT NULL DEFAULT '',
    subject             TEXT NOT NULL DEFAULT '',
    from_addr           TEXT NOT NULL DEFAULT '',
    from_name           TEXT NOT NULL DEFAULT '',
    to_addrs            TEXT NOT NULL DEFAULT '[]',
    cc_addrs            TEXT NOT NULL DEFAULT '[]',
    bcc_addrs           TEXT NOT NULL DEFAULT '[]',
    envelope_from       TEXT NOT NULL DEFAULT '',
    envelope_to         TEXT NOT NULL DEFAULT '[]',
    snippet             TEXT NOT NULL DEFAULT '',
    size                INTEGER NOT NULL,
    attachment_count    INTEGER NOT NULL DEFAULT 0,
    has_html            INTEGER NOT NULL DEFAULT 0,
    is_read             INTEGER NOT NULL DEFAULT 0,
    is_starred          INTEGER NOT NULL DEFAULT 0,
    tags                TEXT NOT NULL DEFAULT '[]',
    remote_addr         TEXT NOT NULL DEFAULT '',
    smtp_username       TEXT,
    sent_at             INTEGER,
    received_at         INTEGER NOT NULL,
    raw                 BLOB NOT NULL
);
CREATE INDEX messages_project_received ON messages (project_id, received_at DESC);
CREATE INDEX messages_inbox_received ON messages (inbox_id, received_at DESC);

-- Full-text index over the searchable parts of a message. Rows are keyed by messages.rowid.
CREATE VIRTUAL TABLE messages_fts USING fts5 (
    subject, sender, recipients, body, headers,
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid = old.rowid;
END;

CREATE TABLE api_tokens (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    token_hash      TEXT NOT NULL UNIQUE,
    prefix          TEXT NOT NULL,
    user_id         TEXT REFERENCES users (id) ON DELETE CASCADE,
    project_id      TEXT REFERENCES projects (id) ON DELETE CASCADE,
    role            TEXT NOT NULL CHECK (role IN ('admin', 'member', 'viewer')),
    created_by      TEXT,
    created_at      INTEGER NOT NULL,
    last_used_at    INTEGER,
    expires_at      INTEGER,
    CHECK (user_id IS NOT NULL OR project_id IS NOT NULL)
);

CREATE TABLE share_links (
    id              TEXT PRIMARY KEY,
    message_id      TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    token_hash      TEXT NOT NULL UNIQUE,
    created_by      TEXT,
    created_at      INTEGER NOT NULL,
    expires_at      INTEGER NOT NULL
);
CREATE INDEX share_links_message ON share_links (message_id);

CREATE TABLE webhooks (
    id                  TEXT PRIMARY KEY,
    project_id          TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    inbox_id            TEXT REFERENCES inboxes (id) ON DELETE CASCADE,
    name                TEXT NOT NULL,
    url                 TEXT NOT NULL,
    secret              TEXT NOT NULL,
    filter              TEXT NOT NULL DEFAULT '{}',
    batch_size          INTEGER NOT NULL DEFAULT 1,
    batch_window_ms     INTEGER NOT NULL DEFAULT 0,
    include_raw         INTEGER NOT NULL DEFAULT 0,
    include_attachments INTEGER NOT NULL DEFAULT 1,
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL
);
CREATE INDEX webhooks_project ON webhooks (project_id);

CREATE TABLE webhook_deliveries (
    id              TEXT PRIMARY KEY,
    webhook_id      TEXT NOT NULL REFERENCES webhooks (id) ON DELETE CASCADE,
    event           TEXT NOT NULL,
    message_ids     TEXT NOT NULL DEFAULT '[]',
    status          TEXT NOT NULL CHECK (status IN ('pending', 'success', 'failed')),
    attempts        INTEGER NOT NULL DEFAULT 0,
    response_status INTEGER,
    error           TEXT,
    duration_ms     INTEGER,
    created_at      INTEGER NOT NULL,
    next_attempt_at INTEGER
);
CREATE INDEX webhook_deliveries_hook ON webhook_deliveries (webhook_id, created_at DESC);
CREATE INDEX webhook_deliveries_pending ON webhook_deliveries (status, next_attempt_at);

CREATE TABLE audit_log (
    id              TEXT PRIMARY KEY,
    actor           TEXT NOT NULL,
    action          TEXT NOT NULL,
    target          TEXT NOT NULL DEFAULT '',
    project_id      TEXT,
    ip              TEXT NOT NULL DEFAULT '',
    created_at      INTEGER NOT NULL
);
CREATE INDEX audit_log_created ON audit_log (created_at DESC);

CREATE TABLE oidc_states (
    state           TEXT PRIMARY KEY,
    nonce           TEXT NOT NULL,
    pkce_verifier   TEXT NOT NULL,
    redirect_to     TEXT NOT NULL DEFAULT '/',
    created_at      INTEGER NOT NULL
);
