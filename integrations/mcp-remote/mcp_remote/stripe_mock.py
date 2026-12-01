"""Loopback-only MCP adapter for Stripe's stateless stripe-mock HTTP server.

This is a contract-test fixture, not the official Stripe MCP or a payment simulator.
"""
import argparse
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import httpx
import jsonschema

from .transport import VERSIONS


def entry(name, description, method, path, properties, required=()):
    return {"name": name, "description": description,
            "inputSchema": {"type": "object", "properties": properties,
                            "required": list(required), "additionalProperties": False},
            "annotations": {"readOnlyHint": method == "GET"}, "method": method, "path": path}


TOOLS = [entry("list_customers", "List customer fixtures (stateless mock).", "GET", "/v1/customers", {}),
         entry("create_customer", "Validate customer creation against stripe-mock; does not persist.",
               "POST", "/v1/customers", {"name": {"type": "string"}, "email": {"type": "string"}}),
         entry("create_payment_intent", "Validate a payment intent; no payment occurs and no state persists.",
               "POST", "/v1/payment_intents", {"amount": {"type": "integer", "minimum": 1},
               "currency": {"type": "string", "pattern": "^[a-z]{3}$"}}, ("amount", "currency"))]


def call_tool(api_url, params):
    tool = next((t for t in TOOLS if t["name"] == params.get("name")), None)
    if tool is None:
        return {"isError": True, "content": [{"type": "text", "text": "Unknown fixture tool"}]}
    try:
        arguments = params.get("arguments", {})
        jsonschema.validate(arguments, tool["inputSchema"])
        with httpx.Client(timeout=10, trust_env=False, follow_redirects=False) as client:
            response = client.request(tool["method"], api_url + tool["path"], data=arguments,
                                      headers={"Authorization": "Bearer sk_test_123"})
        response.raise_for_status()
        value = response.json()
        return {"content": [{"type": "text", "text": json.dumps(value)}], "structuredContent": value}
    except (httpx.HTTPError, ValueError, jsonschema.ValidationError):
        return {"isError": True, "content": [{"type": "text", "text": "Stripe mock request failed validation or transport"}]}


def dispatch(api_url, message):
    method = message.get("method")
    if method == "initialize":
        return {"protocolVersion": VERSIONS[0], "capabilities": {"tools": {}},
                "serverInfo": {"name": "stripe-mock-contract-fixture", "version": "0.1.0"}}
    if method == "tools/list":
        return {"tools": [{k: v for k, v in t.items() if k not in ("method", "path")} for t in TOOLS]}
    if method == "tools/call":
        return call_tool(api_url, message.get("params", {}))
    raise ValueError("Unsupported method")


def handler(api_url):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            try:
                size = int(self.headers.get("Content-Length", "0"))
                if self.path != "/mcp" or not 0 < size <= 65536:
                    self.send_error(400)
                    return
                message = json.loads(self.rfile.read(size))
                if "id" not in message:
                    self.send_response(202)
                    self.end_headers()
                    return
                result = dispatch(api_url, message)
                body = json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": result}).encode()
            except (ValueError, TypeError, AttributeError):
                self.send_error(400)
                return
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
    return Handler


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=12113)
    parser.add_argument("--stripe-port", type=int, default=12111)
    args = parser.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), handler(f"http://127.0.0.1:{args.stripe_port}"))
    try:
        server.serve_forever()
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
