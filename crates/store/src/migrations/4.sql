-- What the user teaches the agent. The supporting files of each version are in
-- the data folder.
CREATE TABLE skills (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    -- Of the current version. The older ones may have had another.
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    -- Kept, with its versions, so that a sync can tell it was deleted.
    deleted INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1)),
    changed_at INTEGER NOT NULL
) STRICT;

CREATE UNIQUE INDEX skills_by_name ON skills (name) WHERE NOT deleted;

-- Never changed after it is written.
CREATE TABLE skill_versions (
    skill_id BLOB NOT NULL REFERENCES skills (id),
    number INTEGER NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    body TEXT NOT NULL,
    -- Paths as a JSON list.
    files TEXT NOT NULL,
    saved_at INTEGER NOT NULL,
    PRIMARY KEY (skill_id, number)
) STRICT, WITHOUT ROWID;
