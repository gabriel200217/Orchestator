CREATE TABLE milestones (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    title       TEXT NOT NULL,
    due         TEXT,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_milestones_project ON milestones(project_id);

CREATE TABLE tasks (
    id            TEXT PRIMARY KEY,
    project_id    TEXT NOT NULL REFERENCES projects(id),
    milestone_id  TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    title         TEXT NOT NULL,
    body          TEXT NOT NULL DEFAULT '',
    status        TEXT NOT NULL DEFAULT 'backlog',
    assignee      TEXT,
    position      INTEGER NOT NULL,
    created_at    INTEGER NOT NULL,
    done_at       INTEGER
);
CREATE INDEX idx_tasks_project ON tasks(project_id);

CREATE TABLE task_deps (
    task_id     TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    blocked_by  TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, blocked_by)
);
