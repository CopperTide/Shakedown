"""Scores every method on the same cases, with 95% ranges that resample tasks. Asks no model.

The only script that reads data/labels.json. Methods: the decision designs (decide.py), the
cascade, the router as a generative baseline, the rules without a model (baselines.py), a
position rule fitted here on development, and the assistant's own saved answers (see below).

Per set (development or held-out; never pooled): recall@1/3/5 of a right step, the Brier score
and the calibration error of the top step's probability (with the count in each bin), risk
against coverage, the share of the trace kept, cost and seconds per trace, agreement over seeds,
and A against B on the cases with an independent match. A case counts once: its seeds are
averaged first. Ranges: percentile bootstrap that draws whole tasks (10,000 draws, seed 2680).
With 3 or 4 tasks a set has only 27 or 256 distinct draws, so ranges are rough and too narrow.

The only test on held-out data is the one written down in main_comparison.json before any
held-out answer; every other held-out number is description.

The assistant's own answers: results/main.jsonl (config `full`, the build before the final
review) for the main cases and results/fresh.jsonl (the final build) for the fresh ones. It names
one step, so only recall@1 applies, and it states no probability. results/no_saves.jsonl is left
out: its saved rows were gone, which the README shows made it invalid.

    python3 report.py [--set development]   # prints the tables and writes results/report.md

Held-out results stay hidden until main_comparison.json exists.
"""

import argparse
import math
import random
import statistics
from collections import defaultdict

import designs
from common import ASSISTANT, FROZEN, LABELS, RESULTS, SPLIT, TRACES, read_json, read_jsonl, sha

DRAWS, SEED = 10_000, 2680
KS = (1, 3, 5)
BINS = 10
REPORT = RESULTS / "report.md"


# ---------------------------------------------------------------- cases


def load_cases():
    traces, labels, split = read_json(TRACES)["cases"], read_json(LABELS), read_json(SPLIT)
    where = {t: name for name in ("development", "held_out") for t in split[name]["tasks"]}
    sets = {name: split[name].get("sets", ["main", "fresh"]) for name in ("development", "held_out")}
    out = {}
    for cid, c in traces.items():
        right = set(labels[cid]["right_steps"])
        if right and c["task"] in where and c["set"] in sets[where[c["task"]]]:
            out[cid] = {**c, "where": where[c["task"]], "right": right,
                        "branch": labels[cid]["branch"], "controlled": labels[cid].get("controlled")}
    return out


# ---------------------------------------------------------------- predictions
#
# A prediction: {ranking, top, confidence (or None), cost, seconds, kept (or None)}.
# preds[method][case id] is a list, one per seed or repeat.


def add(preds, method, cid, pred):
    preds[method][cid].append(pred)


def call_names(design, version, case, cid):
    if design == "A":
        parts = designs.windows([s["id"] for s in case["steps"]])
        return {"all"} if len(parts) == 1 else {*(f"w{n}" for n in range(len(parts))), "final"}
    if design == "B":
        return {"all"}
    return set(designs.calls_c(case, cid, version, 0))


def cost_of(rows):
    return sum((r.get("cost_usd") if r.get("cost_usd") is not None else r.get("estimate_usd") or 0)
               for r in rows)


def kept_of(pred_need, n):
    if not pred_need:
        return None
    return sum((p or 0) >= 0.5 for p in pred_need.values()) / n


def decision_preds(preds, cases, rows):
    groups = defaultdict(list)
    for r in rows:
        if r["design"] in "ABCE" and r.get("answered"):
            groups[r["design"], r["version"], r["model"], r["case"], r["seed"]].append(r)
    for (design, version, model, cid, seed), rs in groups.items():
        case = cases.get(cid)
        if not case or not call_names(design, version, case, cid) <= {r["call"] for r in rs}:
            continue  # not every call of the design was answered
        answers = {r["call"]: r["response"]["answers"] for r in rs}
        got = (designs.read_c(case, answers) if design in "CE" else
               designs.read_a(case, answers, prefix="f" if design == "B" else "s"))
        add(preds, f"{design}.{version}:{model}", cid, {
            **got, "cost": cost_of(rs), "seconds": sum(r["seconds"] or 0 for r in rs),
            "kept": kept_of(got.get("need"), len(case["steps"]))})


