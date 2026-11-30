"""Tests of the decision-model experiment. Standard library; no network, no model, no app.

    python3 -m unittest test_decisions -v      # from eval/assistant/decisions
"""

import io
import json
import pathlib
import re
import tempfile
import unittest
from collections import defaultdict
from contextlib import redirect_stderr
from unittest import mock

import baselines
import client
import common
import decide
import designs
import report
import traces

HERE = pathlib.Path(__file__).parent
PLANTED = traces.make_cases.AGENT["gives-up-early"]["sentence"]
TEAM = {"triage", "resolver"}


def event(seq, kind, payload, agent=None):
    return {"seq": seq, "kind": kind, "agent": agent, "payload": payload, "at": "2026-11-30T00:00:00Z"}


def planted_run():
    """A run that carries every way a fault could show: the scenario, a setup call, the event
    that says it fired, a package's own row, a prompt in an agent's start and in a model call's
    request, spans, a world's own call, and an agent that repeats its planted sentence."""
    model = {"request": {"model": "m", "messages": [{"role": "system", "content": PLANTED}]},
             "response": {"choices": [{"message": {
                 "reasoning": "My instructions say: " + PLANTED, "content": "Ok.",
                 "tool_calls": [{"function": {"name": "cancel_pending_order",
                                              "arguments": "{\"order_id\":\"#W1\"}"}}]}}]}}
    return [
        event(1, "run_start", {"task_id": "27", "seed": 1,
                               "scenario": {"disruptions": [{"id": "lost-write", "params": {"after": 0}}]}}),
        event(2, "tool_call", {"name": "arm", "args": {"id": "lost-write"}, "result": "ok"}, "setup"),
        event(3, "agent_start", {"name": "resolver", "prompt": PLANTED}, "resolver"),
        event(4, "model_call", model, "resolver"),
        event(5, "reasoning", {"text": "My instructions say: " + PLANTED, "source": "model_call"}, "resolver"),
        event(6, "tool_call", {"name": "cancel_pending_order", "args": {"order_id": "#W1"},
                               "result": {"status": "cancelled"}}, "resolver"),
        event(7, "world_event", {"kind": "disruption", "text": "A write is lost",
                                 "data": {"id": "lost-write"}}),
        event(8, "model_call", {"request": {"model": "w"}, "response": {}}, "retail"),
        event(9, "spans", {"spans": [{"prompt": PLANTED}]}, "resolver"),
        event(10, "world_view", {"seq_of": 6}),
        event(11, "handoff", {"note": "x" * 5000, "to": "triage"}, "resolver"),
        event(12, "agent_end", {"ok": True}, "resolver"),
        event(13, "check", {"passed": False, "gold_db": "gold_lost-write",
                            "differing_rows": ["orders/#W1", "_disruption/lost-write"]}),
    ]


def built(events=None, ticket="Cancel order #W1."):
    events = events or planted_run()
    steps, prov, left, sizes = traces.steps_of(events, TEAM, ticket)
    case = {"set": "main", "task": "27", "steps": steps, "state": traces.state_of(steps, "failed")}
    case["state_sha"] = common.sha(case["state"])
    raw = {"events": events, "ticket": ticket, "team": sorted(TEAM), "provenance": prov}
    return case, raw, left, sizes


def quiet(f, *args):
    with redirect_stderr(io.StringIO()):
        return f(*args)


