from __future__ import annotations

import unittest

from check_line_limits import evaluate


class LineLimitRatchetTests(unittest.TestCase):
    def test_rejects_new_and_regressed_files_and_stale_baseline(self) -> None:
        baseline = {"legacy.rs": 900, "fixed.rs": 850}
        current = {"legacy.rs": 901, "new_big.rs": 810}
        errors = evaluate(current, baseline, 800)
        self.assertTrue(any("REGRESSED" in e and "legacy.rs" in e for e in errors))
        self.assertTrue(any("NEW oversized" in e and "new_big.rs" in e for e in errors))
        self.assertTrue(any("STALE baseline" in e and "fixed.rs" in e for e in errors))

    def test_allows_shrinking_legacy_file_still_above_limit(self) -> None:
        errors = evaluate({"legacy.rs": 880}, {"legacy.rs": 900}, 800)
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
