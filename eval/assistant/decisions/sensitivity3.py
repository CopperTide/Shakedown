"""Test A of experiment 3 again, without the cases whose trace repeats a planted sentence
(shown_plants3.json, PLAN3.md). Description of the rest, too. EXPERIMENT=3 python3 sensitivity3.py"""

import statistics as st

import report
from common import HERE, LABELS, read_json


def main():
    cases = {c: v for c, v in report.load_cases().items() if v["where"] == "held_out"}
    preds, labels = report.all_preds(cases), read_json(LABELS)
    shown = set(read_json(HERE / "shown_plants3.json")["cases"])
    both = [c for c in cases if preds["E.E1:jev"].get(c) and preds["C.C1:jev"].get(c)]

    def rate(m, cs, k):
        return st.fmean(st.fmean(report.hit(p, cases[c]["right"], k) for p in preds[m][c]) for c in cs)

    for name, cs in (("all held-out cases", both), ("without planted words", [c for c in both if c not in shown]),
                     ("only planted words", [c for c in both if c in shown])):
        print(f"\n{name}: {len(cs)} cases")
        for k in (1, 3):
            diffs = [rate("E.E1:jev", [c], k) - rate("C.C1:jev", [c], k) for c in cs]
            mean, low, high = report.by_task_range(diffs, [cases[c]["task"] for c in cs])
            print(f"  recall@{k}: C1 {rate('C.C1:jev', cs, k):.2f}  E1 {rate('E.E1:jev', cs, k):.2f}  "
                  f"rule {rate('rule: last_write', cs, k):.2f}  E1-C1 {mean:+.2f} [{low:+.2f}, {high:+.2f}]")
    print("\nby kind of fault (recall@3: C1 / E1 / rule, recall@1: C1 / E1 / rule):")
    for fault in sorted({labels[c]["fault"] for c in both}):
        cs = [c for c in both if labels[c]["fault"] == fault]
        ms = ("C.C1:jev", "E.E1:jev", "rule: last_write")
        print(f"  {fault} ({len(cs)}):", " / ".join(f"{rate(m, cs, 3):.2f}" for m in ms), "|",
              " / ".join(f"{rate(m, cs, 1):.2f}" for m in ms))


if __name__ == "__main__":
    main()