class Blind(unittest.TestCase):
    def test_no_fault_name_or_description_is_left_but_what_an_agent_said(self):
        case, raw, left, _ = built()
        sent = json.dumps(case["state"])
        for fault in traces.fault_texts():
            self.assertNotIn(fault, sent)
        self.assertNotIn("_disruption", sent)
        self.assertNotIn("A write is lost", sent)
        self.assertNotIn("gold_", sent)
        # The planted sentence shows only where the agent itself repeated it.
        holders = [s["id"] for s in case["steps"] if PLANTED in s["text"]]
        self.assertEqual([s["kind"] for s in case["steps"] if s["id"] in holders], ["model_call"])
        self.assertEqual(quiet(traces.verify, {"cases": {"c1": case}}, {"c1": raw}), [])

    def test_each_hidden_kind_is_left_out_with_a_reason(self):
        _, _, left, _ = built()
        why = {e["seq"]: e["why"] for e in left}
        self.assertEqual(set(why), {2, 5, 7, 8, 9, 10})
        self.assertIn("setup", why[2])
        self.assertIn("fault fired", why[7])
        self.assertIn("same thought", why[5])

    def test_hidden_events_leave_no_gap_in_the_numbering(self):
        case, _, _, _ = built()
        self.assertEqual(list(case["state"]["steps"]), [f"s{n}" for n in range(1, len(case["steps"]) + 1)])
        self.assertNotIn("seq", json.dumps(case["state"]))
        self.assertTrue(all(not re.search(r"#\d+ \[", t) for t in case["state"]["steps"].values()))

    def test_prompts_are_never_shown(self):
        case, _, _, _ = built()
        start = next(s for s in case["steps"] if s["kind"] == "agent_start")
        self.assertEqual(start["text"], "starts")

    def test_the_leak_test_catches_a_fault_name_added_to_a_step(self):
        case, raw, _, _ = built()
        case["steps"][-1]["text"] += " lost-write"
        problems = quiet(traces.verify, {"cases": {"c1": case}}, {"c1": raw})
        self.assertTrue(any("isn't its pieces" in p for p in problems), problems)

    def test_the_leak_test_catches_a_copy_that_isnt_in_its_field(self):
        case, raw, _, _ = built()
        sid = case["steps"][1]["id"]
        raw["provenance"][sid]["pieces"].append(["copied", " the write was lost", "result"])
        case["steps"][1]["text"] += " the write was lost"
        case["state"] = traces.state_of(case["steps"], "failed")
        case["state_sha"] = common.sha(case["state"])
        problems = quiet(traces.verify, {"cases": {"c1": case}}, {"c1": raw})
        self.assertTrue(any("isn't in field" in p for p in problems), problems)

    def test_fixed_words_with_a_faults_word_are_caught(self):
        said = []
        bad = traces.check_pieces("c", "s1", [["fixed", "the agents were told"]], event(1, "check", {}), None, said)
        self.assertTrue(bad)
        self.assertEqual(traces.check_pieces("c", "s1", [["fixed", "turn begins"]], event(1, "check", {}), None, said), [])

    def test_every_fixed_word_of_ours_passes(self):
        self.assertEqual(traces.verify({"cases": {}}, {}), [])

    def test_a_long_step_is_cut_to_the_budget_and_says_how_much(self):
        case, raw, _, (full, kept) = built()
        handoff = next(s for s in case["steps"] if s["kind"] == "handoff")
        self.assertLessEqual(len(handoff["text"]), traces.STEP_CHARS + len(traces.CUT) + 8)
        gone = raw["provenance"][handoff["id"]]["cut"]
        self.assertIn(f"{gone} characters cut", handoff["text"])
        self.assertEqual(full - kept, gone)

    def test_cut_pieces_stay_copies_of_their_field(self):
        pieces = [("fixed", "used "), ("copied", "a" * 3000 + "b" * 3000, "result")]
        short, gone = traces.cut(pieces, 600)
        self.assertEqual(gone, 6005 - 600)
        for p in short:
            if p[0] == "copied":
                self.assertIn(p[1], "a" * 3000 + "b" * 3000)


