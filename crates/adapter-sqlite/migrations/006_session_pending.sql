CREATE TABLE session_pending (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id),
    files      INTEGER NOT NULL,
    added      INTEGER NOT NULL,
    removed    INTEGER NOT NULL
);