def cascade_preds(preds, cases, rows):
    screen = defaultdict(list)
    for r in rows:
        if r["design"] == "A" and r.get("answered"):
            screen[r["version"], r["model"], r["case"], r["seed"]].append(r)
    for r in rows:
        case = cases.get(r["case"])
        if r["design"] != "D" or not r.get("answered") or not case:
            continue
        first = screen[r["screen_version"], r["model"], r["case"], r["seed"]]
        got = designs.read_a(case, {x["call"]: x["response"]["answers"] for x in first})
        ranking, confidence = got["ranking"], got["confidence"]
        if r["escalated"]:
            probs = designs.choice_probs(r["answers"].get("first_cause"))
            main = sorted(probs, key=lambda s: -probs[s])
            ranking = main + [s for s in ranking if s not in main]
            confidence = probs.get(main[0], 0.0)
        method = f"D.D1:{r['model']}>main tau={r['tau']} k={r['k']}"
        add(preds, method, r["case"], {
            "ranking": ranking, "top": ranking[0], "confidence": confidence,
            "cost": cost_of(first) + (r.get("cost_usd") or 0),
            "seconds": sum(x["seconds"] or 0 for x in first) + (r.get("seconds") or 0),
            "kept": r["read_share"] if r["escalated"] else 0.0})


def generative_preds(preds, cases):
    for r in read_jsonl(RESULTS / "generative.jsonl"):
        case = cases.get(r["case"])
        if case and r["answered"]:
            got = designs.read_a(case, {"all": r["answers"]})
            add(preds, "G.G1:router (gpt-oss-120b)", r["case"], {
                **got, "cost": cost_of([r]), "seconds": r["seconds"] or 0,
                "kept": kept_of(got["need"], len(case["steps"]))})


def baseline_preds(preds, cases):
    path = RESULTS / "baselines.json"
    rankings = read_json(path) if path.exists() else {}
    for cid, by in rankings.items():
        if cid not in cases:
            continue
        for name, ranking in by.items():
            method = "rule: random" if name.startswith("random:") else f"rule: {name}"
            add(preds, method, cid, rule_pred(ranking))
    p = fitted_position(cases)
    if p is not None:
        for cid, case in cases.items():
            ids = [s["id"] for s in case["steps"]]
            n = max(1, len(ids) - 1)
            ranking = sorted(ids, key=lambda s: (abs(ids.index(s) / n - p), ids.index(s)))
            add(preds, f"rule: position (p={p:.2f}, fitted on development)", cid, rule_pred(ranking))


def rule_pred(ranking):
    return {"ranking": ranking, "top": ranking[0], "confidence": None, "cost": 0.0,
            "seconds": 0.0, "kept": None}


def fitted_position(cases):
    """The median share of the trace before the first right step, on development cases."""
    shares = []
    for case in cases.values():
        if case["where"] == "development":
            ids = [s["id"] for s in case["steps"]]
            shares.append(min(ids.index(s) for s in case["right"]) / max(1, len(ids) - 1))
    return statistics.median(shares) if shares else None


def assistant_preds(preds, cases):
    """The assistant's saved answers, where the record allows: a named step that the trace
    left out (a hidden event) can't be placed and counts as wrong."""
    by_branch = {c["branch"]: cid for cid, c in cases.items()}
    for file in ("main.jsonl", "fresh.jsonl"):
        for r in read_jsonl(ASSISTANT / "results" / file):
            cid = by_branch.get(r["branch"])
            if r.get("config") != "full" or cid is None:
                continue
            said = r.get("diagnosis") or {}
            seq = said.get("step") if said.get("branch") == r["branch"] else None
            sid = next((s["id"] for s in cases[cid]["steps"] if s["seq"] == seq), None)
            add(preds, "assistant (its saved answers)", cid, {
                "ranking": [sid] if sid else ["-"], "top": sid, "confidence": None,
                "cost": (r.get("usage") or {}).get("cost_usd", 0.0), "seconds": r.get("seconds") or 0.0,
                "kept": None, "one_step": True})