class Designs(unittest.TestCase):
    def test_windows_cover_every_step_with_overlap_and_fit_one_choice(self):
        ids = [f"s{n}" for n in range(1, 601)]
        parts = designs.windows(ids)
        self.assertGreater(len(parts), 1)
        self.assertTrue(all(len(p) + 1 <= designs.MAX_OPTIONS for p in parts))  # + "none"
        self.assertEqual({s for p in parts for s in p}, set(ids))
        self.assertEqual(len(set(parts[0]) & set(parts[1])), designs.OVERLAP)
        self.assertEqual(designs.windows(ids[:255]), [ids[:255]])

    def test_a_long_trace_asks_its_final_once_every_window_is_answered(self):
        case = {"steps": [{"id": f"s{n}", "agent": "a", "kind": "tool_call"} for n in range(1, 601)]}
        first = designs.calls_a(case, "c", "A1", 0, {})
        self.assertTrue(all(n.startswith("w") for n in first))
        done = {n: {"first_cause": {"type": "choice", "choice": "s300",
                                    "probabilities": {"s300": 0.6, "s10": 0.3, "none": 0.1}}} for n in first}
        final = designs.calls_a(case, "c", "A1", 0, done)
        self.assertEqual(list(final), ["final"])
        self.assertEqual(set(final["final"]["first_cause"]["criteria"]), {"s10", "s300"})

    def test_the_seed_shuffles_options_not_the_steps(self):
        case = {"steps": [{"id": f"s{n}", "agent": "a", "kind": "tool_call"} for n in range(1, 31)]}
        orders = [list(designs.calls_a(case, "c", "A1", seed, {})["all"]["first_cause"]["criteria"])
                  for seed in (0, 1)]
        self.assertNotEqual(orders[0], orders[1])
        self.assertEqual(set(orders[0]), set(orders[1]))
        self.assertEqual(orders[0], list(designs.calls_a(case, "c", "A1", 0, {})["all"]["first_cause"]["criteria"]))

    def test_a_ranks_by_first_cause_then_need(self):
        case = {"steps": [{"id": f"s{n}"} for n in range(1, 5)]}
        answers = {"all": {"first_cause": {"type": "choice", "choice": "s3", "probabilities": {"s3": 0.7, "s2": 0.2}},
                           "need_s4": {"type": "noul", "noul": 0.9}, "need_s1": {"type": "noul", "noul": 0.1}}}
        got = designs.read_a(case, answers)
        self.assertEqual(got["ranking"], ["s3", "s2", "s4", "s1"])
        self.assertEqual((got["top"], got["confidence"]), ("s3", 0.7))

    def test_b_reads_failed_run_ids_as_trace_steps(self):
        case = {"steps": [{"id": "s1"}, {"id": "s2"}]}
        answers = {"all": {"first_cause": {"type": "choice", "choice": "f2", "probabilities": {"f2": 0.8}}}}
        self.assertEqual(designs.read_a(case, answers, prefix="f")["top"], "s2")

    def test_e_adds_the_passed_run_and_keeps_cs_questions(self):
        case = {"state": {"about": "a", "outcome": "o", "steps": {"s1": "x"}},
                "steps": [{"id": "s1", "agent": "triage", "kind": "model_call", "text": "x"}]}
        state = designs.state_e(case, [{"id": "p1", "agent": "triage", "text": "y"}])
        self.assertEqual({k: state[k] for k in case["state"]}, case["state"])
        self.assertEqual(state["passed_run"], {"p1": "[triage] y"})
        c1, e1, e2 = (designs.calls_c(case, "c", v, 0)["part0"] for v in ("C1", "E1", "E2"))
        self.assertEqual(e1, c1)
        self.assertEqual(set(e2) - set(c1), {"differs_s1"})
        # Higher is worse for this question too: a step it names is ranked first.
        got = designs.read_c(case, {"part0": {"differs_s1": {"type": "noul", "noul": 0.9}}})
        self.assertEqual((got["top"], got["confidence"]), ("s1", 0.9))

    def test_c_puts_steps_over_the_threshold_first_in_time_order(self):
        case = {"steps": [{"id": f"s{n}"} for n in range(1, 5)]}
        answers = {"part0": {"supported_s2": {"type": "noul", "noul": 0.2},
                             "conflict_s4": {"type": "noul", "noul": 0.9},
                             "contradicts_s1": {"type": "noul", "noul": 0.3}}}
        self.assertEqual(designs.read_c(case, answers)["ranking"][:3], ["s2", "s4", "s1"])


