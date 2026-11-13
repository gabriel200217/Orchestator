ALTER TABLE tasks ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual';
ALTER TABLE tasks ADD COLUMN created_by_session TEXT REFERENCES sessions(id);

CREATE TABLE task_comments (
    id          TEXT PRIMARY KEY,
    task_id     TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    author      TEXT NOT NULL,
    session_id  TEXT REFERENCES sessions(id),
    body        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_task_comments_task ON task_comments(task_id, created_at);

CREATE TABLE docs (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    repo_id     TEXT REFERENCES repos(id),
    title       TEXT NOT NULL,
    body        TEXT NOT NULL,
    session_id  TEXT REFERENCES sessions(id),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX idx_docs_project ON docs(project_id, updated_at);
