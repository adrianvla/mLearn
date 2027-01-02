import gzip
import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT / "language-plugins/japanese/prepare"), str(ROOT / "tools")]

import french  # noqa: E402
from dictionary_pack import outside_counts, version  # noqa: E402

# spelling: (entry, reading, classes). Entry 4 is usually written in kana.
FORMS = {"橋": [("1", "はし", ["名詞"])], "箸": [("2", "はし", ["名詞"])], "はし": [("1", "はし", ["名詞"]), ("2", "はし", ["名詞"])],
         "勉強": [("3", "べんきょう", ["名詞", "動詞"])], "この": [("4", "この", ["連体詞"]), ("5", "この", ["名詞"])], "九": [("5", "この", ["名詞"])],
         "くれる": [("6", "くれる", ["動詞"]), ("7", "くれる", ["動詞"])], "呉れる": [("6", "くれる", ["動詞"])], "暮れる": [("7", "くれる", ["動詞"])],
         "今日": [("8", "きょう", ["名詞"]), ("9", "こんにち", ["名詞"])],
         "パン": [("12", "パン", ["名詞"]), ("13", "パン", ["名詞"])], "リス": [("14", "リス", ["名詞"]), ("15", "リス", ["名詞"])], "栗鼠": [("15", "リス", ["名詞"])],
         "妻": [("16", "つま", ["名詞"]), ("17", "つま", ["名詞"])],
         "フィー": [("10", "フィー", ["名詞"])], "Φ": [("11", "ファイ", ["名詞"])],
         "ファイ": [("11", "ファイ", ["名詞"])]}


def page(word, pos, *glosses, kana=None, **more):
    forms = [{"form": kana, "tags": ["hiragana"]}] if kana else []
    senses = [gloss if isinstance(gloss, dict) else {"glosses": [gloss]} for gloss in glosses]
    return {"word": word, "lang_code": "ja", "pos": pos, "senses": senses, "forms": [*forms, *more.pop("forms", [])], **more}


def foreign(word, *translations, pos="noun"):
    said = [{"lang_code": "ja", "word": one, "roman": roman, "sense": sense} for one, roman, sense in translations]
    return {"word": word, "lang_code": "fr", "pos": pos, "senses": [], "translations": said}