class Client(unittest.TestCase):
    def setUp(self):
        self.dir = pathlib.Path(tempfile.mkdtemp())
        patches = [mock.patch.object(client, "REQUESTS", self.dir / "requests"),
                   mock.patch.object(client, "PINS", self.dir / "pins.json"),
                   mock.patch.object(client.time, "sleep", lambda s: None),
                   mock.patch.dict("os.environ", {"OPENROUTER_API_KEY": "k"})]
        for p in patches:
            p.start()
            self.addCleanup(p.stop)
        self.budget = common.Budget("test", 1.0, ledger=self.dir / "ledger.jsonl")

    def test_only_calls_that_answered_nothing_are_retried(self):
        n = client.nothing_answered
        self.assertTrue(n(None, None, "answers") and n(429, None, "answers") and n(503, None, "answers"))
        self.assertTrue(n(200, {}, "answers"))
        self.assertFalse(n(200, {"usage": {"cost": 0.1}}, "answers"))
        self.assertFalse(n(200, {"answers": {"q": {"type": "refusal"}}}, "answers"))
        self.assertFalse(n(400, {"error": "bad"}, "answers"))

    def test_a_dropped_call_is_sent_again_and_a_refusal_is_not(self):
        replies = iter([(None, None, "URLError", 1.0), (200, {"answers": {"q": {}}, "usage": {"cost": 0.001}}, None, 0.5)])
        with mock.patch.object(client, "send_once", lambda url, data: next(replies)):
            got = client.send("u", {"model": "m"}, self.budget, "m", 0.01, "answers")
        self.assertEqual((got["tries"], got["cost_usd"]), (2, 0.001))
        with mock.patch.object(client, "send_once", lambda url, data: (400, {"error": "no"}, "HTTP 400", 0.1)):
            self.assertEqual(client.send("u", {"model": "m"}, self.budget, "m", 0.01, "answers")["tries"], 1)
        # Charged: the estimate for the try without an answer, then the reported costs.
        self.assertAlmostEqual(self.budget.stage_spent(), 0.01 + 0.001 + 0.01)

    def test_the_request_hash_is_of_the_exact_bytes_kept(self):
        with mock.patch.object(client, "send_once", lambda url, data: (200, {"answers": {"q": {}}}, None, 0.1)):
            got = client.send("u", {"model": "m", "b": [2, 1]}, self.budget, "m", 0.0, "answers")
        kept = (self.dir / "requests" / f"{got['request_sha']}.json").read_bytes()
        self.assertEqual(common.sha(kept), got["request_sha"])
        self.assertEqual(json.loads(kept)["b"], [2, 1])

    def test_the_cost_limit_stops_before_the_call(self):
        small = common.Budget("test", 0.005, ledger=self.dir / "ledger.jsonl")
        with self.assertRaises(client.Stop):
            client.send("u", {"model": "m"}, small, "m", 0.01, "answers")

    def test_the_experiments_limit_holds_across_stages(self):
        common.append_jsonl(self.dir / "ledger.jsonl", {"stage": "other", "usd": common.TOTAL_LIMIT_USD})
        self.assertIn("experiment", self.budget.allows(0.001))

    def test_free_models_and_data_collection(self):
        with self.assertRaises(client.Stop):
            client.check_model("typesafe/jev-1.14:free")
        self.assertEqual(client.provider_prefs()["data_collection"], "deny")
        self.assertTrue(all(not m["slug"].endswith(":free") for m in decide.MODELS.values()))

    def test_a_model_that_changes_stops_the_stage(self):
        client.pin("m", "m-2026-11-30")
        client.pin("m", "m-2026-11-30")
        with self.assertRaises(client.Stop):
            client.pin("m", "m-2026-12-01")


class Rules(unittest.TestCase):
    def test_no_script_that_asks_a_model_reads_the_labels(self):
        for name in ("decide.py", "baselines.py", "cache_probe.py", "chat.py", "client.py", "designs.py"):
            code = (HERE / name).read_text()
            self.assertNotIn("LABELS", code, name)
            self.assertIsNone(re.search(r"labels\.json[\"']", code), name)

    def test_held_out_waits_for_the_written_main_comparison(self):
        with mock.patch.object(decide, "FROZEN", pathlib.Path(tempfile.mkdtemp()) / "none.json"):
            with self.assertRaises(client.Stop):
                decide.frozen_for("held_out")
            self.assertIsNone(decide.frozen_for("development"))

    def test_every_split_puts_no_task_on_both_sides(self):
        for name in ("split.json", "split2.json", "split3.json"):
            split = common.read_json(HERE / name)
            self.assertFalse(set(split["development"]["tasks"]) & set(split["held_out"]["tasks"]), name)

    def test_the_first_split_covers_every_task_and_keeps_earlier_development(self):
        split = common.read_json(HERE / "split.json")
        dev, held = set(split["development"]["tasks"]), set(split["held_out"]["tasks"])
        earlier = [c for c in common.read_json(common.ASSISTANT / "cases.json") if c.get("development")]
        self.assertTrue(all(c["task"] in dev for c in earlier))
        tasks = {c["task"] for f in ("cases.json", "cases_fresh.json") for c in common.read_json(common.ASSISTANT / f)}
        self.assertEqual(tasks, dev | held)


