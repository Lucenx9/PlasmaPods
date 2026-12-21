"""Offline checks for the shared skill and the benchmark. No agent calls."""

import io
import json
import unittest
from unittest.mock import patch

import bughunter as bench


class Benchmark(unittest.TestCase):
    def test_same_skill(self):
        claude = bench.ROOT / ".claude/skills/plasmapods-bughunter/SKILL.md"
        self.assertTrue(claude.samefile(bench.SKILL))

    def test_pairs_have_one_variable_per_comparison(self):
        guide = bench.SKILL.read_text().split("---", 2)[2]
        for case, (fix, _, _) in bench.CASES.items():
            before = bench.prompt(case, True, False)
            after = bench.prompt(case, False, False)
            self.assertNotEqual(before, after)
            for broken, plain in [(True, before), (False, after)]:
                guided = bench.prompt(case, broken, True)
                self.assertNotIn(fix[:7], guided)
                self.assertNotIn(guide, plain)
                self.assertEqual(guided.replace(guide, ""), plain)

    def test_confusion_matrix_and_wrong_prediction(self):
        for broken, bug, label in [
            (True, True, "TP"),
            (False, True, "FP"),
            (True, False, "FN"),
            (False, False, "TN"),
        ]:
            answer = json.dumps(dict(outcome="accepted", bug=bug, evidence="load"))
            self.assertEqual(
                bench.grade("history", broken, answer)[:2], (label, broken)
            )
        with self.assertRaises(ValueError):
            bench.grade(
                "history", False, '{"outcome":"accepted","bug":"false","evidence":"x"}'
            )

    @patch("sys.argv", ["bughunter", "--agent", "claude", "--case", "history"])
    @patch("sys.stdout", new_callable=io.StringIO)
    @patch("sys.stderr", new_callable=io.StringIO)
    @patch("bughunter.source", return_value="fn load() {} fn save() {}")
    @patch("bughunter.subprocess.check_output", return_value="version")
    @patch("bughunter.subprocess.run")
    def test_complete_comparison(self, run, version, source, summary, output):
        run.return_value.returncode = 0
        run.return_value.stdout = json.dumps(
            {
                "result": json.dumps(
                    dict(outcome="accepted", bug=True, evidence="load")
                ),
                "usage": {"output_tokens": 15},
                "total_cost_usd": 0.01,
            }
        )
        bench.main()
        rows = [json.loads(line) for line in output.getvalue().splitlines()]
        self.assertEqual(len(rows), 4)
        self.assertEqual(
            {(row["condition"], row["broken"]) for row in rows},
            {
                (condition, broken)
                for condition in ("baseline", "skill")
                for broken in (True, False)
            },
        )
        self.assertEqual(
            summary.getvalue().count(
                "detected 1/1  false alarms 1/1  invalid 0  exact 1/2"
            ),
            2,
        )
        self.assertEqual(rows[0]["cost_usd"], 0.01)

    @patch(
        "sys.argv",
        ["bughunter", "--agent", "codex", "--case", "version", "--repeat", "2"],
    )
    @patch("sys.stdout", new_callable=io.StringIO)
    @patch("sys.stderr", new_callable=io.StringIO)
    @patch("bughunter.prompt", return_value="task")
    @patch("bughunter.subprocess.check_output", return_value="version")
    @patch("bughunter.invoke")
    def test_failures_stay_in_the_sample(
        self, invoke, version, prompt, summary, output
    ):
        invoke.side_effect = [
            ("garbage", {}, None),
            bench.subprocess.TimeoutExpired("codex", 120),
        ] * 4
        bench.main()
        rows = [json.loads(line) for line in output.getvalue().splitlines()]
        self.assertEqual(len(rows), 8)
        self.assertTrue(all(row["label"] == "invalid" for row in rows))
        self.assertEqual(summary.getvalue().count("invalid 4  exact 0/4"), 2)
        self.assertEqual([row["trial"] for row in rows], [1] * 4 + [2] * 4)
        order = [(r["condition"], r["broken"]) for r in rows]
        self.assertEqual(order[:4], order[4:][::-1])

    @patch("bughunter.subprocess.run")
    def test_codex_warning_and_tool_use(self, run):
        run.return_value.returncode = 0

        def invoke(item):
            run.return_value.stdout = "\n".join(
                map(
                    json.dumps,
                    [
                        dict(type="item.completed", item=item),
                        dict(
                            type="item.completed",
                            item=dict(type="agent_message", text="answer"),
                        ),
                        dict(type="turn.completed", usage={"output_tokens": 1}),
                    ],
                )
            )
            return bench.invoke("codex", None, "test")

        self.assertEqual(invoke(dict(type="error", severity="warning"))[0], "answer")
        with self.assertRaises(ValueError):
            invoke(dict(type="command_execution"))


if __name__ == "__main__":
    unittest.main()
