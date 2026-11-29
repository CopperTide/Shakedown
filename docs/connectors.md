# Connecting enterprise APIs

In a world's **Connectors** section, browse a product or add a custom connector. Enter an MCP
endpoint or OpenAPI JSON URL, choose an existing custom key by name, or expand **Save a new access
token**. **Connect and inspect** contacts that endpoint and lists its advertised operations. Search
and expand an operation to inspect its schema. **Add connector** / **Update connector**, then save
the world, retain the endpoint and credential reference. The token itself is encrypted in the
existing caller-scoped key store, never in the world. Manage or rotate that custom key under Models.

Discovery results are an observation in the current editor, not a permanent connection-health badge.
Changing the endpoint or credential hides the old result. Saving a credential succeeds independently
of discovery: if discovery fails, the UI keeps the saved key name so it can be corrected or removed.
Closing the editor without saving the world does not delete a newly saved credential.

## Product setup

- **NetSuite:** enter the account ID (including a sandbox suffix such as `_SB1`) and use the metadata
  endpoint helper. It selects customer and sales-order records to limit the schema size. Supply an
  account-issued OAuth 2.0 bearer access token. REST Web Services and appropriate record permissions
  must be enabled. The request uses `Accept: application/swagger+json` as documented by
  [Oracle](https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_1545126526.html).
- **Oracle Fusion:** supply your environment's OpenAPI JSON schema endpoint and its bearer token,
  or inspect an exported schema locally. API products and operations depend on that environment.
- **SAP S/4HANA:** supply an enabled API's OpenAPI JSON endpoint or an MCP endpoint with its bearer
  token. OData XML metadata is not accepted as OpenAPI; an OpenAPI export can be inspected locally.
- **Zip:** the catalog links to its [authenticated API documentation access instructions](https://docs.ziphq.com/hc/en-us/articles/49398321531675-How-to-Access-API-Documentation).
  Zip does not publish a public OpenAPI specification. Obtain the account's endpoint and auth
  requirements there; generic discovery works only if it exposes a compatible endpoint. We do not
  guess a Zip endpoint or claim a native adapter.

Native adapter catalog entries remain marked planned. Connection and schema discovery do not prove
permission to execute each advertised operation. OpenAPI can describe operations the connected role
cannot use. No business operation is invoked during discovery.

## Automation interface

`POST /api/connectors/discover` (operation `connectors.discover`, exposed to the control MCP too):

```json
{"url":"https://example.test/openapi.json","protocol":"openapi","key":"erp-sandbox"}
```

`protocol` is `openapi` or `mcp`; `key` can be omitted for an unauthenticated endpoint. It must name a
custom key owned by the caller. Shared keys and model-provider keys are refused. This operation
requires Edit access because it can send a credential to an explicitly chosen endpoint. The response
has `checked_at`, `operations` (name, description, schema), `schema_context` (shared OpenAPI definitions
and security requirements), and `scope`. Raw credentials are not accepted by this endpoint.

The HTTP client uses the hosting layer's network policy, including public-only DNS resolution in
hosted environments. Redirects are refused. Responses are limited to 2 MB; MCP discovery follows at
most 50 pages, with a total 2 MB catalog and a 30-second discovery deadline. Remote error bodies are
not echoed. The MCP client supports the 2025-11-25, 2025-06-18 and 2025-03-26 Streamable HTTP
handshake protocols, JSON/SSE responses and pagination; it does not launch stdio servers or support
legacy standalone SSE endpoints or the newer stateless protocol. See the pinned
[MCP transport specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports).

## Execution and verification boundary

This implements catalog discovery and token-based connection inspection. Browser OAuth consent,
automatic refresh, API-key headers, basic authentication, YAML fetching, runtime adapter generation,
and production workflow execution are not implemented by this change. Environment-variable
credentials remain runtime configuration; this discovery endpoint uses stored keys only.

An automation/deployment controller can call this operation to inspect schemas. The current experiment
deploy path still runs its installed world package; it does not automatically bind these declarations
into executable tools or validate customer field mappings. That requires a runtime adapter and
workflow-specific deployment checks. A successful discovery must never be treated as deployment readiness.

Verified with scripted HTTP endpoints: encrypted-token authentication, caller ownership restrictions,
OpenAPI extraction, MCP handshake/session headers, JSON/SSE parsing, pagination, HTTP failure redaction,
redirect refusal and response limits. UI tests exercise saving a credential separately, explicit discovery,
errors, stale-result hiding and NetSuite account IDs. Vendor production/sandbox accounts were not used.

## Executable local MCP package

The separate [`mcp-remote`](../integrations/mcp-remote/README.md) runtime executes configured remote MCP
tools through the world tool path, with GitHub/Stripe endpoint presets and explicit read/write
allowlists. Its `mcp-payments` example uses the official local Stripe mock. Add the package as a world
part; saving a Connectors UI declaration does not bind it automatically. The package uses local
credential references, not the discovery vault, and declares no external state restore support.