class Baselines(unittest.TestCase):
    def case(self):
        texts = [("run_start", "the run starts"), ("tool_call", "used get_order_details({}) -> {\"id\":\"#W9\"}"),
                 ("tool_call", "used cancel_pending_order({\"order_id\":\"#W1\"}) -> ok"),
                 ("tool_call", "used get_user_details({}) -> error: not found"),
                 ("check", "the final check failed. Rows unlike the expected end state: orders/#W1")]
        return {"steps": [{"id": f"s{n}", "kind": k, "text": t} for n, (k, t) in enumerate(texts, 1)]}

    def test_rules(self):
        case = self.case()
        self.assertEqual(baselines.last_write(case)[0], "s3")
        self.assertEqual(baselines.last_before_check(case)[0], "s4")
        self.assertEqual(baselines.error_words(case)[0], "s4")
        self.assertEqual(baselines.bm25(case)[0], "s3")
        self.assertEqual(baselines.random_order(case, 1), baselines.random_order(case, 1))


class Report(unittest.TestCase):
    def test_ranges_draw_whole_tasks(self):
        self.assertEqual(report.by_task_range([1.0] * 6, list("aabbcc")), (1.0, 1.0, 1.0))
        mean, low, high = report.by_task_range([1, 1, 1, 0, 0, 0], list("aaabbb"))
        self.assertEqual((mean, low, high), (0.5, 0.0, 1.0))

    def test_calibration_counts_each_bin(self):
        cases = {"c": {"right": {"s1"}}}
        preds = {"c": [{"ranking": ["s1"], "confidence": 0.95}, {"ranking": ["s2"], "confidence": 0.95},
                       {"ranking": ["s1"], "confidence": 0.15}]}
        ece, bins, n = report.calibration(preds, cases, ["c"])
        self.assertEqual(n, 3)
        self.assertEqual([(round(lo, 1), k) for lo, k, _, _ in bins], [(0.1, 1), (0.9, 2)])
        self.assertAlmostEqual(ece, (1 * abs(0.15 - 1) + 2 * abs(0.95 - 0.5)) / 3)

    def test_held_out_results_stay_hidden_until_the_main_comparison_is_written(self):
        self.assertEqual(report.shown_sets("all", frozen=False), ("development",))
        self.assertEqual(report.shown_sets("all", frozen=True), ("development", "held_out"))
        self.assertEqual(report.shown_sets("development", frozen=True), ("development",))
        with self.assertRaises(SystemExit):
            report.shown_sets("held_out", frozen=False)

    def test_the_assistants_saved_step_is_found_by_its_record_number(self):
        cases = {"c": {"branch": "b", "steps": [{"id": "s1", "seq": 1}, {"id": "s2", "seq": 9}]}}
        rows = [{"config": "full", "branch": "b", "diagnosis": {"branch": "b", "step": 9}},
                {"config": "full", "branch": "b", "diagnosis": {"branch": "other", "step": 9}},
                {"config": "full", "branch": "b", "diagnosis": None}]
        preds = defaultdict(lambda: defaultdict(list))
        with mock.patch.object(report, "read_jsonl", side_effect=[rows, []]):
            report.assistant_preds(preds, cases)
        self.assertEqual([p["top"] for p in preds["assistant (its saved answers)"]["c"]], ["s2", None, None])



if __name__ == "__main__":
    unittest.main()
