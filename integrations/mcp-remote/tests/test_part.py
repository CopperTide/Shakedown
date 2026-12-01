import pytest
from shakedown_part import PartError

from mcp_remote.part import RemoteMcp
from mcp_remote.transport import McpFailure


class Fake:
    def __init__(self, *_):
        self.calls = []
        self.closed = False
        self.fail = False
    def initialize(self): pass
    def close(self): self.closed = True
    def tools(self):
        return {name: {"name": name, "inputSchema": {"type": "object", "required": ["value"],
                "properties": {"value": {"type": "integer"}}}} for name in ("read", "write")}
    def rpc(self, method, params):
        self.calls.append(params)
        if self.fail:
            raise McpFailure("Outcome unknown")
        return {"content": [], "structuredContent": {"value": params["arguments"]["value"]}}


@pytest.fixture
def part():
    part = RemoteMcp(Fake)
    part.start("one", {"servers": {"test": {"url": "https://example.com/mcp", "read_tools": ["read"],
               "write_tools": ["write"]}}}, 0, 0)
    yield part
    part.stop("one")


def call(part, bridge, name="read", arguments=None):
    return part.call_tool("one", bridge, {"server": "test", "tool": name,
                          "arguments": {"value": 2} if arguments is None else arguments}, 0)


def test_separate_effects_and_schema_validation(part):
    assert call(part, "mcp_read")["result"]["structuredContent"] == {"value": 2}
    assert call(part, "mcp_read", "write")["writes"] == []
    assert "error" in call(part, "mcp_read", "write")
    assert "error" in call(part, "mcp_write", "write", {"value": "bad"})
    assert call(part, "mcp_write", "write")["writes"] == ["remote/test"]
    assert len(part.instances["one"]["test"].transport.calls) == 2


def test_uncertain_write_still_records_effect_without_retry(part):
    remote = part.instances["one"]["test"].transport
    remote.fail = True
    assert call(part, "mcp_write", "write")["writes"] == ["remote/test"]
    assert len(remote.calls) == 1
    assert part.inspect({"instance": "one"}, [])["docs"]["remote/test"]["last_observation"]["outcome"] == "unknown"


def test_no_false_restore_claim(part):
    assert part.describe()["restore"] == {"exact": "none", "approximate": False}
    with pytest.raises(PartError): part.save("one", "save", "/tmp/unused")
    with pytest.raises(PartError): part.start("two", {}, 0, 0, {"save": "save", "mode": "exact"})


@pytest.mark.parametrize("entry", [
    {"url": "http://public.example/mcp"}, {"url": "https://user:secret@example.com/mcp"},
    {"url": "https://example.com/mcp?token=secret"}, {"url": "https://example.com", "token": "secret"},
    {"preset": "missing"}, {"preset": "github", "read_tools": ["write"], "write_tools": ["write"]},
    {"preset": "github", "read_tools": ["missing"]},
])
def test_invalid_config(entry):
    with pytest.raises(PartError): RemoteMcp(Fake).start("one", {"servers": {"test": entry}}, 0, 0)


def test_failed_start_closes_other_servers():
    created = []
    def factory(*args):
        client = Fake(*args)
        created.append(client)
        return client
    with pytest.raises(PartError):
        RemoteMcp(factory).start("one", {"servers": {
            "a": {"preset": "github"}, "b": {"preset": "github", "read_tools": ["missing"]}}}, 0, 0)
    assert all(client.closed for client in created)


def test_argument_constraints_prevent_out_of_scope_calls(part):
    server = part.instances["one"]["test"]
    server.constraints = {"write": {"properties": {"value": {"const": 2}}}}
    assert "error" in call(part, "mcp_write", "write", {"value": 3})
    assert server.transport.calls == []
    assert "error" not in call(part, "mcp_write", "write", {"value": 2})
