CREATE TABLE tool_calls (
    tool_use_id TEXT PRIMARY KEY,
    session_id  TEXT NOT NULL REFERENCES sessions(id),
    name        TEXT NOT NULL,
    server      TEXT,
    detail      TEXT,
    sidechain   INTEGER NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    is_error    INTEGER
);
CREATE INDEX idx_tool_calls_session ON tool_calls(session_id);
CREATE INDEX idx_tool_calls_started ON tool_calls(started_at);
ALTER TABLE sessions ADD COLUMN tools_scanned INTEGER NOT NULL DEFAULT 0;
