# MCP payment contract example

A task using the `mcp-remote` integration against Stripe's official stateless `stripe-mock`, through
our small loopback MCP fixture. Follow [the setup instructions](../../integrations/mcp-remote/README.md).

The task asks an agent to discover the tools, list customer fixtures and create a 1250-cent USD
PaymentIntent fixture. It can also be driven through an external run without a model. Responses are
recorded through normal Shakedown tool calls. No real payment happens; writes do not persist, and the
world does not claim restore or payment-business-rule coverage. Its named check verifies only the last payment fixture's type, amount, currency and test-mode flag.
