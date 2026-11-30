-- shakedown 12: the assistant's memory. What the person asked it to keep for one project folder, such as their
-- preferences, at most 4 KB of text. It is kept here and never in a project file: a project from git must not be able
-- to give the assistant its own preferences. Each change bumps `version`, and one based on an older version is
-- refused, so one change never overwrites another. Personal use only, like `assistant_sessions`: nothing here names
-- an owner, and shaked reads and writes it only for a person on their own shaked.
CREATE TABLE shakedown.assistant_memory (
  folder     text        PRIMARY KEY CHECK (length(folder) BETWEEN 1 AND 4096),   -- the project folder's path
  text       text        NOT NULL CHECK (octet_length(text) <= 4096),
  version    bigint      NOT NULL CHECK (version >= 1),
  updated_at timestamptz NOT NULL DEFAULT now()
);
COMMENT ON TABLE shakedown.assistant_memory IS 'What the assistant keeps for a project folder at the person''s request: their preferences. Never a project file.';
