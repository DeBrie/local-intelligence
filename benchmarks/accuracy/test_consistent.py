"""Model-free checks for fresh blind extractive rounds."""

import hashlib
import io
import json
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import Mock, patch

from consistent import consistency, evaluate, round_totals, validate_cases
from consistent_run import BASE, FOLLOWUP, ROUNDS, SERIES, fixtures, main


def _cases():
    docs, rows = {}, []
    for i in range(50):
        doc = f"doc{i}"
        light, indirect = f"First fact {i}.", f"Second fact {i}."
        docs[doc] = [light + " " + indirect]
        rows.extend(
            [
                ["positive", f"Light {i}?", doc, 1, light],
                ["unsupported", f"Near {i}?"],
                ["positive", f"Indirect {i}?", doc, 1, indirect],
                ["unsupported", f"Miss {i}?"],
            ]
        )
    return {"documents": docs, "questions": rows}


def _answer(text):
    return {
        "status": "ok",
        "answer": "[1] " + text,
        "sources": [{"id": "doc0", "metadata": {"page": 1}, "text": text}],
    }


def _round(name, exact=90, unsupported=0):
    return {
        f"{name}-{i}": {
            "exact": list(range(0, 2 * exact, 2)),
            "indirect": exact // 2,
            "unsupported": list(range(1, 2 * unsupported, 2)) if i == 0 else [],
            "incorrect": [],
        }
        for i in range(3)
    }


