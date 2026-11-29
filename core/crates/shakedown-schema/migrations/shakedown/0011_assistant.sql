-- shakedown 11: the assistant. `assistant_sessions` keeps each conversation, so it survives a reload and a restart.
-- `assistant_notes` keeps what a small model noted about a stretch of a run's steps, under a hash of what it read:
-- a fork starts with its parent's steps, so it finds its parent's notes. Personal use only: nothing here names an
-- owner, and shaked reads and writes neither table where it serves others.
CREATE TABLE shakedown.assistant_sessions (
  id         text        PRIMARY KEY,
  title      text        NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  doc        text        NOT NULL,   -- JSON kept as text: jsonb would reorder keys (the prompt cache matches bytes) and refuses \u0000
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX assistant_sessions_recent ON shakedown.assistant_sessions (updated_at DESC);
COMMENT ON TABLE shakedown.assistant_sessions IS 'One row per assistant conversation: what is shown and what the model is sent, as JSON text.';

CREATE TABLE shakedown.assistant_notes (
  key        text        PRIMARY KEY CHECK (key ~ '^[0-9a-f]{64}$'),   -- sha256 of the notes' version, model, ticket and steps
  doc        text        NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
COMMENT ON TABLE shakedown.assistant_notes IS 'A small model''s notes on a stretch of a run''s steps, under a hash of what it read. A cache: rows can be deleted.';