class FrenchPack(unittest.TestCase):
    def read(self, *rows, pages=None) -> french.French:
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL)")
        entries = {}
        for form, found in FORMS.items():
            db.execute("INSERT INTO resource_entries VALUES(?,?)", ("form/" + form, json.dumps([{"id": "jmdict:" + n, "reading": r, "classes": c} for n, r, c in found])))
            for number, reading, _ in found:
                entries.setdefault(number, []).append({"written": form, "reading": reading})
        for number, variants in entries.items():
            db.execute("INSERT INTO resource_entries VALUES(?,?)", ("entry/" + number, json.dumps(
                {"variants": variants, "senses": [{"kana": number in ("4", "6", "15")}], "common": number in ("12", "14", "16", "17")})))
        db.execute("INSERT INTO resource_entries VALUES(?,?)", (french.reading_key("妻", "つま"), json.dumps({"jlpt": [4]})))
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "rows.gz"
            path.write_bytes(gzip.compress("".join(json.dumps(row) + "\n" for row in rows).encode()))
            return french.French(french.Entries(db, json.loads), pages).read(path)

    def texts(self, found, number):
        return [one["texts"] for one in found.meanings("jmdict:" + number)]

    def test_a_word_is_matched_only_if_one_entry_is_left(self):
        found = self.read(page("橋", "noun", "Pont.", kana="はし"), page("はし", "noun", "Bord.", kana="はし"), page("今日", "noun", "Aujourd’hui.", kana="きょう"),
                          page("今日", "noun", "De nos jours."), page("橋", "noun", "Pont de navire.", kana="きょう"))
        self.assertEqual((self.texts(found, "1"), self.texts(found, "2"), self.texts(found, "8"), self.texts(found, "9")), ([["pont"]], [], [["aujourd’hui"]], []))
        self.assertEqual({name: found.counts[name] for name in ("pagesMatched", "pagesFitsTwo", "pagesUnknown")}, {"pagesMatched": 2, "pagesFitsTwo": 2, "pagesUnknown": 1})

    def test_of_several_entries_the_common_one_gets_a_page_that_is_alone(self):
        found = self.read(page("パン", "noun", "Pain.", kana="パン"))
        self.assertEqual((self.texts(found, "12"), self.texts(found, "13")), ([["pain"]], []))
        self.assertEqual((found.counts["pagesOfCommonWord"], found.counts["pagesFitsTwo"]), (1, 0))
        # Two are common and taught, so nothing says which.
        self.assertEqual(self.texts(self.read(page("妻", "noun", "Épouse.", kana="つま")), "16"), [])

    def test_homonyms_go_nowhere_unless_somebody_read_them(self):
        pages = page("パン", "noun", "Pain.", kana="パン"), page("パン", "noun", "Poêle.", kana="パン")
        found = self.read(*pages)
        self.assertEqual((self.texts(found, "12"), self.texts(found, "13")), ([], []))
        found = self.read(*pages, pages={("パン", "pain"): "jmdict:12", ("パン", "poêle"): None})
        self.assertEqual((self.texts(found, "12"), self.texts(found, "13")), ([["pain"]], []))
        with self.assertRaisesRegex(ValueError, "cannot be jmdict:1:"):
            self.read(*pages, pages={("パン", "pain"): "jmdict:1"})

    def test_what_another_entry_says_already_is_not_about_the_common_one(self):
        found = self.read(page("リス", "noun", "Écureuil.", kana="リス"), page("栗鼠", "noun", "Écureuil.", kana="りす"))
        self.assertEqual((self.texts(found, "14"), self.texts(found, "15")), ([], [["écureuil"]]))

    def test_class_and_usual_spelling_tell_words_in_kana_apart(self):
        found = self.read(page("この", "adj", "Ce … -ci.", kana="この"), page("くれる", "verb", "Donner.", kana="くれる"),
                          page("暮れる", "verb", "Se coucher.", kana="くれる"), page("勉強する", "verb", "Étudier.", kana="べんきょうする"))
        self.assertEqual([self.texts(found, number) for number in "45673"], [[["ce … -ci"]], [], [["donner"]], [["se coucher"]], [["étudier"]]])

    def test_the_name_of_a_letter_is_no_word_that_sounds_like_it(self):
        letters = {"categories": ["Noms des lettres grecques en japonais"]}
        found = self.read(page("フィー", "noun", "Phi.", kana="フィー", **letters), page("ファイ", "noun", "Phi.", kana="ファイ", **letters))
        self.assertEqual((self.texts(found, "10"), self.texts(found, "11")), ([], [["phi"]]))

    def test_a_french_word_turned_round_fills_only_what_has_no_page(self):
        found = self.read(page("橋", "noun", "Pont.", kana="はし"), foreign("passerelle", ("橋", "hashi", "")), foreign("baguette", ("箸", "hashi", "Couvert"), ("箸", "hashi", "Pain")),
                          foreign("étude", ("勉強", "benkyō", "")), foreign("rive", ("はし", "hashi", "")), foreign("-ette", ("勉強", "benkyō", "")), foreign("faux", ("勉強", "gakushū", "")))
        self.assertEqual([self.texts(found, number) for number in "123"], [[["pont"]], [["baguette"]], [["étude"]]])
        self.assertEqual(found.meanings("jmdict:2")[0]["notes"], ["Couvert"])
        self.assertEqual(found.counts["turnedFitsTwo"], 1)

    def test_a_gloss_says_one_thing_in_each_text(self):
        for gloss, said in {
                "Manger, prendre un repas.": (["manger", "prendre un repas"], []), "École (établissement d’enseignement).": (["école"], ["établissement d’enseignement"]),
                "Ce … dont je parle. Note d’usage : Toujours devant un nom.": (["ce … dont je parle"], ["Toujours devant un nom"]),
                "Instrument à cordes frappées, qui vient de Chine et que l’on joue assis": (["instrument à cordes frappées, qui vient de Chine et que l’on joue assis"], []),
                "Variante orthographique de 橋.": ([], []), "* On : カ (ka)": ([], []), "M. Untel": (["M. Untel"], []), "Environ 3,03 mètres": (["environ 3,03 mètres"], [])}.items():
            with self.subTest(gloss):
                self.assertEqual(french.said(gloss), said)
        self.assertEqual(french.said("Tokyo (capitale du Japon), administrativement composé de 23 arrondissements et de villes.", True),
                         (["Tokyo"], ["administrativement composé de 23 arrondissements et de villes", "capitale du Japon"]))

    def test_an_example_says_where_its_word_stands(self):
        one = {"text": "橋を渡る。", "bold_text_offsets": [[0, 1]], "translation": "Traverser le pont."}
        self.assertEqual(french.example(one), {"text": "橋を渡る。", "word": [[0, 3]], "means": "Traverser le pont."})
        for broken in ({"bold_text_offsets": []}, {"bold_text_offsets": [[3, 99]]}, {"translation": ""}):
            self.assertIsNone(french.example(one | broken))

    def test_a_reading_in_latin_letters_is_compared_without_the_length_of_its_vowels(self):
        for kana, latin in {"べんきょう": "benkyō", "がっこう": "gakkou", "しゃしん": "shashin", "コーヒー": "kōhī", "ちょっと": "chotto", "しんぶん": "shimbun", "まっちゃ": "matcha"}.items():
            self.assertEqual(french.latin(kana), french.loose(latin), kana)
        self.assertNotEqual(french.latin("はし"), french.loose("hachi"))

    def test_counts_and_version(self):
        self.assertEqual(outside_counts({"a": {"x": 100}}, {"a": {"x": 100}}), [])
        self.assertEqual(outside_counts({"a": {"x": 94}}, {"a": {"x": 100}}), ["a: x is 94 and was 100."])
        self.assertEqual((version("1.0", [{"modified": "2026-12-18"}]), version("1.0", [{}])), ("1.0+20261218", "1.0"))


if __name__ == "__main__":
    unittest.main()
