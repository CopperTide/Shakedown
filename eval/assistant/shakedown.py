"""A small client for a running shaked, shared by the scripts here. Standard library only."""

import json
import os
import time
import urllib.error
import urllib.request

BASE = os.environ.get("SHAKEDOWN_URL", "http://127.0.0.1:4510")
RUNNING = {"running", "queued"}


def call(method, path, body=None, timeout=120):
    data = None if body is None else json.dumps(body).encode()
    headers = {"content-type": "application/json"}
    request = urllib.request.Request(BASE + path, data, headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return json.load(response)
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"{method} {path}: {e.code} {e.read().decode()[:400]}") from None


def wait_for_branch(branch, minutes=20):
    """The branch with its events, once it has ended."""
    until = time.monotonic() + minutes * 60
    while time.monotonic() < until:
        got = call("GET", f"/api/branches/{branch}?lean=1")
        if got["status"] not in RUNNING:
            return got
        time.sleep(1)
    raise TimeoutError(f"branch {branch} still runs after {minutes} minutes")
