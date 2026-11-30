"""A small MCP server over stdio, for the assistant's tests: one JSON message per line.

Tools: `echo` (gives back its arguments), `env` (the names of the variables it got, the length
of each value, and HOME), `ping_first` (pings the client and waits for the answer first), `spawn`
(starts a child that sleeps, and gives its pid), `crash` (says a secret on stderr and exits),
`long` (a line over 5 MB), `fail` (a result with isError), `hang` (never answers), `cwd` (its
working folder and what is in it), `leak` (an error that names the secret) and `chatty` (answers,
then writes a lot before it reads again).
"""

import json
import os
import subprocess
import sys
import time

# What to do after the next answer is sent.
LATER = []
NAMES = ["echo", "env", "ping_first", "spawn", "crash", "long", "fail", "hang", "cwd", "leak",
         "chatty"]


class Leak(Exception):
    pass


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


def flood():
    sys.stdout.write(("not a message, " * 10 + "\n") * 3000)
    sys.stdout.flush()


def tool(name, args):
    if name == "echo":
        return text(json.dumps(args, sort_keys=True))
    if name == "env":
        lengths = {k: len(v) for k, v in os.environ.items()}
        return text(json.dumps({"names": sorted(os.environ), "lengths": lengths,
                                "home": os.environ.get("HOME")}))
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
    if name == "cwd":
        return text(json.dumps({"cwd": os.getcwd(), "files": os.listdir(".")}))
    if name == "leak":
        raise Leak("bad key " + os.environ.get("SECRET_X", ""))
    if name == "chatty":
        LATER.append(flood)
        return text("chatty")
    return None


def answer(message):
    method = message.get("method")
    if method == "initialize":
        return {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                "serverInfo": {"name": "fixture", "version": "1"}}
    if method == "tools/list":
        return {"tools": [{"name": n, "description": "The " + n + " tool.",
                           "inputSchema": {"type": "object"}} for n in NAMES]}
    if method == "tools/call":
        params = message["params"]
        return tool(params["name"], params.get("arguments", {}))
    return None


def error(mid, code, why):
    send({"jsonrpc": "2.0", "id": mid, "error": {"code": code, "message": why}})


def start_slowly():
    """With SLOW_START (seconds), first fetches in three parts, as a cold `npx -y` would."""
    slow = float(os.environ.get("SLOW_START", "0"))
    for part in range(3 if slow else 0):
        sys.stderr.write("fetching part %d of 3\n" % (part + 1))
        sys.stderr.flush()
        time.sleep(slow / 3)


def main():
    start_slowly()
    print("a log line that is not a message")
    sys.stdout.flush()
    while True:
        message = read()
        if "id" not in message or "method" not in message:
            continue
        try:
            result = answer(message)
        except Leak as e:
            error(message["id"], -32000, str(e))
            continue
        if result is None:
            error(message["id"], -32601, "unknown")
        else:
            send({"jsonrpc": "2.0", "id": message["id"], "result": result})
        while LATER:
            LATER.pop()()


main()
