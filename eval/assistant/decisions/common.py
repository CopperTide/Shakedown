"""Shared by the decision-model experiment: paths, hashes, the spending ledger and the token
estimate. Standard library only.

Which file a script may read is a rule of the experiment: `data/labels.json` is read only by
`report.py` and the tests, never by a script that asks a model (decide.py, baselines.py,
cache_probe.py). `test_decisions.py` checks that by reading their source.
"""

import hashlib
import json
import os
import pathlib
import sys
import time

HERE = pathlib.Path(__file__).parent
ASSISTANT = HERE.parent
# EXPERIMENT=2 and 3 are the later ones (PLAN2.md, PLAN3.md). Each has files of its own, so the
# earlier ones' data and results stay as they are. All spend from one ledger.
EXPERIMENT = os.environ.get("EXPERIMENT", "1")
if EXPERIMENT not in ("1", "2", "3"):
    raise SystemExit(f"EXPERIMENT must be 1, 2 or 3, not {EXPERIMENT!r}")
OWN = "" if EXPERIMENT == "1" else EXPERIMENT
DATA = HERE / f"data{OWN}"
RESULTS = HERE / f"results{OWN}"
TRACES = DATA / "traces.json"  # what a model may see, with hashes
LABELS = DATA / "labels.json"  # the right steps: never read by a script that asks a model
AUDIT = DATA / "audit.json"  # what was left out of each trace and why; matches and why
RAW = DATA / "raw"  # the recorded events, for the leak test only
SPLIT = HERE / f"split{OWN}.json"
COMPARISON = {"1": "main", "2": "second", "3": "third"}[EXPERIMENT]
FROZEN = HERE / f"{COMPARISON}_comparison.json"  # the comparison, written before held-out runs
LEDGER = HERE / "results/ledger.jsonl"  # every paid call of every stage

# The whole experiment may spend at most this, across every stage and model (PLAN.md).
TOTAL_LIMIT_USD = 5.00

# The evaluation's own scripts (make_cases.py, make_long_cases.py, shakedown.py), after this
# folder, so that its report.py and any new file there never hide a module of ours.
sys.path.append(str(ASSISTANT))


def canonical(obj):
    """The bytes a hash is taken of: sorted keys, no spaces, UTF-8."""
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()


def sha(obj):
    data = obj if isinstance(obj, bytes) else canonical(obj)
    return hashlib.sha256(data).hexdigest()


def read_json(path):
    return json.loads(pathlib.Path(path).read_text())


def write_json(path, obj):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, indent=1, ensure_ascii=False) + "\n")


def read_jsonl(path):
    path = pathlib.Path(path)
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def append_jsonl(path, row):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a") as f:
        f.write(json.dumps(row, ensure_ascii=False) + "\n")


def tokens(text):
    """A rough token count: about 4 bytes a token for English and JSON. Only for estimates and
    for whether a trace fits a model; every reported number uses the provider's count."""
    if not isinstance(text, (str, bytes)):
        text = canonical(text)
    size = len(text.encode()) if isinstance(text, str) else len(text)
    return (size + 3) // 4


# ---------------------------------------------------------------- spending


def spent(ledger=LEDGER):
    """Dollars spent so far, all stages: the provider's reported cost, else the estimate."""
    return sum(r["usd"] for r in read_jsonl(ledger))


class Budget:
    """Stops a stage before a call would pass its own limit or the experiment's.

    A call is charged its estimate before it is sent and its reported cost after, so a call
    that fails without an answer still counts (it may have been billed)."""

    def __init__(self, stage, limit_usd, ledger=LEDGER):
        self.stage, self.limit, self.ledger = stage, limit_usd, ledger

    def stage_spent(self):
        return sum(r["usd"] for r in read_jsonl(self.ledger) if r["stage"] == self.stage)

    def allows(self, estimate_usd):
        """None if the call may go, else why not."""
        if self.stage_spent() + estimate_usd > self.limit:
            return f"stage {self.stage}: ${self.stage_spent():.4f} spent of ${self.limit:.2f}"
        if spent(self.ledger) + estimate_usd > TOTAL_LIMIT_USD:
            return f"experiment: ${spent(self.ledger):.4f} spent of ${TOTAL_LIMIT_USD:.2f}"
        return None

    def charge(self, model, usd, request_sha, reported):
        append_jsonl(self.ledger, {"stage": self.stage, "model": model, "usd": usd,
                                   "reported": reported, "request_sha": request_sha,
                                   "at": time.time()})
