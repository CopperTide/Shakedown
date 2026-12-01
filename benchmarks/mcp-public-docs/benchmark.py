"""Public documentation through official remote and local MCP servers."""
from shakedown_part import Benchmark, serve_benchmark

SERVERS = {
    "microsoft_learn": {"preset": "microsoft-learn", "read_tools": ["microsoft_docs_search", "microsoft_docs_fetch"]},
    "deepwiki": {"preset": "deepwiki", "read_tools": ["read_wiki_structure", "read_wiki_contents"]},
    "shopify_dev": {"preset": "shopify-dev", "read_tools": ["learn_shopify_api", "search_docs_chunks"]},
}


class Documentation(Benchmark):
    def describe(self):
        return {"name": "mcp-public-docs", "version": "0.1.0", "protocol": 1,
                "world": [{"part": "docs", "integration": "mcp-remote", "config": {"servers": SERVERS}}],
                "tasks": [{"id": "integration-research", "reason": "Verify account-free MCP documentation access",
                           "ticket": "Read official Microsoft documentation about Business Central APIs; inspect stripe/stripe-mock wiki structure on DeepWiki; request Shopify Admin API guidance from Shopify developer MCP."}],
                "instructions": "Use mcp_list for each named server, then mcp_read. The servers are microsoft_learn, deepwiki and shopify_dev. No write tools are enabled. These are public documentation tools, not access to merchant stores, Microsoft tenants or private GitHub repositories. Do not send private data. The check verifies successful tool responses only, not the accuracy of a generated answer.",
                "tools": [], "scored": True}

    def score(self, task, docs):
        observations = docs.get("docs", {})
        checks = []
        for server in SERVERS:
            response = observations.get("remote/" + server, {}).get("last_observation", {}).get("response", {})
            checks.append({"name": server + " documentation read", "passed": bool(response.get("content")) and not response.get("isError", False),
                           "detail": "A configured public documentation tool returned content."})
        return {"checks": checks}


if __name__ == "__main__":
    serve_benchmark(Documentation())