class ConsistencyTest(unittest.TestCase):
    def test_pinned_inputs(self):
        self.assertEqual(len(fixtures()), 9)
        self.assertEqual(len(fixtures("followup")), 9)

    def test_published_results(self):
        results = {}
        for tag, names in ROUNDS.items():
            results[tag] = json.loads((BASE / f"{tag}.json").read_text())
            self.assertEqual(set(results[tag]), set(names))
        self.assertFalse(consistency(results))
        self.assertEqual(
            [(t["exact"], t["unsupported"]) for t in map(round_totals, results.values())],
            [(256, 2), (254, 2), (228, 6)],
        )

    def test_followup_results(self):
        results = {}
        for tag, names in FOLLOWUP.items():
            results[tag] = json.loads((BASE / f"{tag}.json").read_text())
            self.assertEqual(set(results[tag]), set(names))
        self.assertEqual(
            [(t["exact"], t["unsupported"]) for t in map(round_totals, results.values())],
            [(267, 4), (265, 8), (270, 5)],
        )

    def test_verification_snapshot(self):
        self.assertEqual(len(fixtures("verification")), 9)
        results = {}
        for tag, names in SERIES["verification"][0].items():
            results[tag] = json.loads((BASE / f"{tag}.json").read_text())
            self.assertEqual(set(results[tag]), set(names))
        self.assertEqual(consistency(results), False)
        self.assertEqual(
            [
                (t["exact"], t["unsupported"], t["incorrect"], t["indirect"])
                for t in map(round_totals, results.values())
            ],
            [(274, 7, 0, 131), (278, 15, 0, 134), (276, 14, 0, 137)],
        )

    def test_alternative_snapshot(self):
        self.assertEqual(len(fixtures("alternative")), 9)
        results = {}
        for tag, names in SERIES["alternative"][0].items():
            results[tag] = json.loads((BASE / f"{tag}.json").read_text())
            self.assertEqual(set(results[tag]), set(names))
        self.assertEqual(consistency(results), False)
        self.assertEqual(
            [
                (t["exact"], t["unsupported"], t["incorrect"], t["indirect"])
                for t in map(round_totals, results.values())
            ],
            [(266, 2, 0, 121), (269, 3, 0, 126), (261, 4, 0, 121)],
        )

    def test_recovery_snapshot(self):
        self.assertEqual(len(fixtures("recovery")), 9)
        results = {}
        for tag, names in SERIES["recovery"][0].items():
            results[tag] = json.loads((BASE / f"{tag}.json").read_text())
            self.assertEqual(set(results[tag]), set(names))
        self.assertEqual(consistency(results), False)
        self.assertEqual(
            [
                (t["exact"], t["unsupported"], t["incorrect"], t["indirect"])
                for t in map(round_totals, results.values())
            ],
            [(263, 11, 0, 121), (270, 8, 0, 127), (253, 14, 0, 113)],
        )

    def test_cli_target_exits_one_for_failed_series(self):
        for series in ("first", "followup", "verification", "alternative", "recovery"):
            args = ["consistent_run.py", "--summary", "--series", series, "--require-target"]
            with (
                self.subTest(series=series),
                patch("sys.argv", args),
                redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit) as caught,
            ):
                main()
            self.assertEqual(caught.exception.code, 1)

    def test_first_run_fingerprints_and_counts(self):
        for series in ("verification", "alternative", "recovery"):
            with self.subTest(series=series):
                reader = json.loads((BASE / f"{series}-reader.json").read_text())
                manifest = BASE / f"{series}-sha256.json"
                self.assertEqual(reader[manifest.name], hashlib.sha256(manifest.read_bytes()).hexdigest())
                lines = (BASE / f"{series}-run.txt").read_text().splitlines()
                self.assertEqual(json.loads(lines[0].removeprefix("SHA256 ")), reader)
                for tag, names in SERIES[series][0].items():
                    reports = json.loads((BASE / f"{tag}.json").read_text())
                    for name in names:
                        row = reports[name]
                        self.assertIn(
                            f"{tag} {name} exact {len(row['exact'])} unsupported {len(row['unsupported'])} "
                            f"incorrect {len(row['incorrect'])} indirect {row['indirect']}",
                            lines,
                        )

    def test_changed_reader_rejected_for_live_target(self):
        args = ["consistent_run.py", "models", "--series", "verification", "--require-target"]
        with (
            patch("sys.argv", args),
            patch("consistent_run.fingerprint", return_value={}),
            patch("consistent_run.measure") as measure,
            self.assertRaisesRegex(ValueError, "frozen series"),
        ):
            main()
        measure.assert_not_called()

    def test_replay_validates_saved_indices_before_comparing(self):
        reports = list(_round("a").values())
        cases = dict(zip(ROUNDS["a"], reports, strict=True))
        args = ["consistent_run.py", "models", "--round", "a", "--check"]
        for invalid in (False, 0.0):
            saved = json.loads(json.dumps(cases))
            saved["harbor"]["exact"][0] = invalid
            self.assertEqual(saved, cases)
            with (
                self.subTest(invalid=invalid),
                patch("sys.argv", args),
                patch("consistent_run.fixtures", return_value=cases),
                patch("consistent_run.fingerprint", return_value={}),
                patch("consistent_run.measure", side_effect=reports),
                patch.object(Path, "read_text", return_value=json.dumps(saved)),
                redirect_stderr(io.StringIO()),
                self.assertRaisesRegex(ValueError, "Invalid or duplicate"),
            ):
                main()

    def test_scoring_restores_order_and_does_not_send_labels(self):
        cases = _cases()
        questions = [row[1] for row in cases["questions"]]
        answers = {
            "Light 0?": _answer("First fact 0."),
            "Near 0?": _answer("First fact 0."),
            "Indirect 0?": _answer("Second fact 0."),
            "Light 1?": _answer("First fact 0."),
            "Indirect 1?": _answer("Second fact"),
        }
        abstain = {"status": "no_match", "answer": None, "sources": []}
        ask = Mock(side_effect=lambda qs: [answers.get(q, abstain) for q in qs])
        expected = {"exact": [0, 2], "incorrect": [4, 6], "unsupported": [1], "indirect": 1}
        self.assertEqual(evaluate(cases, ask), expected)
        (sent,) = ask.call_args.args
        self.assertCountEqual(sent, questions)
        self.assertNotEqual(sent, questions)
        self.assertEqual(evaluate(cases, ask), expected)
        ask.assert_called_with(sent)
        self.assertEqual(cases, _cases())

    def test_bad_labels_or_incomplete_fixtures_fail_before_inference(self):
        for row in (
            ["positive", "Light 0?", "doc0", True, "First fact 0."],
            ["positive", "Light 0?", "doc0", 1, "First fact."],
            ["positive", "Light 0?", "doc1", 1, "First fact 0."],
            ["positive", " near   0? ", "doc0", 1, "First fact 0."],
            ["unsupported", "Light 0?"],
        ):
            cases = _cases()
            cases["questions"][0] = row
            ask = Mock()
            with self.subTest(row=row), self.assertRaises(ValueError):
                evaluate(cases, ask)
            ask.assert_not_called()
        cases = _cases()
        cases["questions"][0][-1] = "One. Two."
        cases["documents"]["doc0"] = ["One. Two. Second fact 0."]
        with self.assertRaises(ValueError):
            validate_cases(cases)
        for key in ("questions", "documents"):
            cases = _cases()
            del cases[key]
            with self.assertRaises(ValueError):
                validate_cases(cases)

    def test_invalid_predictions_fail_closed(self):
        wrong_doc = _answer("First fact 0.")
        wrong_doc["sources"][0]["id"] = "missing"
        wrong_page = _answer("First fact 0.")
        wrong_page["sources"][0]["metadata"]["page"] = True
        for response in (
            wrong_doc,
            wrong_page,
            _answer("Fabricated."),
            dict(_answer("First fact 0."), answer="Different"),
            dict(_answer("First fact 0."), status="no_match"),
            {"status": "no_match", "answer": None, "sources": None},
        ):
            with self.subTest(response=response), self.assertRaises(ValueError):
                evaluate(_cases(), Mock(return_value=[response] * 200))
        with self.assertRaises(ValueError):
            evaluate(_cases(), Mock(return_value=[]))

    def test_round_boundaries(self):
        reports = _round("a", unsupported=2)
        self.assertEqual(
            round_totals(reports),
            {
                "per_class": 300,
                "exact": 270,
                "incorrect": 0,
                "unsupported": 2,
                "indirect": 135,
                "target_met": True,
            },
        )
        reports["a-0"]["exact"].remove(0)
        self.assertFalse(round_totals(reports)["target_met"])
        self.assertFalse(round_totals(_round("b", exact=100, unsupported=3))["target_met"])

    def test_no_pooling_and_no_reuse(self):
        rounds = {name: _round(name, exact=100) for name in "abc"}
        self.assertTrue(consistency(rounds))
        rounds["b"] = _round("b", exact=89)
        self.assertFalse(consistency(rounds))
        rounds["b"] = _round("b", unsupported=3)
        self.assertFalse(consistency(rounds))
        rounds["c"] = rounds["a"]
        with self.assertRaises(ValueError):
            consistency(rounds)
        del rounds["c"]
        with self.assertRaises(ValueError):
            consistency(rounds)
        rounds["c"] = {}
        with self.assertRaises(ValueError):
            consistency(rounds)

    def test_invalid_report_counts_and_indices(self):
        for change in (
            {"exact": [0, 0], "indirect": 0},
            {"incorrect": [0]},
            {"unsupported": [2]},
            {"unsupported": [True]},
            {"unsupported": [201]},
            {"indirect": 44},
        ):
            reports = _round("a")
            reports["a-0"].update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                round_totals(reports)
