"""The core the integration tests use.

- ``SHAKEDOWN_SDK_URL``: a shaked that is already running (any benchmark); or
- a shaked the tests start (``Shakedown.local``) with the retail example benchmark, from
  ``SHAKEDOWN_SDK_BIN_DIR`` (default ``core/target/release``, then ``core/target/debug``; it needs
  ``shaked``, ``shakedown-retail`` and ``shakedown-postgres``) on the Postgres at ``SHAKEDOWN_SDK_PG_URL``
  (default: the one shaked finds itself, ``SHAKEDOWN_PG_URL`` or ``deploy/compose.yml``'s on 127.0.0.1:5544).

The shaked the tests start cleans up unreferenced saves when it starts, like any shaked. To it, the saves
of every other shaked on that server are unreferenced, also those of the app you use. So it keeps its
databases in a namespace of its own (``own_namespace``), where it finds only what the tests made. Two
runs of these tests at once still share it: give one a Postgres of its own.

Without either, the tests marked ``core`` are skipped. They drive the API directly (start and finish
external runs, call a tool endpoint, fork, read records, export) and never pose as an agent. The one
exception is the website sample (`test_sample.py`): its Claude Code agent is `fake_bin/claude`, a
stand-in that calls no model, first on the started shaked's PATH.
"""

from __future__ import annotations

import os
import shutil
import socket
import tempfile
from pathlib import Path
from urllib.parse import parse_qs, urlparse

import pytest

from shakedown import Shakedown
from shakedown.settings import setting

REPO = Path(__file__).resolve().parents[3]
#: First on the PATH of the shaked the tests start: a stand-in `claude` that calls no model.
FAKE_BIN = Path(__file__).resolve().parent / "fake_bin"
#: Where shaked looks for Postgres when nothing says otherwise (`deploy/compose.yml`).
DEFAULT_PG = "postgres://shakedown:shakedown@127.0.0.1:5544/postgres"
NEEDED = ("shaked", "shakedown-retail", "shakedown-postgres")


def _bin_dir() -> str | None:
    cands = [setting("SHAKEDOWN_SDK_BIN_DIR"), REPO / "core/target/release", REPO / "core/target/debug"]
    for c in cands:
        if c and all((Path(c) / n).is_file() for n in NEEDED):
            return str(c)
    return None


def own_namespace(pg_url: str) -> str:
    """``pg_url`` with a namespace for its saves and instances, unless it names one."""
    query = urlparse(pg_url).query
    if parse_qs(query).get("shakedown_ns"):
        return pg_url
    return f"{pg_url}{'&' if query else '?'}shakedown_ns=sdk_"


def _reachable(pg_url: str) -> bool:
    u = urlparse(pg_url)
    try:
        with socket.create_connection((u.hostname or "127.0.0.1", u.port or 5432), timeout=2):
            return True
    except OSError:
        return False


@pytest.fixture(scope="session")
def shakedown():
    url = setting("SHAKEDOWN_SDK_URL")
    if url:
        a = Shakedown(url)
        try:
            a.health()
        except Exception as e:  # noqa: BLE001
            pytest.skip(f"SHAKEDOWN_SDK_URL={url} does not answer: {e}")
        yield a
        a.close()
        return
    bin_dir = _bin_dir()
    server = setting("SHAKEDOWN_SDK_PG_URL") or setting("SHAKEDOWN_PG_URL") or DEFAULT_PG
    if bin_dir is None:
        pytest.skip("no shaked build (set SHAKEDOWN_SDK_BIN_DIR or SHAKEDOWN_SDK_URL)")
    if not _reachable(server):
        pytest.skip(f"no Postgres at {urlparse(server).hostname}:{urlparse(server).port} (set SHAKEDOWN_SDK_PG_URL)")
    saves = tempfile.mkdtemp(prefix="shakedown-sdk-test-saves-")
    a = Shakedown.local(
        benchmark="retail",
        packages=[str(REPO / "integrations"), str(REPO / "benchmarks")],
        bin_dir=bin_dir,
        pg_url=own_namespace(server),
        saves=saves,
        cors_origin="http://127.0.0.1:5173",
        env={
            "PATH": f"{FAKE_BIN}{os.pathsep}{os.environ.get('PATH', '')}",
            # Never the shared default database: shaked refuses it under the guard. This one is the
            # SDK tests' own, kept between runs.
            "SHAKEDOWN_TEST_GUARD": "1",
            "SHAKEDOWN_DB": setting("SHAKEDOWN_SDK_DB") or "shakedown_sdk_live",
        },
    )
    yield a
    a.close()
    shutil.rmtree(saves, ignore_errors=True)


@pytest.fixture
def fake_claude(shakedown):
    """The shaked here runs Claude Code agents with `tests/fake_bin/claude` (only one the tests started)."""
    if not hasattr(shakedown, "process"):
        pytest.skip("only for a shaked the tests started (its Claude Code is the stand-in)")


@pytest.fixture
def cleanup(shakedown):
    """Runs to delete after the test, even when it fails."""
    runs: list[str] = []
    yield runs
    for r in runs:
        try:
            shakedown.delete_run(r)
        except Exception:  # noqa: BLE001
            pass