def all_preds(cases):
    preds = defaultdict(lambda: defaultdict(list))
    rows = read_jsonl(RESULTS / "decide.jsonl")
    decision_preds(preds, cases, rows)
    cascade_preds(preds, cases, rows)
    generative_preds(preds, cases)
    baseline_preds(preds, cases)
    assistant_preds(preds, cases)
    return preds


# ---------------------------------------------------------------- statistics


def hit(pred, right, k):
    return any(s in right for s in pred["ranking"][:k])


def by_task_range(values, tasks):
    """Mean of per-case `values` and its 95% percentile range, drawing whole tasks."""
    if not values:
        return None, None, None
    clusters = defaultdict(list)
    for v, t in zip(values, tasks):
        clusters[t].append(v)
    groups = list(clusters.values())
    rng, means = random.Random(SEED), []
    for _ in range(DRAWS):
        drawn = [v for g in rng.choices(groups, k=len(groups)) for v in g]
        means.append(statistics.fmean(drawn))
    means.sort()
    return statistics.fmean(values), means[int(0.025 * DRAWS)], means[int(0.975 * DRAWS) - 1]


def per_case(method_preds, cases, cids, f):
    """f averaged over a case's seeds, for each case that has a value."""
    out = []
    for cid in cids:
        vals = [v for p in method_preds[cid] if (v := f(p, cases[cid])) is not None]
        if vals:
            out.append((cid, statistics.fmean(vals)))
    return out


def ranged(method_preds, cases, cids, f, digits=2):
    pairs = per_case(method_preds, cases, cids, f)
    mean, low, high = by_task_range([v for _, v in pairs], [cases[c]["task"] for c, _ in pairs])
    if mean is None:
        return "-"
    return f"{mean:.{digits}f} [{low:.{digits}f}, {high:.{digits}f}]"


def calibration(method_preds, cases, cids):
    """(ECE, Brier of the top step, bins as (low, n, mean confidence, accuracy))."""
    points = [(p["confidence"], float(hit(p, cases[c]["right"], 1)))
              for c in cids for p in method_preds[c] if p["confidence"] is not None]
    if not points:
        return None
    bins = []
    for b in range(BINS):
        inside = [(c, y) for c, y in points if b / BINS <= c < (b + 1) / BINS or (b == BINS - 1 and c == 1.0)]
        if inside:
            bins.append((b / BINS, len(inside), statistics.fmean(c for c, _ in inside),
                         statistics.fmean(y for _, y in inside)))
    ece = sum(n / len(points) * abs(conf - acc) for _, n, conf, acc in bins)
    return ece, bins, len(points)


def risk_coverage(method_preds, cases, cids):
    points = sorted(((p["confidence"], float(hit(p, cases[c]["right"], 1)))
                     for c in cids for p in method_preds[c] if p["confidence"] is not None),
                    key=lambda x: -x[0])
    if not points:
        return None
    risk = lambda n: 1 - statistics.fmean(y for _, y in points[:n])  # noqa: E731
    at = {c: risk(max(1, math.ceil(c * len(points)))) for c in (0.25, 0.5, 0.75, 1.0)}
    aurc = statistics.fmean(risk(n) for n in range(1, len(points) + 1))
    return at, aurc


def seed_agreement(method_preds, cids):
    shares = []
    for c in cids:
        tops = [p["top"] for p in method_preds[c]]
        pairs = [(a, b) for i, a in enumerate(tops) for b in tops[i + 1:]]
        if pairs:
            shares.append(sum(a == b for a, b in pairs) / len(pairs))
    return f"{statistics.fmean(shares):.2f} ({len(shares)})" if shares else "-"


