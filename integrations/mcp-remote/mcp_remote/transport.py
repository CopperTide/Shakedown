"""Bounded Streamable HTTP JSON-RPC; never retry a possibly completed write."""
import itertools
import json
import time

import httpx

VERSIONS = ("2025-11-25", "2025-06-18", "2025-03-26")
LIMIT = 2 * 1024 * 1024


class McpFailure(Exception):
    """Sanitized transport/protocol error (never includes credentials or response bodies)."""


def decode(data):
    try:
        return json.loads(data)
    except (ValueError, UnicodeError):
        raise McpFailure("MCP returned invalid JSON") from None


def sse_answer(data, request_id):
    text = data.decode("utf-8", errors="replace").replace("\r\n", "\n")
    for frame in text.split("\n\n")[:-1]:
        payload = "\n".join(line[5:].lstrip(" ") for line in frame.splitlines() if line.startswith("data:"))
        if not payload:
            continue
        message = decode(payload)
        if isinstance(message, dict) and message.get("id") == request_id:
            return message
    return None


def result(message, request_id):
    if not isinstance(message, dict) or message.get("jsonrpc") != "2.0" or message.get("id") != request_id:
        raise McpFailure("MCP response ID or protocol mismatch")
    if "error" in message:
        raise McpFailure("MCP rejected the request; check permissions and arguments")
    if not isinstance(message.get("result"), dict):
        raise McpFailure("MCP response is missing an object result")
    return message["result"]


class Transport:
    def __init__(self, url, token=None, client=None):
        self.url = url
        self.client = client or httpx.Client(timeout=30, follow_redirects=False, trust_env=False)
        self.ids = itertools.count(1)
        self.headers = {"Accept": "application/json, text/event-stream"}
        if token:
            self.headers["Authorization"] = "Bearer " + token

    def close(self):
        self.client.close()

    def rpc(self, method, params=None, notification=False):
        request_id = None if notification else next(self.ids)
        body = {"jsonrpc": "2.0", "method": method, "params": params or {}}
        if request_id is not None:
            body["id"] = request_id
        try:
            with self.client.stream("POST", self.url, json=body, headers=self.headers) as response:
                if not 200 <= response.status_code < 300:
                    raise McpFailure(f"MCP HTTP {response.status_code}; request was not retried")
                if method == "initialize" and "mcp-session-id" in response.headers:
                    self.headers["Mcp-Session-Id"] = response.headers["mcp-session-id"]
                if notification:
                    return {}
                return result(self._answer(response, request_id), request_id)
        except httpx.HTTPError:
            raise McpFailure("MCP transport failed; outcome may be unknown; request was not retried") from None

    def _answer(self, response, request_id):
        data = bytearray()
        deadline = time.monotonic() + 30
        sse = response.headers.get("content-type", "").startswith("text/event-stream")
        for chunk in response.iter_bytes():
            data.extend(chunk)
            if len(data) > LIMIT or time.monotonic() > deadline:
                raise McpFailure("MCP response exceeded size or time limit")
            if sse:
                answer = sse_answer(data, request_id)
                if answer is not None:
                    return answer
        if sse:
            raise McpFailure("MCP stream ended without a matching response")
        return decode(data)

    def initialize(self):
        response = self.rpc("initialize", {"protocolVersion": VERSIONS[0], "capabilities": {},
                            "clientInfo": {"name": "shakedown-mcp-remote", "version": "0.1.0"}})
        version = response.get("protocolVersion")
        if version not in VERSIONS:
            raise McpFailure("MCP server negotiated an unsupported protocol version")
        self.headers["Mcp-Protocol-Version"] = version
        self.rpc("notifications/initialized", notification=True)

    def tools(self):
        tools, seen, params, size = {}, set(), {}, 0
        for _ in range(50):
            page = self.rpc("tools/list", params)
            size += len(json.dumps(page).encode())
            if size > LIMIT or not isinstance(page.get("tools"), list):
                raise McpFailure("Invalid or oversized MCP tool catalog")
            for tool in page["tools"]:
                if not isinstance(tool, dict) or not isinstance(tool.get("name"), str):
                    raise McpFailure("Invalid MCP tool name")
                if tool["name"] in tools or not isinstance(tool.get("inputSchema"), dict):
                    raise McpFailure("Duplicate MCP tool or invalid input schema")
                tools[tool["name"]] = tool
            cursor = page.get("nextCursor")
            if cursor is None:
                return tools
            if not isinstance(cursor, str) or not cursor or cursor in seen:
                raise McpFailure("Invalid or repeated MCP pagination cursor")
            seen.add(cursor)
            params = {"cursor": cursor}
        raise McpFailure("MCP catalog exceeded 50 pages")
