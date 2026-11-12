CREATE TABLE repos (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id),
    name       TEXT NOT NULL,
    path       TEXT NOT NULL,
    position   INTEGER NOT NULL,
    archived   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_repos_project ON repos(project_id, position);

ALTER TABLE projects ADD COLUMN agents_see_all_repos INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN repo_id TEXT REFERENCES repos(id);
ALTER TABLE sessions ADD COLUMN all_repos INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN repo_id TEXT REFERENCES repos(id);
ALTER TABLE steps ADD COLUMN repo_id TEXT REFERENCES repos(id);
