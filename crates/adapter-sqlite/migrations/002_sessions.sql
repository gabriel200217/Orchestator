CREATE TABLE sessions (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    agent_id    TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    total_secs  INTEGER NOT NULL DEFAULT 0,
    active_secs INTEGER NOT NULL DEFAULT 0,
    exit_code   INTEGER
);
CREATE INDEX idx_sessions_project_started ON sessions(project_id, started_at);

CREATE TABLE activity_segments (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    start_ms   INTEGER NOT NULL,
    end_ms     INTEGER NOT NULL
);
CREATE INDEX idx_segments_session ON activity_segments(session_id);
