import sys
import tempfile
import unittest
from collections import defaultdict
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parents[4] / "dictionary-packs"))

import check  # noqa: E402
import dewiktionary  # noqa: E402
import falsefriends  # noqa: E402
import glosses  # noqa: E402
import pack  # noqa: E402
from names import Names, token  # noqa: E402

PINS = {f"{code}wiktionary-german.jsonl.gz": {"url": "https://example.org", "sha256": "0" * 64} for code in ("de", "en", "fr", "ru")}


def entry(name, definitions, translations=(), **more):
    """A word as rows.sqlite has it. Translations: (number, definition it repeats, language, word, tags)."""
    lemma, cls, *marks = name.split("/")
    row = {"senses": [{"glosses": [text], "sense_index": str(at)} for at, text in enumerate(definitions, 1)],
           "translations": [{"sense_index": number, "sense": said, "lang_code": code, "word": word, "tags": list(tags)}
                            for number, said, code, word, *tags in translations]}
    meant = dewiktionary.numbered(row)
    Names().define(name, meant)
    return name, {"lemma": lemma, "class": cls, "meant": meant, "gender": [m for m in marks[:1] if m in ("der", "die", "das")], **more}


class Packs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        data = mock.patch.object(pack, "DATA", self.folder)
        data.start()
        self.addCleanup(data.stop)

    def build(self, language, entries, rows=(), expressions=None, leads=None):
        """The pack from these words and rows of the French Wiktionary, with the own names of the last call."""
        words = pack.Words.__new__(pack.Words)
        words.entries = dict(entries)
        words.weight, words.german = dict.fromkeys(words.entries, 5000), set(words.entries)
        words.of_lemma, words.phrases, words.expressions = defaultdict(list), defaultdict(list), expressions or {}
        words.leads = leads or {}
        for name, one in words.entries.items():
            words.of_lemma[one["lemma"]].append(name)
        pages = {code: glosses.Pages(code) for code in ("fr", "ru")}
        for row in rows:
            cls = glosses.CLASSES[row["pos"]]
            pages["fr"].german(row, cls) if row["lang_code"] == "de" else pages["fr"].foreign(row, cls)
        names = self.folder / f"{language}.tsv.xz"
        built = pack.Pack(language, words, pages, pack.Own(names, {}))
        built.build()
        built.own.write(names)
        return built

    def texts(self, built, item):
        return [one["texts"][0]["text"] for one in (m.record() for m in built.records.get(f"de:word/{item}", []))]

    def test_an_anchor_needs_the_number_and_a_definition_that_agrees(self):
        path, way = "schmaler Streifen im Gelände", "Art und Weise, etwas zu tun"
        name, word = entry("Weg/noun/der", [path, way], [("1", path, "fr", "chemin"), ("1", way, "fr", "démarche"), ("5", way, "fr", "moyen")])
        records = [m.record() for m in self.build("fr", [(name, word)]).records["de:word/Weg/noun/der"]]
        self.assertEqual({one["texts"][0]["text"]: one.get("anchor") for one in records}, {"chemin": token(path), "démarche": None, "moyen": None})

    def test_the_sources_together_choose_the_first_meaning(self):
        hear, grasp = "akustisch wahrnehmen", "den Sinn erfassen"
        word = entry("verstehen/verb", [hear, grasp], [("1", hear, "fr", "entendre"), ("2", grasp, "fr", "entendre"), ("2", grasp, "fr", "comprendre"),
                                                      ("2", grasp, "it", "capire"), ("2", grasp, "es", "entender")])
        page = {"word": "verstehen", "pos": "verb", "lang_code": "de", "senses": [{"glosses": ["Comprendre."]}, {"glosses": ["Entendre."]}]}
        self.assertEqual(self.texts(self.build("fr", [word]), "verstehen/verb")[0], "entendre")
        self.assertEqual(self.texts(self.build("fr", [word], [page]), "verstehen/verb"), ["comprendre", "entendre"])

    def test_an_old_meaning_is_not_first_and_the_same_words_are_shown_once(self):
        word = entry("viel/adverb", ["a", "b", "c"], [(n, d, "fr", w) for n, d, w in (("1", "a", "moult"), ("2", "b", "beaucoup"), ("3", "c", "beaucoup"))])
        word[1]["meant"][0]["tags"] = ["archaic"]
        built = self.build("fr", [word])
        self.assertEqual(self.texts(built, "viel/adverb"), ["beaucoup", "moult"])

    def test_a_french_noun_has_its_article(self):
        built = self.build("fr", [entry("Schule/noun/die", ["a"], [("1", "a", "fr", "école", "feminine")])], [
            {"word": "héros", "pos": "noun", "lang_code": "fr", "tags": ["masculine"], "sounds": [{"ipa": "(h aspiré)\\e.ʁo\\"}], "translations": []}])
        self.assertEqual(built.french("école", {"feminine"}), {"text": "école", "article": "l'", "gender": "f"})
        self.assertEqual(built.french("héros", set()), {"text": "héros", "article": "le"})
        self.assertEqual(built.french("hache", {"feminine"}), {"text": "hache", "gender": "f"})
        self.assertEqual(built.french("vacances", {"feminine", "plural"}), {"text": "vacances", "article": "les", "gender": "f pl"})

    def test_an_article_comes_only_from_the_gender_of_this_very_word(self):
        rows = [{"word": word, "pos": "noun", "lang_code": "fr", "tags": tags, "translations": []}
                for word, tags in (("partie", ["feminine"]), ("dames", ["feminine", "plural"]), ("poste", ["masculine"]), ("souris", ["feminine"]), ("mois", ["masculine", "plural", "singular"]), ("moi", ["masculine"]),
                                   ("parole", ["feminine"]), ("paroles", ["feminine"]))]
        built = self.build("fr", [entry("Stelle/noun/die", ["a"], [("1", "a", "fr", "paragraphe, alinéa", "masculine")])], rows)
        self.assertEqual(built.records["de:word/Stelle/noun/die"][0].record()["texts"], [{"text": "paragraphe"}, {"text": "alinéa"}])
        self.assertEqual(built.french("partie", {"masculine"}), {"text": "partie"})
        self.assertEqual(built.french("partie", {"feminine"}), {"text": "partie", "article": "la"})
        self.assertEqual(built.french("dames", set()), {"text": "dames", "article": "les", "gender": "f pl"})
        self.assertEqual(built.french("retrouvailles", {"feminine"}), {"text": "retrouvailles", "gender": "f"})
        self.assertEqual(built.french("souris", set()), {"text": "souris", "article": "la"})
        self.assertEqual(built.french("mois", set()), {"text": "mois", "article": "le"})
        self.assertEqual(built.french("paroles", set()), {"text": "paroles", "gender": "f"})
        self.assertEqual(built.french("poste de travail", set()), {"text": "poste de travail"})

    def test_a_note_about_one_form_of_a_pronoun_is_left_out(self):
        page = {"word": "ich", "pos": "pron", "lang_code": "de", "senses": [{"glosses": ["Je (première personne du singulier au nominatif)."]}]}
        built = self.build("fr", [entry("ich/pronoun", ["a"], [("1", "a", "fr", "je")])], [page])
        self.assertNotIn("notes", built.records["de:word/ich/pronoun"][0].record())

    def test_a_verb_keeps_its_small_word(self):
        def page(word, *senses):
            return {"word": word, "pos": "verb", "lang_code": "de", "senses": [{"glosses": [text]} for text in senses]}
        words = [entry("geschehen/verb", ["a"], [("1", "a", "fr", "produire", "reflexive"), ("1", "a", "fr", "accomplir", "reflexive")]),
                 entry("kämpfen/verb", ["b"], [("1", "b", "fr", "battre")]), entry("sitzen/verb", ["c"], [("1", "c", "fr", "assis")]),
                 entry("erinnern/verb", ["d"], [("1", "d", "fr", "rappeler")]), entry("entfernen/verb", ["e"], [("1", "e", "fr", "éloigner")])]
        built = self.build("fr", words, [page("kämpfen", "Combattre, se battre."), page("sitzen", "Être assis."), page("erinnern", "Rappeler.", "Se rappeler."),
                                         page("entfernen", "Ôter.", "S’éloigner.")])
        shown = {name: [one["text"] for one in built.records[f"de:word/{name}/verb"][0].record()["texts"]] for name in ("geschehen", "kämpfen", "sitzen", "erinnern", "entfernen")}
        self.assertEqual(shown, {"geschehen": ["se produire", "s'accomplir"], "kämpfen": ["se battre"], "sitzen": ["être assis"], "erinnern": ["rappeler"],
                                 "entfernen": ["éloigner"]})

    def test_a_page_gives_words_and_an_explanation_only_where_there_is_no_word(self):
        self.assertEqual(glosses.gloss("Serrure, fermeture (d’une porte).", "fr", ["familier"]).words, ["Serrure", "fermeture"])
        self.assertTrue(glosses.gloss("Qui simplifie le travail.", "fr", []).explains)
        russian = glosses.gloss("разг. мучение, возня", "ru", [])
        self.assertEqual((russian.words, russian.labels), (["мучение", "возня"], ["colloquial"]))

    def test_what_is_no_translation_is_never_a_text(self):
        def words(text, lemma="Wort", tags=()):
            found = glosses.gloss(text, "fr", list(tags), lemma)
            return found and (found.words if not found.explains else None)
        for text, lemma in (("Sans traduction en français.", "an"), ("in Ordnung: Correcte, acceptable.", "Ordnung"), ("Note d’usage", "baff"),
                            ("Indique un mouvement d’éloignement.", "hin"), ("Qui pèse trois livres.", "dreipfündig"), ("Le fait d’être élu.", "Wahl"), ("Introduit, pour certains verbes, la cause.", "an"), ("Nom de famille.", "Herz")):
            self.assertIsNone(words(text, lemma), text)
        self.assertEqual(words("Propre. → voir sauber", "rein"), ["Propre"])
        self.assertEqual(words("Contraction de von dem: du..", "vom"), ["du"])
        self.assertEqual(words("Contraction de zu dem, donnant souvent : au (à le), à la.", "zum"), ["au", "à la"])
        self.assertEqual(words("Contraction de in dem (« dans le »), sens spatial.", "im"), ["dans le"])
        self.assertIsNone(words("Contraction de bei dem.", "beim"))
        self.assertEqual(words("(au pluriel uniquement) Vêtement, habit.", "Kleid"), ["Vêtement", "habit"])
        self.assertEqual(words("Au pluriel uniquement Vêtement.", "Kleid"), ["Vêtement"])
        self.assertEqual(words("Comparatif de weit : plus loin.", "weiter"), ["plus loin"])
        self.assertEqual(words("Pour que, afin que que.", "dass"), ["Pour que", "afin que"])
        self.assertEqual(words("Donner, offrir, etc.", "geben"), ["Donner", "offrir"])
        for text, label in (("transitif Rappeler.", "transitive"), ("Réfléchi Emprunter", "reflexive"), ("transitif provoquer", "transitive")):
            self.assertEqual(glosses.gloss(text, "fr", []).labels, [label])
        for text in ("Mot de passe", "Indiquer", "Habitant", "Caractéristique"):
            self.assertEqual(words(text), [text])
        self.assertEqual(words("Nom de famille", "Familienname"), ["Nom de famille"])
        self.assertEqual(words("Assez, suffisamment, caractérise une quantité, une mesure.", "genug"), ["Assez", "suffisamment"])

    def test_an_explanation_is_a_note_of_a_translation_and_no_meaning_alone(self):
        page = {"word": "hin", "pos": "adv", "lang_code": "de", "senses": [{"glosses": ["Indique un mouvement d’éloignement."]}]}
        self.assertEqual(self.build("fr", [entry("hin/adverb", ["in Richtung"])], [page]).records, {})
        turned = {"word": "vers", "pos": "adv", "lang_code": "fr", "translations": [{"lang_code": "de", "word": "hin"}]}
        record = self.build("fr", [entry("hin/adverb", ["in Richtung"])], [page, turned]).records["de:word/hin/adverb"][0].record()
        self.assertEqual((record["texts"], record["notes"]), ([{"text": "vers"}], ["Indique un mouvement d’éloignement"]))

    def test_two_meanings_with_one_text_never_change_their_names(self):
        def meanings(anchored=True, own=True):
            first = pack.Meaning(["Tom, Dick and Harry"], "en-wiktionary")
            return [pack.Meaning(["afar"], "de-wiktionary", "53lj2b")] * anchored + [pack.Meaning(["Afar"], "fr-wiktionary")] * own + [
                first, pack.Meaning(["Tom", "Dick and Harry"], "de-wiktionary")]
        names = self.folder / "own.tsv.xz"
        def build(some):
            own = pack.Own(names, {})
            own.name("x", some)
            own.write(names)
            return [one.record() for one in some]
        first, before = build(meanings()), names.read_bytes()
        self.assertEqual([one.get("name") for one in first], [None, "afar", "tom-dick-and-harry", "tom"])
        self.assertEqual((build(meanings()), names.read_bytes()), (first, before))
        self.assertNotIn("was", build(meanings(own=False))[0])
        self.assertNotIn("was", build(meanings(own=False))[0])
        self.assertEqual(build(meanings())[1]["name"], "afar")

    def test_older_names_stand_in_a_fixed_order(self):
        meaning = pack.Meaning(["mine"], "de-wiktionary", "sr74dh")
        meaning.split = ["=9b", "=b2", "=3f", "=9b"]
        self.assertEqual(meaning.record()["splitFrom"], ["=3f", "=9b", "=b2"])

    def test_the_oldest_name_leads_on_when_the_name_between_becomes_an_anchor(self):
        own = pack.Own(self.folder / "none", {})
        own.old["x"] = {"=1f2e3d4c5b6a": (">bazar", ""), "bazar": ("", "bazar")}
        meaning = pack.Meaning(["bazar"], "de-wiktionary", "k7q2mx")
        own.name("x", [meaning])
        self.assertEqual((sorted(meaning.was), own.new["x"]["=1f2e3d4c5b6a"]), (["=1f2e3d4c5b6a", "bazar"], (">~k7q2mx", "")))

    def test_an_own_name_stays_when_the_text_is_corrected_and_becomes_an_older_name_of_the_anchor(self):
        def page(*senses):
            return [{"word": "Kram", "pos": "noun", "lang_code": "de", "tags": ["masculine"], "senses": [{"glosses": [text]} for text in senses]}]
        word = entry("Kram/noun/der", ["wertlose Dinge"])
        self.assertEqual(self.build("fr", [word], page("Bric-à-brac, bazar.")).records["de:word/Kram/noun/der"][0].name, "bric-a-brac")
        corrected = self.build("fr", [word], page("Bazar, bric-à-brac.", "Affaires.")).records["de:word/Kram/noun/der"]
        self.assertEqual([m.name for m in corrected], ["bric-a-brac", "affaires"])
        anchored = entry("Kram/noun/der", ["wertlose Dinge"], [("1", "wertlose Dinge", "fr", "bazar"), ("1", "wertlose Dinge", "fr", "bric-à-brac")])
        first = self.build("fr", [anchored]).records["de:word/Kram/noun/der"][0].record()
        self.assertEqual((first["anchor"], first["was"]), (token("wertlose Dinge"), ["bric-a-brac"]))
        self.assertEqual(self.build("fr", [anchored]).records["de:word/Kram/noun/der"][0].record(), first)

    def test_an_english_meaning_takes_an_anchor_only_if_no_other_one_has_its_word(self):
        court, dish = "Behörde", "Speise"
        senses = [{"glosses": [text], "source": "en"} for text in ("court (of justice)", "dish (food)", "dish, course")]
        word = entry("Gericht/noun/das", [court, dish], [("1", court, "en", "court"), ("2", dish, "en", "dish")], senses=senses)
        records = [m.record() for m in self.build("en", [word]).records["de:word/Gericht/noun/das"]]
        self.assertEqual([one.get("anchor") for one in records], [token(court), None, None])
        self.assertEqual(records[0]["notes"], ["court (of justice)"])

    def test_the_name_of_a_meaning_shown_together_with_another_one_leads_on_but_is_not_the_same(self):
        senses = [{"glosses": ["but, however; really"], "source": "hand"}, {"glosses": ["foot washing"], "source": "en"},
                  {"glosses": ["foot washing", "maundy"], "source": "de"}]
        built = pack.Own(self.folder / "none", {})
        built.old["de:word/Fußwaschung/noun/die"] = {"=1f2e3d4c5b6a": ("", "foot washing maundy"), "=0f2e3d4c5b6a": ("", "but however really")}
        with mock.patch.object(pack, "Own", return_value=built):
            record = self.build("en", [entry("Fußwaschung/noun/die", ["a"], senses=senses)]).records["de:word/Fußwaschung/noun/die"][0].record()
        self.assertEqual((sorted(record["splitFrom"]), "was" in record), (["=0f2e3d4c5b6a", "=1f2e3d4c5b6a"], False))

    def test_a_word_without_a_meaning_follows_its_own_entry_to_the_usual_word(self):
        usual = entry("herausfinden/verb/sep", ["entdecken"], [("1", "entdecken", "fr", "découvrir")])
        short, other = entry("rausfinden/verb/sep", ["kurz für herausfinden"]), entry("rumfinden/verb/sep", ["etwas anderes"])
        built = self.build("fr", [usual, short, other])
        record = built.records["de:word/rausfinden/verb/sep"][0].record()
        self.assertEqual((record["texts"], record["notes"], "anchor" in record), ([{"text": "découvrir"}], ["→ herausfinden"], False))
        self.assertNotIn("de:word/rumfinden/verb/sep", built.records)
        built = self.build("fr", [usual, other], leads={"rumfinden": ["herausfinden"]})
        self.assertEqual(self.texts(built, "rumfinden/verb/sep"), ["découvrir"])

    def test_a_word_whose_page_only_names_a_synonym_follows_it(self):
        acid = {"word": "Acetylsäure", "pos": "noun", "lang_code": "de", "senses": [{"glosses": ["Synonyme de Essigsäure."]}]}
        built = self.build("fr", [entry("Essigsäure/noun/die", ["a"], [("1", "a", "fr", "acide acétique")]), entry("Acetylsäure/noun/die", ["b"])], [acid])
        record = built.records["de:word/Acetylsäure/noun/die"][0].record()
        self.assertEqual((record["texts"][0]["text"], record["notes"]), ("acide acétique", ["→ Essigsäure"]))

    def test_a_word_with_one_meaning_asks_the_entry_beside_it_if_english_says_the_same_of_both(self):
        def more(english):
            return [{"glosses": [english], "source": "en"}]
        adverb = entry("mehr/adverb", ["in höherem Maß"], [("1", "in höherem Maß", "fr", "davantage")], senses=more("more"))
        pronoun = entry("mehr/pronoun", ["eine größere Menge"], [("1", "eine größere Menge", "fr", "plus")], senses=more("more"))
        records = [m.record() for m in self.build("fr", [adverb, pronoun]).records["de:word/mehr/adverb"]]
        self.assertEqual([(one["texts"][0]["text"], "anchor" in one) for one in records], [("davantage", True), ("plus", False)])
        pronoun[1]["senses"] = more("sea")
        self.assertEqual(self.texts(self.build("fr", [adverb, pronoun]), "mehr/adverb"), ["davantage"])

    def test_a_reader_can_choose_only_among_the_meanings_of_the_sources(self):
        word = entry("Schloss/noun/das", ["a", "b"], [("1", "a", "fr", "serrure"), ("2", "b", "fr", "château")])
        order = self.folder / "fr-order.tsv"
        order.write_text("de:word/Schloss/noun/das\tchâteau\tplus courant\n", encoding="utf-8")
        self.assertEqual(self.texts(self.build("fr", [word]), "Schloss/noun/das"), ["château", "serrure"])
        order.write_text("de:word/Schloss/noun/das\tpalais\tplus courant\n", encoding="utf-8")
        with self.assertRaises(SystemExit):
            self.build("fr", [word])

    def test_the_file_is_a_valid_pack_and_the_same_every_time(self):
        texts = self.folder / "fr-texts.json"
        texts.write_text('{"case.dat": "datif"}', encoding="utf-8")
        built = self.build("fr", [entry("Tisch/noun/der", ["ein Möbel"], [("1", "ein Möbel", "fr", "table", "feminine")])],
                           expressions={"es gibt": {"glosses": ["there is"], "source": "en"}})
        files = [self.folder / "one.sqlite", self.folder / "two.sqlite"]
        for file in files:
            built.write(file, "1", PINS)
        lines, valid = check.run(files[0], None)
        self.assertTrue(valid, lines)
        self.assertEqual(*(file.read_bytes() for file in files))


class FrenchFriends(unittest.TestCase):
    def found(self, *entries):
        rows = sorted((name, *name.split("/")[:2], [[text] for text in texts], texts, 9000) for name, *texts in entries)
        return {f["id"]: (f["word"], f["means"]) for f in falsefriends.find(rows, lambda *_: True, "fr")}

    def test_a_look_alike_is_a_false_friend_only_if_the_word_never_means_it(self):
        self.assertEqual(self.found(("Figur/noun/die", "silhouette"), ("Gesicht/noun/das", "visage, figure")), {"Figur/noun/die": ("figure", "visage")})
        self.assertEqual(self.found(("Figur/noun/die", "silhouette", "figure"), ("Gesicht/noun/das", "visage, figure")), {})
        self.assertEqual(self.found(("blamieren/verb", "ridiculiser"), ("tadeln/verb", "blâmer, réprimander")), {"blamieren/verb": ("blâmer", "réprimander")})


if __name__ == "__main__":
    unittest.main()
