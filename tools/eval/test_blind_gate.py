import json
from pathlib import Path
import unittest

from blind_gate import evaluate_gate


FIXTURE = Path(__file__).parent / "fixtures" / "blind_regression.json"


class BlindGateTests(unittest.TestCase):
    def setUp(self) -> None:
        self.baseline = json.loads(FIXTURE.read_text(encoding="utf-8"))

    def _obs(self, override_top1: dict[str, str] | None = None, ms: float = 0.9) -> list[dict]:
        override_top1 = override_top1 or {}
        return [
            {
                "input": case["input"],
                "top1": override_top1.get(case["input"], case["expected"]),
                "key_ms": [ms, ms * 1.2],
            }
            for case in self.baseline["cases"]
        ]

    def test_passing_run_meets_accuracy_and_latency_thresholds(self) -> None:
        ok, report = evaluate_gate(self.baseline, self._obs())
        self.assertTrue(ok, report)
        self.assertEqual(report["top1_accuracy"], 1.0)
        self.assertEqual(report["reasons"], [])

    def test_top1_regression_blocks_gate(self) -> None:
        ok, report = evaluate_gate(self.baseline, self._obs({"nihao": "泥好"}))
        self.assertFalse(ok)
        self.assertTrue(any("top1" in r for r in report["reasons"]))

    def test_p99_latency_regression_blocks_gate(self) -> None:
        ok, report = evaluate_gate(self.baseline, self._obs(ms=25.0))
        self.assertFalse(ok)
        self.assertTrue(any("p99" in r for r in report["reasons"]))


if __name__ == "__main__":
    unittest.main()
