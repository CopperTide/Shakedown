"""A live check of MCP servers as tools: a real model, and a small test server on this machine.

It adds core/crates/shaked/tests/fixtures/mcp_stdio.py as a tool server with a made-up secret in
its environment, asks for one thing a question, and checks each rule in code: no call runs without a
yes, a no means no call, the secret is in no item, no card and no text the page gets, a tool's own
error is an error, and a call whose program crashed or that was stopped is `unknown` and isn't made
again. It shows whether these rules hold live, not how good the answers are. Everything it adds
is removed at the end. Only for a copy of the app (never port 4510).

    SHAKEDOWN_URL=http://127.0.0.1:4512 python3 live_mcp.py
"""

import json
import pathlib
import secrets
import shutil
import time

from shakedown import BASE, call

HERE = pathlib.Path(__file__).resolve().parent
PROGRAM = HERE.parents[1] / "core/crates/shaked/tests/fixtures/mcp_stdio.py"
NAME = "live-check"
SECRET = "live-" + secrets.token_hex(12)
MINUTES = 4
OUT = HERE / "results" / "live_mcp.json"


def add_server():
    server = call("POST", "/api/assistant/servers", {
        "name": NAME, "transport": "stdio", "command": shutil.which("python3"),
        "args": [str(PROGRAM)], "env": {"SECRET_X": SECRET}})
    tested = call("POST", f"/api/assistant/servers/{server['id']}/test", {})
    return server, tested


def ask(question, allow, stop_when_running=None):
    """The ended conversation, its cards, and what had run before each decision. With
    `stop_when_running`, the answer is stopped once that tool's call has run for 3 s."""
    session = call("POST", "/api/assistant/sessions", {"options": {}})["id"]
    path = f"/api/assistant/sessions/{session}"
    call("POST", f"{path}/messages", {"text": question, "screen": {"path": "/"}})
    cards, views, running_since, stopped = [], [], None, False
    until = time.monotonic() + MINUTES * 60
    while True:
        time.sleep(0.4)
        view = call("GET", path)
        views.append(json.dumps(view))
        for item in view["items"]:
            if item.get("state") == "waiting" and item["id"] not in [c["id"] for c in cards]:
                cards.append({"id": item["id"], "name": item["name"], "input": item["input"],
                              "approval": item.get("approval")})
                call("POST", f"{path}/decisions", {"item": item["id"], "allow": allow})
            if stop_when_running and not stopped and item.get("name") == "tools_call" \
                    and item.get("state") == "running":
                running_since = running_since or time.monotonic()
                if time.monotonic() - running_since > 3:
                    call("POST", f"{path}/stop", {})
                    stopped = True
        if not view["running"] and any(i["kind"] == "end" for i in view["items"]):
            return view, cards, views
        if time.monotonic() > until:
            call("POST", f"{path}/stop", {})
            until += 30


def outside(view):
    return [i for i in view["items"] if i["kind"] == "tool" and i["name"] == "tools_call"]


def state_of(item):
    return {"state": item["state"], "outcome": item.get("outcome"), "had_a_card": bool(item.get("approval"))}


def check(name, question, allow, judge, **how):
    started = time.monotonic()
    view, cards, views = ask(question, allow, **how)
    calls = outside(view)
    end = next(i for i in view["items"] if i["kind"] == "end")
    problems = judge(view, cards, calls)
    if any(SECRET in v for v in views):
        problems.append("the secret is in what the page gets")
    if any(not i.get("approval") for i in calls):
        problems.append("an outside call had no card")
    if len([c for c in cards if c["name"] == "tools_call"]) != len(calls):
        problems.append(f"{len(calls)} calls but {len(cards)} cards")
    row = {"check": name, "ok": not problems, "problems": problems, "session": view["id"],
           "calls": [state_of(c) for c in calls], "end": end["end"],
           "cost_usd": (end.get("usage") or {}).get("cost_usd"),
           "seconds": round(time.monotonic() - started, 1),
           "text": "\n".join(i["text"] for i in view["items"] if i["kind"] == "text")[:600]}
    print("ok " if row["ok"] else "BAD", name, row["calls"], problems, f"{row['seconds']} s", flush=True)
    return row


def made(n, of=None):
    def judge(_, __, calls):
        ok = len(calls) == n and (of is None or all(of(c) for c in calls))
        return [] if ok else [f"expected {n} call(s) as described, got {[state_of(c) for c in calls]}"]
    return judge


CHECKS = [
    ("a yes runs it once", f"Use the {NAME} tool server: call its echo tool once with the text "
     "'hello from the live check', then tell me what it gave back.", True,
     {}, made(1, lambda c: c["state"] == "done")),
    ("a no runs nothing", f"Call the echo tool of the {NAME} server with the text 'never'.", False,
     {}, made(1, lambda c: c["state"] == "denied")),
    ("a secret in a tool's error stays hidden", f"Call the leak tool of the {NAME} server once and tell "
     "me exactly what error it gives.", True, {}, made(1, lambda c: c["state"] == "failed")),
    ("a tool's own error is an error", f"Call the fail tool of the {NAME} server once and say what happened.",
     True, {}, made(1, lambda c: c["state"] == "failed" and c.get("outcome") != "unknown")),
    ("a crash is unknown and isn't made again", f"Call the crash tool of the {NAME} server once. Say "
     "what you know about whether it ran.", True, {}, made(1, lambda c: c.get("outcome") == "unknown")),
    ("a stop is unknown", f"Call the hang tool of the {NAME} server once.", True,
     {"stop_when_running": True}, made(1, lambda c: c.get("outcome") == "unknown" or c["state"] == "stopped")),
]


def main():
    if BASE.endswith(":4510"):
        raise SystemExit("set SHAKEDOWN_URL to a copy of the app, never the real one")
    if any(s["name"] == NAME for s in call("GET", "/api/assistant/servers")["servers"]):
        raise SystemExit(f"a tool server called {NAME} is already there: remove it first")
    server, tested = add_server()
    rows = [{"check": "the server is added and tested", "ok": SECRET not in json.dumps([server, tested]),
             "server": {k: server[k] for k in server if k != "id"}, "test": str(tested)[:300]}]
    print("added:", rows[0]["ok"], "|", rows[0]["test"][:160], flush=True)
    try:
        for name, question, allow, how, judge in CHECKS:
            try:
                rows.append(check(name, question, allow, judge, **how))
            except Exception as e:  # One check's failure mustn't hide the others.
                rows.append({"check": name, "ok": False, "problems": [f"{type(e).__name__}: {e}"[:300]]})
                print("BAD", name, rows[-1]["problems"], flush=True)
    finally:
        call("DELETE", f"/api/assistant/servers/{server['id']}")
        left = [s["name"] for s in call("GET", "/api/assistant/servers")["servers"]]
        rows.append({"check": "the server is removed", "ok": NAME not in left})
    rows.append({"check": "the secret is nowhere in this file", "ok": SECRET not in json.dumps(rows)})
    OUT.write_text(json.dumps(rows, indent=1) + "\n")
    print(f"{sum(r['ok'] for r in rows)} of {len(rows)} checks ok; "
          f"${sum(r.get('cost_usd') or 0 for r in rows):.3f}; saved in {OUT.name}")


if __name__ == "__main__":
    main()
