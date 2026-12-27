import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from names import Names, token  # noqa: E402

COURT, DISH = "Behörde, die Recht spricht", "zubereitete Speise, die serviert wird"


def word(base, *definitions, grammar=(), plural=(), first=""):
    return {"base": base, "grammar": set(grammar), "plural": tuple(plural), "first": first,
            "meant": [{"text": text} for text in definitions]}


class Kept(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "words.tsv.xz"

    def build(self, *words):
        """One build after the other, each with the list that the last one wrote."""
        names = Names.read(self.path)
        groups = {}
        for one in words:
            groups.setdefault(tuple(one["base"].split("/")[:2]), []).append(one)
        given = [name for (lemma, cls), group in groups.items() for name in names.name(lemma, cls, group)]
        names.left_now = names.settle(set(given))
        names.write(self.path)
        return given, names

    def test_a_known_word_keeps_its_name_and_only_the_newcomer_gets_a_mark(self):
        self.assertEqual(self.build(word("Gericht/noun/das", COURT, grammar=["das"]))[0], ["Gericht/noun/das"])
        given, names = self.build(word("Gericht/noun/das", DISH, grammar=["das"]), word("Gericht/noun/das", COURT, grammar=["das"]))
        self.assertEqual(given, [f"Gericht/noun/das/~{token(DISH)}", "Gericht/noun/das"])
        self.assertEqual(names.older, {})

    def test_two_new_words_with_the_same_grammar_get_a_plural_or_a_mark_each(self):
        bank = self.build(word("Bank/noun/die", "Sitzmöbel", plural=["Bänke"]), word("Bank/noun/die", "Geldinstitut", plural=["Banken"]))[0]
        self.assertEqual(bank, ["Bank/noun/die/Bänke", "Bank/noun/die/Banken"])
        court = self.build(word("Gericht/noun/das", COURT, plural=["Gerichte"]), word("Gericht/noun/das", DISH, plural=["Gerichte"]))[0]
        self.assertEqual(court, [f"Gericht/noun/das/~{token(COURT)}", f"Gericht/noun/das/~{token(DISH)}"])

    def test_two_words_whose_first_plural_is_the_same_get_a_mark_each(self):
        nut, tonsil = "Frucht des Mandelbaums", "Organ im Rachen"
        given = self.build(word("Mandel/noun/die", nut, plural=["Mandeln"]), word("Mandel/noun/die", tonsil, plural=["Mandeln", "Mandel"]))[0]
        self.assertEqual(given, [f"Mandel/noun/die/~{token(nut)}", f"Mandel/noun/die/~{token(tonsil)}"])

    def test_an_anchor_survives_another_order_and_another_article(self):
        _, first = self.build(word("Weg/noun/der", "ein schmaler Streifen im Gelände", "Art und Weise, wie man etwas erreicht"))
        path, way = first.anchors("Weg/noun/der")
        _, names = self.build(word("Weg/noun/der", "Art und Weise, wie man etwas erreicht", "schmaler Streifen im Gelände",
                                   "Entfernung zwischen zwei Orten"))
        self.assertEqual(names.anchors("Weg/noun/der"), [way, path, token("Entfernung zwischen zwei Orten")])
        self.assertEqual(names.split, {})

    def test_a_definition_with_another_word_is_another_meaning(self):
        for before, after in (("die Handlung des Verlierens", "Ergebnis des Verlierens"), ("männlicher Einwohner", "weiblicher Einwohner"),
                              ("in der Lage zu gehen", "nicht in der Lage zu gehen")):
            _, first = self.build(word("Wort/noun/das", before))
            old, = first.anchors("Wort/noun/das")
            _, names = self.build(word("Wort/noun/das", after))
            self.assertEqual(names.anchors("Wort/noun/das"), [token(after)])
            self.assertEqual(names.split["Wort/noun/das"], {token(after): [old]})
            self.path.unlink()

    def test_two_long_definitions_with_the_same_beginning_have_an_anchor_each(self):
        thaw = "in geringem Ausmaß durch Wärmezufuhr vom festen in den flüssigen Zustand ohne stoffliche Veränderung "
        words = word("antauen/verb/sep", thaw + "überführen", thaw + "übergehen")
        first = self.build(words)[1].anchors("antauen/verb/sep")
        self.assertEqual(first, [token(thaw + "überführen"), token(thaw + "übergehen")])
        self.assertEqual(self.build(words)[1].anchors("antauen/verb/sep"), first)

    def test_two_known_words_that_share_a_definition_do_not_lead_to_each_other(self):
        ride, ring = "Verkehrsmittel für viele", "technisches Leitungssystem"
        words = word("Bus/noun/der", ride, ring, grammar=["der"]), word("Bus/noun/die", ride, grammar=["die"])
        self.build(words[0])
        self.assertEqual(self.build(*words)[1].older, {})
        self.assertEqual(self.build(*words)[1].older, {})

    def test_a_word_that_joined_another_one_takes_its_anchor_along(self):
        mow, bleat = "mit der Sense schneiden", "mäh schreien, blöken"
        given, _ = self.build(word("mähen/verb", mow), word("mähen/verb", bleat))
        now, names = self.build(word("mähen/verb", mow, bleat))
        self.assertEqual((now, names.older), (given[:1], {given[1]: given[:1]}))
        self.assertEqual(names.anchors(given[0]), [token(mow), token(bleat)])

    def test_a_divided_definition_starts_new_and_names_the_old_one(self):
        _, first = self.build(word("Bürger/noun/der", "Einwohner einer Gemeinde oder Angehöriger eines Staates"))
        old, = first.anchors("Bürger/noun/der")
        _, names = self.build(word("Bürger/noun/der", "Einwohner einer Gemeinde", "Angehöriger eines Staates"))
        now = names.anchors("Bürger/noun/der")
        self.assertNotIn(old, now)
        self.assertEqual(names.split["Bürger/noun/der"], {anchor: [old] for anchor in now})
        self.assertEqual(names.items["Bürger/noun/der"][old][0], "-")

    def test_a_corrected_gender_leads_on_and_a_word_that_left_keeps_its_name(self):
        self.build(word("Gulasch/noun/der", "ein Fleischgericht", grammar=["der"]), word("Alt/noun/das", "ein Bier", grammar=["das"]))
        given, names = self.build(word("Gulasch/noun/das", "ein Fleischgericht", grammar=["das"]))
        self.assertEqual((given, names.older), (["Gulasch/noun/das"], {"Gulasch/noun/der": ["Gulasch/noun/das"]}))
        self.assertEqual(names.left_now, ["Alt/noun/das"])
        given, names = self.build(word("Gulasch/noun/das", "ein Fleischgericht", grammar=["das"]), word("Alt/noun/das", "ein Bier", grammar=["das"]))
        self.assertEqual((given[1], names.left_now), ("Alt/noun/das", []))
        self.assertEqual(names.older, {"Gulasch/noun/der": ["Gulasch/noun/das"]})

    def test_a_word_that_was_divided_leads_to_both(self):
        self.build(word("Kater/noun/der", "männliche Katze", "Folgen von zu viel Alkohol"))
        given, names = self.build(word("Kater/noun/der", "männliche Katze"), word("Kater/noun/der", "Folgen von zu viel Alkohol"))
        self.assertEqual(names.older["Kater/noun/der"], given)

    def test_the_same_source_gives_the_same_list_and_the_same_release(self):
        words = word("Gericht/noun/das", COURT), word("Gericht/noun/das", DISH), word("Tisch/noun/der", "ein Möbel")
        self.build(*words)
        before = self.path.read_bytes()
        _, names = self.build(*words)
        self.assertEqual((names.release, self.path.read_bytes()), (1, before))
        self.assertEqual(self.build(*words, word("Stuhl/noun/der", "ein Sitzmöbel"))[1].release, 2)


if __name__ == "__main__":
    unittest.main()
