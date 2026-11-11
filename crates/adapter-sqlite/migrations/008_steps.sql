CREATE TABLE steps (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id),
    key             TEXT NOT NULL,
    title           TEXT NOT NULL,
    prompt          TEXT NOT NULL,
    agent_id        TEXT NOT NULL,
    status          TEXT NOT NULL,
    position        INTEGER NOT NULL,
    last_session_id TEXT,
    updated_at      INTEGER NOT NULL,
    UNIQUE (project_id, key)
);
CREATE INDEX idx_steps_project ON steps(project_id, position);

CREATE TABLE step_deps (
    step_id    TEXT NOT NULL REFERENCES steps(id) ON DELETE CASCADE,
    depends_on TEXT NOT NULL REFERENCES steps(id) ON DELETE CASCADE,
    PRIMARY KEY (step_id, depends_on)
);

ALTER TABLE sessions ADD COLUMN step_id TEXT REFERENCES steps(id);
