-- The user picked the model for this thread. Otherwise it came from the
-- settings or from the agent.
ALTER TABLE threads ADD COLUMN model_picked INTEGER NOT NULL DEFAULT 0 CHECK (model_picked IN (0, 1));
