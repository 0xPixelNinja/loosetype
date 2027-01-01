-- Times are UTC milliseconds. Text columns named in `contracts::Private` types hold user text.
CREATE TABLE dictation (
    id          TEXT PRIMARY KEY,
    started_at  INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    state       TEXT NOT NULL CHECK (state IN ('recorded', 'transcribed', 'delivered', 'failed')),
    language    TEXT,
    engine_id   TEXT,
    pack_id     TEXT,
    original    TEXT,
    cleaned     TEXT,
    -- `cleaned`, or `original` without it: NFKC, lower case. Searched with LIKE.
    search_text TEXT,
    app_id      TEXT,
    app_name    TEXT,
    -- JSON of `Delivery`.
    delivery    TEXT,
    error_code  TEXT,
    retention_days INTEGER NOT NULL,
    -- From `contracts::expires_at`.
    expires_at  INTEGER NOT NULL,
    deleted_at  INTEGER
) STRICT;

CREATE INDEX dictation_expires_at ON dictation (expires_at);
CREATE INDEX dictation_deleted_at ON dictation (deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE audio (
    dictation_id TEXT PRIMARY KEY REFERENCES dictation (id) ON DELETE CASCADE,
    -- File name only, inside the recordings folder.
    file         TEXT NOT NULL UNIQUE,
    codec        TEXT NOT NULL,
    bytes        INTEGER NOT NULL,
    sha256       TEXT NOT NULL
) STRICT;

CREATE TABLE context_read (
    dictation_id TEXT PRIMARY KEY REFERENCES dictation (id) ON DELETE CASCADE,
    -- JSON of `ContextResult`.
    result       TEXT NOT NULL
) STRICT;

CREATE TABLE dictionary (
    id          INTEGER PRIMARY KEY,
    term        TEXT NOT NULL,
    -- NFKC, lower case.
    term_key    TEXT NOT NULL,
    sounds_like TEXT,
    -- Empty for every language, so the unique rule also covers it.
    language    TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL CHECK (source IN ('user', 'suggested')),
    created_at  INTEGER NOT NULL,
    UNIQUE (term_key, language)
) STRICT;

-- One row, `settings`, with the versioned JSON of `Settings`. Other keys belong to the store.
CREATE TABLE setting (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE installed_pack (
    id          TEXT NOT NULL,
    version     TEXT NOT NULL,
    dir         TEXT NOT NULL,
    -- JSON of `Pack` and its file list.
    manifest    TEXT NOT NULL,
    verified_at INTEGER NOT NULL,
    PRIMARY KEY (id, version)
) STRICT;
