import json

import httpx
import pytest

from mcp_remote.transport import LIMIT, McpFailure, Transport


def transport(handler):
    return Transport("https://mcp.example/mcp", "secret-token", httpx.Client(transport=httpx.MockTransport(handler)))


def reply(request, result, **kw):
    return httpx.Response(200, json={"jsonrpc": "2.0", "id": json.loads(request.content)["id"], "result": result}, **kw)


def test_handshake_pagination_and_call():
    calls = []
    def handler(request):
        message = json.loads(request.content)
        calls.append(message)
        assert request.headers["authorization"] == "Bearer secret-token"
        if message["method"] == "initialize":
            return reply(request, {"protocolVersion": "2025-06-18"}, headers={"Mcp-Session-Id": "session"})
        assert request.headers["mcp-session-id"] == "session"
        assert request.headers["mcp-protocol-version"] == "2025-06-18"
        if message["method"] == "notifications/initialized":
            assert "id" not in message
            return httpx.Response(202)
        if message["method"] == "tools/list":
            if message["params"] == {}:
                return reply(request, {"tools": [{"name": "get", "inputSchema": {}}], "nextCursor": "two"})
            return reply(request, {"tools": [{"name": "put", "inputSchema": {}}]})
        return reply(request, {"isError": True, "content": [{"type": "text", "text": "business error"}]})
    with_client = transport(handler)
    with_client.initialize()
    assert set(with_client.tools()) == {"get", "put"}
    assert with_client.rpc("tools/call", {"name": "put"})["isError"]
    with_client.close()
    assert len(calls) == 5


def test_sse_matches_id_and_ignores_notifications():
    def handler(request):
        ident = json.loads(request.content)["id"]
        data = 'data: {"jsonrpc":"2.0","method":"notifications/progress"}\r\n\r\n'
        data += 'data: ' + json.dumps({"jsonrpc": "2.0", "id": ident, "result": {"ok": True}}) + '\r\n\r\n'
        return httpx.Response(200, text=data, headers={"Content-Type": "text/event-stream"})
    client = transport(handler)
    assert client.rpc("tools/call") == {"ok": True}
    client.close()


@pytest.mark.parametrize("status", [301, 401, 429, 500])
def test_failure_redacts_body_and_never_retries(status):
    requests = []
    def handler(request):
        requests.append(request)
        return httpx.Response(status, text="secret-token private vendor message", headers={"Location": "https://other.example"})
    client = transport(handler)
    with pytest.raises(McpFailure) as error:
        client.rpc("tools/call")
    assert "secret-token" not in str(error.value)
    assert len(requests) == 1
    client.close()


def test_response_bound():
    client = transport(lambda request: httpx.Response(200, content=b"x" * (LIMIT + 1)))
    with pytest.raises(McpFailure, match="size"):
        client.rpc("tools/list")
    client.close()


def test_repeated_cursor_rejected():
    client = transport(lambda request: reply(request, {"tools": [], "nextCursor": "same"}))
    with pytest.raises(McpFailure, match="cursor"):
        client.tools()
    client.close()
