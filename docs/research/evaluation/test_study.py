"""Synthetic reader outcomes, independent of the source cache."""
from pathlib import Path
import tempfile
import unittest

from study import compare, ratings, write


class StudyTest(unittest.TestCase):
    def test_outcomes_keep_errors_separate_from_preference(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write(root / "key.csv", [
                dict(case="a", knalr=18, lines=4),
                dict(case="b", knalr=8, lines=30),
                dict(case="c", knalr=16, lines=10),
            ])
            data = [
                ("a", 0, 5), ("a", 0, 6), ("b", 1, 3), ("b", 1, 7),
                ("c", 1, 12), ("c", 0, 1),
            ]
            write(root / "responses.csv", [
                dict(case=case, reviewer=i, explanation=0, answer="x",
                     seconds=t, confidence=3, correct=ok, simplify=int(case == "b"))
                for i, (case, ok, t) in enumerate(data)
            ])
            rows = list(ratings(root, root / "responses.csv"))
        self.assertIsNone(rows[0]["correct_seconds"])
        self.assertEqual(compare(rows, "lines", "error_rate"), 0.5)
        self.assertEqual(compare(rows, "lines", "correct_seconds"), 7)
        self.assertEqual(compare(rows, "lines", "simplify"), -0.5)
        self.assertIsNone(compare(rows[:2], "lines", "correct_seconds"))
        self.assertIsNone(compare(rows, "jarl", "error_rate"))


if __name__ == "__main__":
    unittest.main()