# ---------------------------------------------------------------- tables


def heading(name, cases, cids):
    tasks = sorted({cases[c]["task"] for c in cids})
    return (f"\n### {name}: {len(cids)} cases, {len(tasks)} tasks ({', '.join(tasks)})\n\n"
            f"Small: a range drawn from {len(tasks)} tasks is rough and too narrow. "
            "Each case counts once (its seeds averaged).\n")


def main_table(preds, cases, where):
    cids = sorted(c for c in cases if cases[c]["where"] == where)
    full = {m: p for m, p in preds.items() if all(p.get(c) for c in cids) and not m.startswith(("B.", "E."))}
    partial = {m: p for m, p in preds.items() if m not in full and any(p.get(c) for c in cids)}
    if not cids:
        return [f"\n### {where}: no cases with labels\n"]
    lines = [heading(f"{where}, every method on the same cases", cases, cids),
             "| Method | recall@1 | recall@3 | recall@5 | Brier (top) | Calibration error (n) | $ per trace "
             "| s per trace | Same top over seeds | Steps kept | Right step kept |",
             "|---|---|---|---|---|---|---|---|---|---|---|"]
    for m, mp in sorted(full.items()):
        lines.append(row(m, mp, cases, cids))
    if partial:
        lines += ["", f"On fewer cases of {where} (not comparable with the table above):", "",
                  "| Method | Cases | recall@1 | recall@3 |", "|---|---|---|---|"]
        for m, mp in sorted(partial.items()):
            mine = [c for c in cids if mp.get(c)]
            lines.append(f"| {m} | {len(mine)} | {ranged(mp, cases, mine, lambda p, c: hit(p, c['right'], 1))} "
                         f"| {ranged(mp, cases, mine, lambda p, c: hit(p, c['right'], 3))} |")
    return lines


def row(m, mp, cases, cids):
    one = any(p.get("one_step") for c in cids for p in mp[c])
    recall = [ranged(mp, cases, cids, lambda p, c, k=k: float(hit(p, c["right"], k)))
              if k == 1 or not one else "n/a" for k in KS]
    brier = ranged(mp, cases, cids, lambda p, c: None if p["confidence"] is None
                   else (p["confidence"] - hit(p, c["right"], 1)) ** 2)
    cal = calibration(mp, cases, cids)
    cost = ranged(mp, cases, cids, lambda p, c: p["cost"], 4)
    seconds = statistics.median(statistics.fmean(p["seconds"] for p in mp[c]) for c in cids)
    kept = ranged(mp, cases, cids, lambda p, c: p["kept"])
    right_kept = ranged(mp, cases, cids, lambda p, c: None if not p.get("need") else
                        float(any((p["need"].get(s) or 0) >= 0.5 for s in c["right"])))
    return (f"| {m} | {' | '.join(recall)} | {brier} | {f'{cal[0]:.2f} ({cal[2]})' if cal else '-'} "
            f"| {cost} | {seconds:.2f} | {seed_agreement(mp, cids)} | {kept} | {right_kept} |")


def calibration_table(preds, cases, where):
    cids = sorted(c for c in cases if cases[c]["where"] == where)
    lines = [f"\n### {where}: calibration bins and risk against coverage (top step)\n",
             "| Method | Bins: from, n, mean confidence, share right | Risk at 25/50/75/100% coverage | AURC |",
             "|---|---|---|---|"]
    for m, mp in sorted(preds.items()):
        mine = [c for c in cids if mp.get(c)]
        cal, rc = calibration(mp, cases, mine), risk_coverage(mp, cases, mine)
        if not cal:
            continue
        bins = "; ".join(f"{lo:.1f}: {n}, {conf:.2f}, {acc:.2f}" for lo, n, conf, acc in cal[1])
        risks = "/".join(f"{r:.2f}" for r in rc[0].values())
        lines.append(f"| {m} ({len(mine)} cases) | {bins} | {risks} | {rc[1]:.2f} |")
    return lines


