"""Ranges and tests for the evaluations here. Standard library only.

- `wilson`: the 95% range of a share (from report.py, not copied).
- `fisher`: Fisher's exact test of two shares, two-sided.
- `bootstrap_mean`, `bootstrap_difference`: percentile bootstrap ranges of a mean, and of the
  difference of two means. Seeded, so the same rows give the same range.

Repeated answers to the same question aren't independent, so every range here is narrower
than it should be when rows repeat a case. `bootstrap_mean` can resample whole cases instead.

    python3 stats.py      # runs the self-checks
"""

import math
import random
import statistics

from report import wilson

__all__ = ["wilson", "fisher", "bootstrap_mean", "bootstrap_difference", "share"]

DRAWS = 10_000
SEED = 2680


def share(right, n):
    """`right of n (low% to high%)`, as the reports write a share."""
    low, high = wilson(right, n)
    return f"{right} of {n} ({low:.0%} to {high:.0%})"


def _table_probability(a, row1, col1, n):
    """The hypergeometric chance of `a` in the top left cell, with the margins fixed."""
    return math.comb(col1, a) * math.comb(n - col1, row1 - a) / math.comb(n, row1)


def fisher(right_a, n_a, right_b, n_b):
    """Two-sided p of Fisher's exact test: is `right_a of n_a` different from `right_b of n_b`?
    Sums every table with the same margins that is no more likely than the one seen."""
    n, col1 = n_a + n_b, right_a + right_b
    low, high = max(0, n_a - (n - col1)), min(n_a, col1)
    seen = _table_probability(right_a, n_a, col1, n)
    # A small tolerance, so tables exactly as likely as the one seen count despite rounding.
    p = sum(q for a in range(low, high + 1)
            if (q := _table_probability(a, n_a, col1, n)) <= seen * (1 + 1e-7))
    return min(1.0, p)


def _percentiles(values, level):
    values = sorted(values)
    cut = (1 - level) / 2
    pick = lambda q: values[min(len(values) - 1, max(0, round(q * (len(values) - 1))))]  # noqa: E731
    return pick(cut), pick(1 - cut)


def bootstrap_mean(values, groups=None, level=0.95, draws=DRAWS, seed=SEED):
    """The mean of `values` and its percentile bootstrap range. With `groups` (one key per
    value, such as the case), whole groups are drawn, so repeats of one case stay together."""
    if not values:
        return None, (None, None)
    rng = random.Random(seed)
    clusters = _clusters(values, groups)
    means = []
    for _ in range(draws):
        drawn = [v for c in rng.choices(clusters, k=len(clusters)) for v in c]
        means.append(statistics.fmean(drawn))
    return statistics.fmean(values), _percentiles(means, level)


def bootstrap_difference(a, b, level=0.95, draws=DRAWS, seed=SEED):
    """mean(a) - mean(b), and its percentile bootstrap range, the two drawn apart."""
    if not a or not b:
        return None, (None, None)
    rng = random.Random(seed)
    diffs = [statistics.fmean(rng.choices(a, k=len(a))) - statistics.fmean(rng.choices(b, k=len(b)))
             for _ in range(draws)]
    return statistics.fmean(a) - statistics.fmean(b), _percentiles(diffs, level)


def _clusters(values, groups):
    if groups is None:
        return [[v] for v in values]
    if len(groups) != len(values):
        raise ValueError(f"{len(values)} values but {len(groups)} groups: give one group per value")
    by = {}
    for v, g in zip(values, groups):
        by.setdefault(g, []).append(v)
    return list(by.values())


# ---------------------------------------------------------------- self-checks


def _close(got, want, within):
    assert abs(got - want) <= within, f"{got} is not {want} (within {within})"


def check():
    # Fisher: the README's 8 of 8 against 6 of 8 (p = 0.47), and textbook tables.
    _close(fisher(8, 8, 6, 8), 0.4667, 1e-4)
    _close(fisher(1, 10, 9, 10), 0.0011, 1e-4)  # 2 x 2 table [[1, 9], [9, 1]]
    _close(fisher(3, 4, 1, 4), 0.4857, 1e-4)  # the lady tasting tea: [[3, 1], [1, 3]]
    _close(fisher(5, 5, 5, 5), 1.0, 1e-12)
    _close(fisher(0, 5, 5, 5), 0.0079, 1e-4)
    assert fisher(2, 7, 5, 9) == fisher(5, 9, 2, 7), "the order of the groups doesn't matter"
    # Wilson, as report.py has it: the README's 25 of 27 (77% to 98%).
    low, high = wilson(25, 27)
    assert (round(low, 2), round(high, 2)) == (0.77, 0.98), (low, high)
    assert wilson(0, 0) == (0.0, 1.0)
    assert share(9, 9) == "9 of 9 (70% to 100%)", share(9, 9)
    # Bootstrap: a constant has no spread; a known mean lies in its range; it is repeatable.
    assert bootstrap_mean([2.0] * 20) == (2.0, (2.0, 2.0))
    values = [float(i % 10) for i in range(200)]
    mean, (low, high) = bootstrap_mean(values)
    assert mean == 4.5 and low < 4.5 < high and high - low < 1.5, (mean, low, high)
    assert bootstrap_mean(values) == (mean, (low, high)), "the same seed gives the same range"
    # Whole cases: four cases asked 50 times each are four cases, not 200 answers.
    repeated = [float(case * 3) for case in range(4) for _ in range(50)]
    cases = [case for case in range(4) for _ in range(50)]
    _, (r_low, r_high) = bootstrap_mean(repeated)
    _, (c_low, c_high) = bootstrap_mean(repeated, groups=cases)
    assert c_high - c_low > 3 * (r_high - r_low), ((c_low, c_high), (r_low, r_high))
    diff, (d_low, d_high) = bootstrap_difference([1.0, 1.0, 1.0, 0.0] * 10, [0.0, 0.0, 0.0, 1.0] * 10)
    assert diff == 0.5 and 0 < d_low < 0.5 < d_high, (diff, d_low, d_high)
    assert bootstrap_mean([]) == (None, (None, None))
    try:
        bootstrap_mean([1.0, 2.0], groups=["a"])
    except ValueError:
        pass
    else:
        raise AssertionError("a group for each value")
    print("stats.py: all self-checks passed")


if __name__ == "__main__":
    check()
