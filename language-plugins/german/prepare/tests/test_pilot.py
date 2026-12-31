import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "measure"))

import pilot  # noqa: E402


def results(lines: list[tuple]) -> list[tuple[str, str]]:
    return [(group, result) for group, result, *_ in lines]


class Pilot(unittest.TestCase):
    def test_no_answer_is_never_right(self):
        row = {"text": "Meine Oma hat einen Vogel.", "expression": "einen Vogel haben", "meant": False,
               "words": [{"text": "Vogel", "at": [20, 25]}]}
        self.assertEqual(results(pilot.expressions([row, dict(row)], [None, []])), [("not meant", "refused"), ("not meant", "right")])

    def test_a_word_that_was_refused_or_not_found_has_no_right_warning(self):
        same, false = {"fr": ["glace"]}, {"fr": ["coiffeur"], "not": ["frisé"]}
        items = [["word", "Glace", "noun", "die"]]
        self.assertEqual(pilot.warnings(same, items, None, []), [("means the same", "refused")])
        self.assertEqual(pilot.warnings(same, [], {}, []), [("means the same", "nothing found")])
        self.assertEqual(pilot.warnings(same, items, {}, []), [("means the same", "right")])
        self.assertEqual({result for _, result in pilot.warnings(false, items, None, [])}, {"refused"})

    def test_a_warning_about_another_word_is_there_but_not_the_right_one(self):
        word, items = {"fr": ["coiffeur"], "not": ["frisé", "gymnase (salle de sport)"]}, [["word", "Friseur", "noun", "der"]]
        for named, there, right in ((["friser (faire des boucles) – français"], "right", "another word"),
                                    (["Gymnase (salle) – français"], "right", "right"), ([], "not named", "not named")):
            with self.subTest(named):
                self.assertEqual(pilot.warnings(word, items, {}, named), [("a warning is there", there), ("the right warning", right)])


if __name__ == "__main__":
    unittest.main()
