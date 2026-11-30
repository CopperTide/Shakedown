"""A small MCP server over stdio, for the assistant's tests: one JSON message per line.

Tools: `echo` (gives back its arguments), `env` (the names of the variables it got, and HOME),
`ping_first` (pings the client and waits for the answer first), `spawn` (starts a child that
sleeps, and gives its pid), `crash` (says a secret on stderr and exits), `long` (a line over 5 MB),
`fail` (a result with isError) and `hang` (never answers).
"""

import json
import os
import subprocess
import sys
import time


def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()


def read():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    return json.loads(line)


def text(t):
    return {"content": [{"type": "text", "text": t}]}


def tool(name, args):
    if name == "echo":
        return text(json.dumps(args, sort_keys=True))
    if name == "env":
        return text(json.dumps({"names": sorted(os.environ), "home": os.environ.get("HOME")}))
    if name == "ping_first":
        send({"jsonrpc": "2.0", "id": "srv-1", "method": "ping"})
        answer = read()
        return text("pong seen" if answer.get("id") == "srv-1" else "no pong")
    if name == "spawn":
        child = subprocess.Popen(["sleep", "300"])
        return text(str(child.pid))
    if name == "crash":
        sys.stderr.write("failed with " + os.environ.get("SECRET_X", "") + "\n")
        sys.stderr.flush()
        sys.exit(3)
    if name == "long":
        sys.stdout.write("x" * (5 * 1024 * 1024 + 10))
        sys.stdout.flush()
        return text("never")
    if name == "fail":
        return {"content": [{"type": "text", "text": "no such issue"}], "isError": True}
    if name == "hang":
        time.sleep(300)
    return None


def answer(message):
    method, mid = message.get("method"), message.get("id")
    if method == "initialize":
        return {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                "serverInfo": {"name": "fixture", "version": "1"}}
    if method == "tools/list":
        names = ["echo", "env", "ping_first", "spawn", "crash", "long", "fail", "hang"]
        return {"tools": [{"name": n, "description": "The " + n + " tool.",
                           "inputSchema": {"type": "object"}} for n in names]}
    if method == "tools/call":
        params = message["params"]
        return tool(params["name"], params.get("arguments", {}))
    return None


def main():
    print("a log line that is not a message")
    sys.stdout.flush()
    while True:
        message = read()
        if "id" not in message or "method" not in message:
            continue
        result = answer(message)
        if result is None:
            send({"jsonrpc": "2.0", "id": message["id"],
                  "error": {"code": -32601, "message": "unknown"}})
        else:
            send({"jsonrpc": "2.0", "id": message["id"], "result": result})


main()
