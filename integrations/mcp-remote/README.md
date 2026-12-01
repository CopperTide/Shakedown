# External MCP tools (`mcp-remote`)

Executes explicitly enabled tools on remote Streamable HTTP MCP servers as Shakedown world tools.
Calls use the ordinary world gates, agent read-only restrictions and event recording. One part supports
multiple named servers. No model or paid API call is needed for the included Stripe contract example.

This is a trusted **local runtime package**, not a hosted tenant connector executor. Endpoint access is
performed by the package, outside the hosted connector-discovery network policy. Install it only on a
local runner where its configured endpoints and credential paths are trusted.

## Quick start: no-account Stripe contract environment

From this folder:

```bash
docker compose -p shakedown-mcp-contract -f examples/compose.yaml up -d
uv run python -m mcp_remote.stripe_mock
```

The second command stays running on loopback port 12113. Stripe's official, digest-pinned
`stripe-mock` image serves port 12111. The fixture exposes three MCP tools: `list_customers`,
`create_customer`, `create_payment_intent`. It uses a dummy test key and cannot reach Stripe's live API.
Stop the fixture with Ctrl+C and the container with the same compose command ending in `down`.

The `mcp-payments` benchmark names this part and provides a payment-contract task. Once packages have
been scanned, select that runtime for a world, or create an external run with benchmark `mcp-payments`
and task `payment-contract`. This is a **stateless API contract exercise**, not an accounting ledger,
payment lifecycle simulator or a test of the official Stripe MCP server.

To test the integration directly:

```bash
SHAKEDOWN_TEST_STRIPE_MOCK=1 uv run --with pytest pytest -q
/path/to/shakedown-part-check . --config examples/stripe-mock.json
```

## Connect GitHub, Stripe or another MCP server

A world runtime's part declaration:

```json
{"part":"external","integration":"mcp-remote","config":{"servers":{
  "github":{"preset":"github","token_file":"/absolute/private/path/github-token",
            "read_tools":["get_me","search_repositories"],"write_tools":[]},
  "stripe":{"preset":"stripe","token_file":"/absolute/private/path/stripe-sandbox-agent-key",
            "read_tools":["get_stripe_account_info"],"write_tools":[]}
}}}
```

Use an account-issued GitHub token scoped to a disposable repository and a Stripe agent key scoped to
an isolated sandbox. The presets resolve to `https://api.githubcopilot.com/mcp/` and
`https://mcp.stripe.com`. A custom `url` works too. Missing enabled tools fail preflight, so inspect the
server's actual catalog before choosing names. Multiple configured servers must all pass startup.

`token_file` is a reference, not a secret copied into the world. Keep the file private (mode 0600).
Alternatively use `token_env`; shaked sanitizes subprocess environments, so explicitly supply that
variable through its documented `SHAKEDOWN_RUN_MCP_REMOTE` override. The UI's discovery vault keys are
**not automatically resolved by this package**. OAuth consent/refresh is not implemented here.
Never put tokens directly in configuration. HTTPS is required except for loopback fixtures; URL user
info/query credentials and redirects are rejected. Local stdio commands are supported only as explicit argument arrays in this trusted local package; no shell is used.

Agent tools:

- `mcp_list {server}`: enabled remote tools and their schemas.
- `mcp_read {server, tool, arguments}`: only names in `read_tools`.
- `mcp_write {server, tool, arguments}`: only names in `write_tools`.

Both allowlists default to empty. Classifying a tool as read-only is a configuration decision requiring
review; remote annotations are not proof. An explicit server `readOnlyHint: false` conflicts with a read
allowlist and fails startup. Arguments are validated locally. Optional `argument_constraints` maps enabled tool names to additional
JSON Schemas. Use `required` plus `properties.owner.const` and `properties.repo.const` to confine GitHub
file tools to one test repository; these restrictions are checked before sending any request. External schema references are refused.
Writes are never retried automatically: a timeout can mean the operation happened. Such calls retain
the write effect and an unknown-outcome observation. Tool-level `isError` is recorded as a tool failure.

## State and transport limits

External services cannot be saved, rolled back or replayed by this package. It declares `exact: none`
and `approximate: false`; save/restore/diff requests fail explicitly. `inspect` returns only the last
observation in this process, not a complete inventory or an authoritative snapshot of the vendor.
Use dedicated test accounts and external cleanup for SaaS. Use ERPNext or other owned local services
when a world needs exact state forks.

