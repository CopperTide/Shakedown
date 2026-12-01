import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location("payments_benchmark", Path(__file__).resolve().parents[3] / "benchmarks/mcp-payments/benchmark.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def test_contract_score_requires_real_observation():
    benchmark = module.Payments()
    assert not benchmark.score("payment-contract", {})["checks"][0]["passed"]
    payment = {"object": "payment_intent", "amount": 1250, "currency": "usd", "livemode": False}
    docs = {"payments": {"remote/stripe_mock": {"last_observation": {
        "tool": "create_payment_intent", "response": {"structuredContent": payment}}}}}
    assert benchmark.score("payment-contract", docs)["checks"][0]["passed"]
    payment["livemode"] = True
    assert not benchmark.score("payment-contract", docs)["checks"][0]["passed"]


def test_public_docs_score_requires_each_server():
    path = Path(__file__).resolve().parents[3] / 'benchmarks/mcp-public-docs/benchmark.py'
    docspec = importlib.util.spec_from_file_location('docs_benchmark', path)
    docsmod = importlib.util.module_from_spec(docspec)
    docspec.loader.exec_module(docsmod)
    benchmark = docsmod.Documentation()
    assert not any(c['passed'] for c in benchmark.score('integration-research', {})['checks'])
    observations = {'remote/'+name: {'last_observation': {'response': {'content': [{'type':'text','text':'fixture'}]}}} for name in docsmod.SERVERS}
    assert all(c['passed'] for c in benchmark.score('integration-research', {'docs':observations})['checks'])
