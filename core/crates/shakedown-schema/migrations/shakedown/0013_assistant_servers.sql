-- shakedown 13: the MCP servers the assistant may use, as a person added them in Settings › Assistant. A server is
-- reached over streamable HTTP (`url`, with an optional secret sent as the header `header`) or started as a program
-- (`command` with `args`, and environment variables whose values are the secret). Kept here and never in a project
-- file: a project from git must not be able to start programs or send data away. The secret is sealed with the vault
-- (context "assistant_server:<id>:secret") and never returned; `env_names` lists the variables without their values.
-- `version` goes up with each change, so a call the person agreed to never goes to a changed server. Personal use
-- only, like `assistant_sessions`: nothing here names an owner.
CREATE TABLE shakedown.assistant_servers (
  id            uuid        PRIMARY KEY,
  name          text        NOT NULL UNIQUE CHECK (name ~ '^[a-z0-9][a-z0-9-]{0,39}$'),
  transport     text        NOT NULL CHECK (transport IN ('http', 'stdio')),
  url           text        CHECK (length(url) <= 2048),
  header        text        CHECK (length(header) <= 100),
  command       text        CHECK (length(command) <= 1024),
  args          jsonb       NOT NULL DEFAULT '[]',
  env_names     jsonb       NOT NULL DEFAULT '[]',
  sealed_secret bytea,
  version       bigint      NOT NULL DEFAULT 1 CHECK (version >= 1),
  created_at    timestamptz NOT NULL DEFAULT now(),
  updated_at    timestamptz NOT NULL DEFAULT now(),
  CHECK ((transport = 'http' AND url IS NOT NULL AND command IS NULL)
      OR (transport = 'stdio' AND command IS NOT NULL AND url IS NULL))
);
COMMENT ON TABLE shakedown.assistant_servers IS 'MCP servers a person connected for the assistant. The secret is sealed and never returned.';