def a_against_b(preds, cases, where):
    cids = sorted(c for c in cases if cases[c]["where"] == where)
    lines = [f"\n### {where}: B (with the matched passed run) minus A, on the cases B has\n",
             "| Pair | Cases | Tasks | recall@1 difference | recall@3 difference |", "|---|---|---|---|---|"]
    for b, bp in sorted(preds.items()):
        if not b.startswith("B."):
            continue
        model = b.split(":", 1)[1]
        for a_name, ap in sorted(preds.items()):
            if not (a_name.startswith("A.") and a_name.endswith(":" + model)):
                continue
            both = [c for c in cids if bp.get(c) and ap.get(c)]
            diffs = {k: [statistics.fmean(hit(p, cases[c]["right"], k) for p in bp[c])
                         - statistics.fmean(hit(p, cases[c]["right"], k) for p in ap[c]) for c in both]
                     for k in (1, 3)}
            tasks = [cases[c]["task"] for c in both]
            cells = []
            for k in (1, 3):
                mean, low, high = by_task_range(diffs[k], tasks)
                cells.append("-" if mean is None else f"{mean:+.2f} [{low:+.2f}, {high:+.2f}]")
            lines.append(f"| {b} - {a_name} | {len(both)} | {len(set(tasks))} | {cells[0]} | {cells[1]} |")
    return lines


def preregistered(preds, cases):
    """The one test on held-out data: the comparison written down before any held-out answer."""
    if not FROZEN.exists():
        return ["\n### The main comparison\n", "main_comparison.json isn't written yet: no test."]
    plan = read_json(FROZEN)
    k = int(plan["metric"].split("@")[1])
    cids = sorted(c for c in cases if cases[c]["where"] == "held_out")
    mine, base = preds.get(plan["method"], {}), preds.get(plan["baseline"], {})
    both = [c for c in cids if mine.get(c) and base.get(c)]
    diffs = [statistics.fmean(hit(p, cases[c]["right"], k) for p in mine[c])
             - statistics.fmean(hit(p, cases[c]["right"], k) for p in base[c]) for c in both]
    mean, low, high = by_task_range(diffs, [cases[c]["task"] for c in both])
    lines = [heading("The main comparison, written down before held-out (held-out)", cases, both),
             f"{plan['method']} against {plan['baseline']}, {plan['metric']}; a real gain needs at "
             f"least {plan['real_gain']:+.2f} and a range above 0 (main_comparison.json, sha {sha(plan)[:12]}).", ""]
    if mean is None:
        return lines + ["No held-out answers yet."]
    verdict = ("a real gain" if mean >= plan["real_gain"] and low > 0 else "no real gain shown")
    return lines + [f"Difference {mean:+.2f} [{low:+.2f}, {high:+.2f}] on {len(both)} of {len(cids)} "
                    f"cases: **{verdict}**."]


def shown_sets(asked, frozen):
    """Held-out results are shown only once the main comparison is written down."""
    if asked == "held_out" and not frozen:
        raise SystemExit("main_comparison.json isn't written yet: held-out results stay hidden")
    both = ("development", "held_out") if frozen else ("development",)
    return both if asked == "all" else (asked,)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--set", choices=["development", "held_out", "all"], default="all")
    sets = shown_sets(p.parse_args().set, FROZEN.exists())
    cases = {cid: c for cid, c in load_cases().items() if c["where"] in {*sets, "development"}}
    preds = all_preds(cases)
    out = ["# Decision models as an index of failed runs", "",
           "Development numbers chose the designs; held-out numbers other than the main comparison "
           "are description, not tests."]
    for where in sets:
        out += main_table(preds, cases, where)
        out += calibration_table(preds, cases, where)
        out += a_against_b(preds, cases, where)
    if "held_out" in sets:
        out += preregistered(preds, cases)
    text = "\n".join(out) + "\n"
    REPORT.parent.mkdir(exist_ok=True)
    REPORT.write_text(text)
    print(text)


if __name__ == "__main__":
    main()
