import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import proper  # noqa: E402


def german(word, title, forms=(), tags=(), translations=0):
    return {"word": word, "pos": "name", "pos_title": title, "tags": list(tags), "translations": [{}] * translations,
            "forms": [{"form": form, "tags": kinds} for form, kinds in forms]}


def english(word, *categories):
    return {"word": word, "pos": "name", "senses": [{"glosses": ["x"], "categories": [{"name": name}]} for name in categories]}


def used(**counts):
    """name_bare=3 -> how often the treebank has the word as a name without an article."""
    return Counter({tuple(key.split("_")): count for key, count in counts.items()})


WORD = {"counted": True, "after": 0, "translations": 20, "weight": 900}


class Proper(unittest.TestCase):
    def test_the_source_says_what_a_name_is_the_name_of(self):
        lines = proper.lines([row[1:] for row in (*proper.german(german("Bern", "Toponym", tags=["neuter"])),
                                                  *proper.german(german("Meier", "Nachname")),
                                                  *proper.english(english("Rosa", "German female given names")),
                                                  *proper.english(english("Selm", "de:Towns in Germany")))], {}, lambda _: None)
        self.assertEqual({key: found[0].split("\t")[:3] for key, found in lines.items()}, {
            "bern": ["Bern/name/place", "Bern", "-"], "berns": ["Bern/name/place", "Berns", "-"],
            "meier": ["Meier/name/person", "Meier", "family"], "meiers": ["Meier/name/person", "Meiers", "family"],
            "rosa": ["Rosa/name/person", "Rosa", "first"], "rosas": ["Rosa/name/person", "Rosas", "first"],
            "selm": ["Selm/name/place", "Selm", "-"], "selms": ["Selm/name/place", "Selms", "-"]})

    def test_a_name_of_several_words_stands_under_its_last_one_in_every_case(self):
        row = german("Schwarzes Meer", "Toponym", [("Schwarzes Meer", ["nominative"]), ("das Schwarze Meer", ["nominative"]),
                                                   ("SM", ["abbreviation"])], ["neuter"])
        lines = proper.lines([record[1:] for record in proper.german(row)], {}, lambda _: None)
        self.assertEqual([line.split("\t")[1] for line in lines["meer"]], ["Schwarzes Meer", "Schwarze Meer"])

    def test_a_variant_of_a_name_is_one_too_but_never_beside_a_word(self):
        row = german("Martha", "Vorname", [("Marta", ["variant"]), ("Marder", ["variant"])])
        records = [record[1:] for record in proper.german(row)]
        lines = proper.lines(records, {}, lambda spelling: WORD if spelling == "Marder" else None)
        self.assertIn("marta", lines)
        self.assertNotIn("marder", lines)

    def test_the_treebank_says_which_is_usual(self):
        for use, translations, shared, codes in (
                (used(name_bare=17, name_after=8, word_led=6), 5, False, ["mostly", "alone", "there", "one"]),
                (used(name_bare=3, word_led=34), 5, False, ["alone", "there", "one"]),
                (used(name_bare=1, word_led=9), 5, False, ["one"]),
                (used(name_bare=8, word_bare=2), 5, True, []),
                (used(), 30, False, ["mostly", "alone", "there", "one"]),
                (used(), 5, False, ["one"])):
            self.assertEqual(proper.beside_a_word(translations, use, WORD, shared), codes, use)
        self.assertEqual(proper.beside_a_word(5, used(name_bare=5, name_after=1), {**WORD, "after": 3}, False), ["mostly", "alone", "one"])
        never_seen = {**WORD, "weight": 4}
        self.assertEqual(proper.beside_a_word(5, used(), never_seen, False)[0], "mostly")

    def test_a_person_has_only_the_genitive_and_a_well_known_place_says_so(self):
        frieda = german("Frieda", "Vorname", [("Frieden", ["dative", "plural"])])
        berlin = german("Berlin", "Toponym", tags=["neuter"], translations=60)
        village = german("Clinton", "Toponym", tags=["neuter"], translations=1)
        families = [german(name, "Nachname") for name in ("Berlin", "Clinton")]
        rows = [record[1:] for row in (frieda, berlin, village, *families) for record in proper.german(row)]
        lines = proper.lines(rows, {}, lambda _: None)
        self.assertNotIn("frieden", lines)
        places = {key: next(line for line in lines[key] if "/place" in line).split("\t")[2] for key in ("berlin", "clinton")}
        self.assertEqual(places, {"berlin": "known", "clinton": "-"})

    def test_the_treebank_is_counted_only_inside_a_sentence(self):
        rows = [("Essen", "PROPN"), ("liegt", "VERB"), ("in", "ADP"), ("Essen", "PROPN"), ("das", "DET"), ("Essen", "NOUN")]
        text = "".join(f"{n}\t{form}\t_\t{cls}" + "\t_" * 6 + "\n" for n, (form, cls) in enumerate(rows, 1)) + "\n"
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "x.conllu"
            path.write_text(text, encoding="utf-8")
            use = proper.seen(path)
        self.assertEqual(+use["Essen"], used(name_bare=1, name_after=1, word_led=1))
        self.assertEqual(use["liegt"]["small"], 1)


if __name__ == "__main__":
    unittest.main()
