import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))

from japanese_meanings import MeaningNames  # noqa: E402

VERB = ("verb",)


class Names(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "meanings.tsv.xz"

    def build(self, *meanings, item="jmdict:1") -> list[str]:
        names = MeaningNames(self.path)
        given = names.name(item, list(meanings))
        self.same = names.write(self.path)
        return given

    def test_a_corrected_gloss_and_another_order_keep_the_name(self):
        pull, draw = (VERB, ("to pull", "to tug")), (VERB, ("to draw (a card)",))
        first = self.build(pull, draw)
        self.assertFalse(self.same)
        self.assertEqual(self.build(draw, pull), first[::-1])
        self.assertTrue(self.same)
        corrected = (VERB, ("to pull", "to tug", "to drag"))
        self.assertEqual(self.build(corrected, draw), first)
        self.assertFalse(self.same)
        self.assertEqual(self.build(corrected, draw), first)

    def test_another_meaning_never_gets_a_name_that_was_given(self):
        tree, wood = (("noun",), ("tree",)), (("noun",), ("wood",))
        [gone] = self.build(tree)
        [new] = self.build(wood)
        self.assertNotEqual(new, gone)
        self.assertEqual(self.build(wood, tree), [new, gone])
        self.assertNotEqual(self.build((("adverb",), ("tree",))), [gone])

    def test_what_could_be_either_of_two_meanings_is_new(self):
        one, two = (VERB, ("to open a big door",)), (VERB, ("to open a small door",))
        names = self.build(one, two)
        [new] = self.build((VERB, ("to open a door",)))
        self.assertNotIn(new, names)

    def test_two_meanings_with_the_same_words_share_a_name_and_items_do_not_mix(self):
        meet = (VERB, ("to meet",))
        first, second = self.build(meet, meet)
        self.assertEqual(first, second)
        self.build(item="jmdict:2")
        self.assertEqual(self.build(meet), [first])


if __name__ == "__main__":
    unittest.main()
