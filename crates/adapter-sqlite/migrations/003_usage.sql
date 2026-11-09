ALTER TABLE sessions ADD COLUMN resumed_from TEXT;

CREATE TABLE agent_usage (
    message_id     TEXT PRIMARY KEY,
    session_id     TEXT NOT NULL REFERENCES sessions(id),
    model          TEXT NOT NULL,
    input          INTEGER NOT NULL,
    output         INTEGER NOT NULL,
    cache_read     INTEGER NOT NULL,
    cache_write_5m INTEGER NOT NULL,
    cache_write_1h INTEGER NOT NULL,
    sidechain      INTEGER NOT NULL,
    cost_usd       REAL NOT NULL,
    priced         INTEGER NOT NULL,
    ts             INTEGER NOT NULL
);
CREATE INDEX idx_usage_session ON agent_usage(session_id);
