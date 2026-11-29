"""The shaked the tests start must never see another one's saves: it deletes those it doesn't know."""

import pytest
from conftest import own_namespace


@pytest.mark.parametrize(
    ("url", "want"),
    [
        ("postgres://u:p@h:5544/postgres", "postgres://u:p@h:5544/postgres?shakedown_ns=sdk_"),
        ("postgres://h/x?sslmode=disable", "postgres://h/x?sslmode=disable&shakedown_ns=sdk_"),
        ("postgres://h/x?shakedown_ns=mine_", "postgres://h/x?shakedown_ns=mine_"),
    ],
)
def test_saves_go_in_a_namespace_of_their_own(url, want):
    assert own_namespace(url) == want
