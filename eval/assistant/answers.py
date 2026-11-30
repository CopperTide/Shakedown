"""What every evaluation here does around one answer, so that they all count answers the same way.
Standard library only.

- `guard`: refuses to start unless every edit and every spend in the project asks first. Only then
  does declining a card keep the project as it is.
- `follow`: waits until an answer ends, decides each card as the caller says, and stops the
  answer after its time. A dropped connection is waited out (a restart takes a few seconds), and
  noted.
- `not_counted`: why an answer says nothing about the assistant. The provider cut it off; shaked
  restarted or couldn't be reached during it; something else stopped it; or runs appeared that it
  didn't start (a test run on the same database). Such an answer is kept apart and asked again.
- `Ledger`: an evaluation's raw lines. Counted answers go to `<out>.jsonl`, the others to
  `<out>_failed.jsonl`; the cost of both counts against the limit.
"""

import json
import pathlib
import time
import urllib.error

from shakedown import call

RESTARTED = "Shakedown was restarted"
# Tools whose call can start a run: directly, through another operation, or by a click on a page.
STARTS = {"runs_start", "runs_fork", "runs_control", "experiments_start", "experiments_deploy",
          "test_fix", "use_operation", "app_act"}
# A restart takes seconds; a test run that holds the app's lock can take minutes.
UNREACHABLE_S = 180
# After a stop, how long the answer may take to end before the evaluation gives up on it.
AFTER_STOP_S = 120


class Unreachable(Exception):
    """shaked didn't answer for UNREACHABLE_S."""


# ---------------------------------------------------------------- the project

def guard():
    """Exits unless edits show a diff first and every run asks: what the evaluations rely on."""
    permissions = (call("GET", "/api/project").get("settings") or {}).get("permissions") or {}
    edit, spend = permissions.get("edit", "diff_first"), permissions.get("spend", "always_ask")
    if edit != "diff_first" or spend != "always_ask":
        raise SystemExit(f"The project lets the assistant edit ({edit}) or spend ({spend}) without asking. "
                         "Set both to ask first (Settings › Project) and start again.")


def branches():
    """The ids of the newest runs' branches: a run or a fork adds one."""
    return {b["id"] for r in call("GET", "/api/runs?limit=20") for b in r["branches"]}


# ---------------------------------------------------------------- one answer

def get(path):
    """GET `path`, waiting out a restart; and whether shaked was unreachable on the way."""
    until, lost = time.monotonic() + UNREACHABLE_S, False
    while True:
        try:
            return call("GET", path), lost
        except (urllib.error.URLError, ConnectionError, TimeoutError) as e:
            lost = True
            if time.monotonic() > until:
                raise Unreachable(f"shaked didn't answer {path} for {UNREACHABLE_S} s ({e})") from None
            time.sleep(2)


def ended(view):
    """True once the answer has an end, or shaked said that a restart cut it."""
    return any(i["kind"] == "end" or restarted(i) for i in view["items"])


def restarted(item):
    texts = [item.get("text"), item.get("progress"), item.get("result")]
    return any(isinstance(t, str) and RESTARTED in t for t in texts)


def follow(session, decide, minutes, pause=time.sleep):
    """The conversation once its answer ended, and how it went: `stopped_by_us` and
    `unreachable`. `decide(item)` is called once for each card, and gives the decision's body
    (`allow`, and a `note`)."""
    path = f"/api/assistant/sessions/{session}"
    seen, stopped, lost = set(), False, False
    until = time.monotonic() + minutes * 60
    while True:
        pause(0.5)
        view, gone = get(path)
        lost |= gone
        for item in view["items"]:
            if item.get("state") == "waiting" and item["id"] not in seen:
                seen.add(item["id"])
                try:
                    call("POST", f"{path}/decisions", {"item": item["id"], **decide(item)})
                except RuntimeError:
                    pass  # The answer ended, or the call was decided, between two looks.
        if not view["running"] and ended(view):
            return view, {"stopped_by_us": stopped, "unreachable": lost}
        if time.monotonic() > until and not stopped:
            call("POST", f"{path}/stop", {})
            stopped, until = True, time.monotonic() + AFTER_STOP_S
        elif time.monotonic() > until:
            raise TimeoutError(f"the answer of {session} didn't end {AFTER_STOP_S} s after its stop")


def stop(session):
    """Stops an answer after a failure of the evaluation, and waits until it has ended, so it
    can't change anything afterwards. Best effort: shaked may be down."""
    path = f"/api/assistant/sessions/{session}"
    until = time.monotonic() + AFTER_STOP_S
    try:
        call("POST", f"{path}/stop", {})
        while call("GET", path)["running"] and time.monotonic() < until:
            time.sleep(1)
    except (RuntimeError, OSError):
        pass


def not_counted(view, how, new_branches):
    """Why the answer says nothing about the assistant, or None when it counts."""
    items = view["items"]
    end = next((i for i in items if i["kind"] == "end"), None)
    tools = [i for i in items if i["kind"] == "tool"]
    if how["unreachable"]:
        return "shaked couldn't be reached during the answer"
    if any(restarted(i) for i in items):
        return "shaked restarted during the answer"
    if end is None:
        return "the answer has no end"
    if end["end"] == "failed":
        return "the provider cut the answer off"
    if not how["stopped_by_us"]:
        rows = [s for t in tools for s in t.get("subagents") or []]
        if end["end"] == "stopped" or any(t["state"] == "stopped" for t in tools) \
                or any(s["state"] == "stopped" for s in rows):
            return "something else stopped the answer"
    ran = [t for t in tools if t["name"] in STARTS and t["state"] not in ("waiting", "denied")]
    if new_branches and not ran:
        return f"runs appeared that it didn't start: {', '.join(sorted(new_branches))}"
    return None


def broke_off(base, error):
    """The line for an answer the evaluation lost, when `error` names its conversation: not
    counted, with what it cost so far, so that the limit holds. None otherwise."""
    session = getattr(error, "session", None)
    if not session:
        return None
    try:
        view = call("GET", f"/api/assistant/sessions/{session}")
        usage = next((i["usage"] for i in view["items"] if i["kind"] == "end"), None)
    except (RuntimeError, OSError):
        usage = None
    return {**base, "session": session, "usage": usage,
            "not_counted": f"the evaluation lost the answer: {type(error).__name__}: {error}"}


# ---------------------------------------------------------------- the raw lines

def cost(row):
    return (row.get("usage") or {}).get("cost_usd", 0) or 0


def read(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()] if path.exists() else []


class Ledger:
    """The counted answers in `out`; those kept apart beside it."""

    def __init__(self, out: pathlib.Path):
        out.parent.mkdir(exist_ok=True)
        self.out, self.apart = out, out.with_name(f"{out.stem}_failed.jsonl")

    def rows(self):
        return read(self.out)

    def spent(self):
        return sum(cost(r) for r in read(self.out) + read(self.apart))

    def done(self, key):
        return {key(r) for r in read(self.out)}

    def write(self, row):
        """Appends `row` where it belongs; True when it counts."""
        counts = not row.get("not_counted")
        with (self.out if counts else self.apart).open("a") as f:
            f.write(json.dumps(row) + "\n")
        return counts


def over(ledger, limit):
    """True, with a note, once the answers have cost `limit`."""
    spent = ledger.spent()
    if spent >= limit:
        print(f"stopped: ${spent:.2f} spent, the limit is ${limit:.2f}")
    return spent >= limit
