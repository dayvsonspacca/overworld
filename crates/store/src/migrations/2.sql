-- The user took the project off the lists of this machine. Everything of it
-- stays, for when its folder is added again.
ALTER TABLE project_paths ADD COLUMN removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1));
