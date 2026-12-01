# Public documentation MCP example

Three account-free official services through `mcp-remote`: Microsoft Learn, DeepWiki public repository
wiki reads, and the pinned Shopify developer MCP (`npx -y @shopify/dev-mcp@1.19.1`). Node/npm and network
access are required; the first Shopify launch installs its pinned package into npm's cache.

Task `integration-research` exercises one read from each. Named checks verify returned content, not
answer quality. None of these connectors grants access to merchant stores, private repositories or
Microsoft tenants. No vendor feedback or messaging tools are enabled. Remote state is not restorable.
