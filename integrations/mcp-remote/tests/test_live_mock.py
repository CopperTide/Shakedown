"""Opt-in: official stripe-mock + our loopback fixture must be running."""
import json
import os
from pathlib import Path

import pytest
from mcp_remote.part import RemoteMcp


@pytest.mark.live
@pytest.mark.skipif(os.environ.get("SHAKEDOWN_TEST_STRIPE_MOCK") != "1", reason="start Stripe mock fixture first")
def test_official_stripe_mock_through_part():
    part = RemoteMcp()
    config = json.loads((Path(__file__).resolve().parents[1] / "examples/stripe-mock.json").read_text())
    try:
        part.start("contract_test", config, 0, 0)
        catalog = part.call_tool("contract_test", "mcp_list", {"server": "stripe_mock"}, 0)
        assert len(catalog["result"]["tools"]) == 3
        result = part.call_tool("contract_test", "mcp_write", {"server": "stripe_mock",
            "tool": "create_payment_intent", "arguments": {"amount": 1250, "currency": "usd"}}, 0)
        assert "error" not in result
        payment = result["result"]["structuredContent"]
        assert payment["object"] == "payment_intent"
        assert payment["amount"] == 1250
        assert payment["livemode"] is False
        assert result["writes"] == ["remote/stripe_mock"]
    finally:
        part.stop("contract_test")
