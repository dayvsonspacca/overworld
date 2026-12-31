-- The last pull request opened from the thread. Both are set together.
ALTER TABLE threads ADD COLUMN pull_request_url TEXT;
-- `PullRequestState` as JSON.
ALTER TABLE threads ADD COLUMN pull_request_state TEXT;
ALTER TABLE threads ADD COLUMN closed INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0, 1));
