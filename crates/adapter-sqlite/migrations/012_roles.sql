ALTER TABLE steps ADD COLUMN role TEXT;
ALTER TABLE sessions ADD COLUMN role TEXT;

CREATE TABLE role_prompts (
    project_id TEXT NOT NULL REFERENCES projects(id),
    role       TEXT NOT NULL,
    body       TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, role)
);
