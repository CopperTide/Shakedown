---
name: connect-agent
description: Use when someone wants to test their own agent system in Shakedown (an agent behind a URL, Claude Code, Codex, or code in LangGraph, CrewAI or the OpenAI Agents SDK), or wants another agent such as Claude Code to use Shakedown over MCP.
---
# Connect an agent

Shakedown tests an agent system where it already runs. The agent works against the world's tools,
and every call it makes is recorded and scored. An agent setup file says how its team runs, in
`team.kind`.

| Their agent | `team.kind` | What they need |
|---|---|---|
| A service behind a URL that speaks `shakedown-agent/1` | `http` | Its `url`, and `auth` if it needs a credential |
| Claude Code or Codex, signed in on this machine | `claude-code` or `codex` | Nothing more |
| Code in LangGraph, CrewAI or the OpenAI Agents SDK | `code` | A driver: a short program with the Python SDK's adapters |
| A model on their own key, run by Shakedown | `builtin` | A stored model key and a role |

## Steps

1. Ask what their agent is and where it runs, unless they said. Read their setups with `setups_get`
   to see what exists.
2. For an agent behind a URL, the person tests it first on the Connect your agent page,
   `/connect`: **Test connection**, then **Use this agent**. That page holds credentials, so you may
   open it and point at it with `app_open` and `app_point`, but the person types and clicks there.
3. Write the setup with `setups_put`. A credential is never written into the file: `auth` names a
   stored custom key (`key`), or on a local Shakedown an environment variable whose name starts with
   `SHAKEDOWN_AGENT_` (`env`). Header values typed in the app stay in memory, not in files.
4. For code in a framework, explain the driver: it registers each of their agents and hands the
   framework the agent's tools and model, and their agent code stays as it is. Search the docs with
   `docs_search` ("drivers and adapters") and cite them. Such a setup can't be deployed from a file
   yet; a Code connection on `/connect` launches the driver for each run.
5. Offer a first run: the `build-experiment` skill covers the experiment and the deploy.
6. For an agent that should use Shakedown itself, such as Claude Code, give the MCP command and cite
   the docs: `shaked mcp --project FOLDER` over stdio, or `POST /mcp` with a token. Add `--core` (or
   `?tools=core`) to list only the core operations, which keeps the agent's prompt short.

An HTTP agent whose credential is a stored key:

```yaml
format: shakedown-setup/1
label: Our support agent
team:
  kind: http
  url: https://agents.example.com/shakedown
  auth:
    key: support-agent-token
```

## Done

- A setup in the project reaches their agent, with no secret in its file.
- The person knows how to start a first run, or one has run.

## Mistakes to avoid

- Writing a token or a password into a setup. It is a problem in the file, and it would end up in git.
- Promising that `code` or `madl` setups deploy from a file. They don't yet.
- Clicking or typing on `/connect` or under Settings. Point, and let the person do it.
- Telling them to change their agent's code to fit Shakedown. A URL agent speaks one small
  protocol, and a framework agent only needs a driver.
- Giving another product's menus or commands as steps here. Answer from Shakedown's docs.
