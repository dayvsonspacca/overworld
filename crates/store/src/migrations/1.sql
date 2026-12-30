-- Identifiers are the 16 bytes of the UUID. Times are milliseconds since the
-- Unix epoch, UTC. `changed_at` is when the row last changed, for a later sync.

CREATE TABLE machines (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    changed_at INTEGER NOT NULL
) STRICT;

-- One row: which of the machines this database lives on. Never synced.
CREATE TABLE this_machine (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    machine_id BLOB NOT NULL REFERENCES machines (id),
    changed_at INTEGER NOT NULL
) STRICT;

CREATE TABLE projects (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    name TEXT NOT NULL,
    remote TEXT,
    changed_at INTEGER NOT NULL
) STRICT;

CREATE INDEX projects_by_remote ON projects (remote);

CREATE TABLE project_paths (
    project_id BLOB NOT NULL REFERENCES projects (id),
    machine_id BLOB NOT NULL REFERENCES machines (id),
    path TEXT NOT NULL,
    changed_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, machine_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE threads (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    project_id BLOB NOT NULL REFERENCES projects (id),
    -- The owner. Only it runs the thread.
    machine_id BLOB NOT NULL REFERENCES machines (id),
    parent_id BLOB REFERENCES threads (id),
    title TEXT NOT NULL,
    -- `ThreadState` as JSON.
    state TEXT NOT NULL,
    model TEXT,
    -- The three are set together.
    worktree_path TEXT,
    worktree_branch TEXT,
    worktree_base TEXT,
    -- `Usage` as JSON.
    usage TEXT,
    -- Identifier of the agent's session, which exists only in the owner.
    session TEXT,
    updated_at INTEGER NOT NULL,
    changed_at INTEGER NOT NULL
) STRICT;

CREATE INDEX threads_by_machine ON threads (machine_id, updated_at);

CREATE TABLE messages (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    thread_id BLOB NOT NULL REFERENCES threads (id),
    -- Order in the thread, from 1.
    position INTEGER NOT NULL,
    at INTEGER NOT NULL,
    -- user, agent, tool, question or notice.
    kind TEXT NOT NULL,
    -- `MessageBody` as JSON.
    body TEXT NOT NULL,
    changed_at INTEGER NOT NULL
) STRICT;

CREATE UNIQUE INDEX messages_by_position ON messages (thread_id, position);
