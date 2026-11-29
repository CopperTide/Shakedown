"""No-model-required payment API contract exercise through external MCP."""
from shakedown_part import Benchmark, serve_benchmark


class Payments(Benchmark):
    def describe(self):
        return {"name": "mcp-payments", "version": "0.1.0", "protocol": 1,
                "world": [{"part": "payments", "integration": "mcp-remote", "config": {"servers": {
                    "stripe_mock": {"url": "http://127.0.0.1:12113/mcp", "read_tools": ["list_customers"],
                                    "write_tools": ["create_customer", "create_payment_intent"]}}}}],
                "tasks": [{"id": "payment-contract", "reason": "Exercise Stripe API contracts through MCP",
                           "ticket": "Discover tools, list customer fixtures, then create a USD payment intent for 1250 cents. Report that the result is a stateless fixture, not a processed payment."}],
                "instructions": "Use mcp_list to inspect tool schemas, then mcp_read or mcp_write. The server is stripe_mock. This uses official stripe-mock fixtures: writes do not persist, payment lifecycle behavior is not simulated, and nothing moves money. Do not claim a payment succeeded. External MCP state cannot be forked or restored.",
                "tools": []}


if __name__ == "__main__":
    serve_benchmark(Payments())
