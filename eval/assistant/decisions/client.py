"""OpenRouter over HTTP, for every stage that pays: the exact bytes sent and their hash, the
retry rule, the cost limit and the pinned model. Standard library only. Never prints the key.

Retry rule: a call is sent again only when nothing was answered: no connection, a timeout, a
rate limit or an overloaded host (429, 500, 502, 503, 504), or a 200 without answers and
without usage. A refusal, a 4xx or a partial answer is an answer and is kept as it is. Before
each try, the limit must allow its estimate; after it, the try is charged its reported cost, or
the estimate when none came back, since a call that timed out may still have been billed.
"""

import json
import os
import socket
import time
import urllib.error
import urllib.request

from common import RESULTS, read_json, sha, write_json

DECISIONS_URL = "https://openrouter.ai/api/alpha/decisions"
CHAT_URL = "https://openrouter.ai/api/v1/chat/completions"
RETRY_STATUS = {429, 500, 502, 503, 504}
BACKOFF = (2, 8, 30)
TIMEOUT = 180
PINS = RESULTS / "pins.json"
REQUESTS = RESULTS / "requests"


class Stop(Exception):
    """The stage must stop: the cost limit, a changed model, a missing key."""


def body_bytes(body):
    """The exact bytes sent. Key order is kept: it is the order the model reads options in."""
    return json.dumps(body, ensure_ascii=False, separators=(",", ":")).encode()


def check_model(slug):
    if slug.endswith(":free"):
        raise Stop(f"{slug}: free hosts may keep the data; use the paid model")


def provider_prefs(extra=None):
    """Never a host that may keep or train on what we send."""
    return {"data_collection": "deny", **(extra or {})}


def key():
    found = os.environ.get("OPENROUTER_API_KEY")
    if not found:
        raise Stop("OPENROUTER_API_KEY is not set")
    return found


def nothing_answered(status, payload, answered_field):
    if status is None or status in RETRY_STATUS:
        return True
    return status == 200 and not (payload or {}).get(answered_field) and not (payload or {}).get("usage")


def send_once(url, data):
    """(status, payload or None, error text or None, seconds)."""
    request = urllib.request.Request(url, data, {"authorization": f"Bearer {key()}",
                                                 "content-type": "application/json"})
    started = time.monotonic()
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT) as r:
            return r.status, json.load(r), None, time.monotonic() - started
    except urllib.error.HTTPError as e:
        text = e.read().decode(errors="replace")[:600]
        try:
            payload = json.loads(text)
        except ValueError:
            payload = None
        return e.code, payload, f"HTTP {e.code}: {text}", time.monotonic() - started
    except (urllib.error.URLError, socket.timeout, ConnectionError, TimeoutError) as e:
        return None, None, f"{type(e).__name__}: {e}", time.monotonic() - started


def send(url, body, budget, slug, estimate_usd, answered_field):
    """Sends `body` (retrying only when nothing was answered) and returns a record of the call:
    request hash, status, payload, error, tries, seconds of the last try, cost."""
    check_model(slug)
    data = body_bytes(body)
    request_sha = sha(data)
    save_request(request_sha, data)
    tries = 0
    while True:
        why_not = budget.allows(estimate_usd)
        if why_not:
            raise Stop(f"cost limit: {why_not}")
        tries += 1
        status, payload, error, seconds = send_once(url, data)
        reported = cost_of(payload)
        budget.charge(slug, reported if reported is not None else estimate_usd, request_sha,
                      reported is not None)
        if not nothing_answered(status, payload, answered_field) or tries > len(BACKOFF):
            break
        time.sleep(BACKOFF[tries - 1])
    return {"request_sha": request_sha, "status": status, "payload": payload, "error": error,
            "tries": tries, "seconds": seconds, "cost_usd": reported,
            "estimate_usd": estimate_usd}


def cost_of(payload):
    usage = (payload or {}).get("usage") or {}
    cost = usage.get("cost")
    return float(cost) if cost is not None else None


def cached_tokens(usage):
    details = (usage or {}).get("input_tokens_details") or (usage or {}).get("prompt_tokens_details") or {}
    return details.get("cached_tokens")


def save_request(request_sha, data):
    path = REQUESTS / f"{request_sha}.json"
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def pin(slug, reported):
    """The first dated model a slug answered with is pinned; a later answer from another model
    stops the stage, since results of two models must not be pooled."""
    if not reported:
        return
    pins = read_json(PINS) if PINS.exists() else {}
    if slug not in pins:
        pins[slug] = reported
        write_json(PINS, pins)
    elif pins[slug] != reported:
        raise Stop(f"{slug} now answers as {reported}, not {pins[slug]}: results would mix models. "
                   "Start a new results file, or pin the new model on purpose.")