Transport supports the 2025-11-25, 2025-06-18 and 2025-03-26 initialization flow, session headers,
JSON and SSE results, bounded pagination and 2 MiB responses. No server-to-client sampling,
elicitation, reconnect/resumption, OAuth refresh, legacy SSE or newer stateless protocol.
Local stdio uses bounded newline-delimited JSON, deadlines and process-group cleanup.
Responses remain vendor-provided data in the run; use test data appropriate for the project.

## Verified

Unit tests exercise handshake/session propagation, pagination, SSE, size bounds, redacted transport
errors, redirect refusal, no automatic retries, effect allowlists, argument validation, failed-start
cleanup and refusal of unsupported restore. A live test exercises the actual official stripe-mock
0.206.0 image through the loopback MCP adapter and the part's write path. The part conformance checker
passes with `examples/stripe-mock.json`; no restore support is claimed.

Vendor account verification is separate from those tests. See the local deployment report for the
specific accounts/operations tested; a preset does not imply every vendor operation is supported.

## Which Stripe test environment?

- [stripe-mock](https://github.com/stripe/stripe-mock): local, stateless, generated fixture responses;
  useful for API shapes, not payment behavior or decline scenarios.
- [Stripe sandboxes](https://docs.stripe.com/sandboxes): isolated hosted state and test payments without
  money movement; use these for workflow verification.
- [Issuing testing](https://docs.stripe.com/issuing/testing): test card authorization/capture/refund
  flows, closer to card-issuing processor simulations. Product access may be required.
- [Official Stripe MCP](https://docs.stripe.com/mcp): hosted agent tools; its advertised tool coverage
  determines which workflows are accessible through MCP. The local fixture is not that server.

### Vendor checks on 2026-11-29

GitHub's official hosted MCP completed initialization/catalog discovery and a file create/read-back
through this part, restricted to a private disposable repository. Stripe's official hosted MCP
completed initialization/catalog discovery and a synthetic customer create/read-back in a newly
provisioned isolated sandbox. A sandbox PaymentIntent was created through Stripe REST and retrieved
through MCP. Stripe's MCP did not advertise PaymentIntent creation in this account; do not infer it
from REST availability. Current Stripe tools use `stripe_api_search/details/read/write`, rather than
the older per-resource tool names. `examples/stripe.json` restricts writes to customer creation.

The temporary sandbox key worked but Stripe warned that restricted keys stop working with MCP on
2027-01-11; use an agent API key or OAuth for durable setups. No production transaction was made.

## Additional official MCP presets

`uv run python -m mcp_remote.setup --list` lists endpoints, authentication requirements and source links.
The registry includes Linear (also its read-only endpoint), Notion, Atlassian Jira/Confluence, HubSpot,
Slack and Salesforce sandbox SObjects. These presets require customer test accounts and authorization;
they have not been verified against those accounts. Slack requires an approved internal/Marketplace
app; HubSpot needs an MCP auth app with PKCE; Salesforce requires server activation and an External
Client App, and Hosted MCP entitlement/billing differs from free Developer Edition access.

Inspect and generate a config, enabling only the tools you choose:

```bash
uv run python -m mcp_remote.setup --preset linear --token-file /private/linear-test-token
uv run python -m mcp_remote.setup --preset microsoft-learn --read microsoft_docs_search --output learn.json
```

No OAuth consent screen or token refresh is implemented by this package. Supply an access token from
the vendor's authorized setup flow; a normal REST integration token may not work for its MCP service.
The setup command refuses to overwrite an existing output. Example generated files contain credential
paths only. Inspect schemas and add argument constraints before enabling account-specific writes.

Account-free presets: `microsoft-learn`, `deepwiki`, and local `shopify-dev` (pinned official npm
package 1.19.1). The `mcp-public-docs` benchmark exercises all three. Shopify developer tools are for
documentation/schema guidance; they do not implement a merchant's order/inventory integration.
Intuit Developer MCP similarly helps onboarding and does not implement accounting workflows.

For another trusted local MCP, configure `command: ["executable", "arg"]` instead of a URL, plus
optional `environment_files: {"VENDOR_API_KEY": "/private/token"}`. Only basic process environment and
explicit credential variables are passed to that child. Its entire process group is stopped on close.
Do not use arbitrary commands from an untrusted world or run this package as a shared hosted executor.
