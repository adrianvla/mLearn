import json
import lzma
import re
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

    def build(self, language, entries, rows=(), expressions=None, leads=None, phrases=None):
        """The pack from these words and rows of the French Wiktionary, with the own names of the last call."""
        words = pack.Words.__new__(pack.Words)
        words.entries = dict(entries)
        words.weight, words.german = dict.fromkeys(words.entries, 5000), set(words.entries)
        words.of_lemma, words.phrases, words.expressions = defaultdict(list), phrases or {}, expressions or {}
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

    def test_the_article_has_its_feminine_and_plural_from_the_pages_that_name_die(self):
        rows = [{"word": word, "pos": "article", "lang_code": "fr", "tags": tags, "translations": [{"lang_code": "de", "word": "die"}]}
                for word, tags in (("les", ["plural"]), ("la", ["feminine"]))]
        built = self.build("fr", [entry("der/article", ["a"], [("1", "a", "fr", "le")]), entry("ein/article", ["a"], [("1", "a", "fr", "un")])], rows)
        texts = [built.records[f"de:word/{item}"][0].record()["texts"] for item in ("der/article", "ein/article")]
        self.assertEqual(texts, [[{"text": "le"}, {"text": "la"}, {"text": "les", "gender": "pl"}], [{"text": "un"}]])

    def test_a_bracket_in_a_remark_is_no_note_of_the_word(self):
        zu = glosses.gloss("Pour, devant un verbe à l’infinitif employé seul ; cet infinitif devient un substantif (dont le genre est neutre) en prenant une majuscule.", "fr", [])
        self.assertEqual((zu.words, zu.notes), (["Pour"], []))
        self.assertEqual(glosses.gloss("Serrure (d’une porte), exprime une fermeture.", "fr", []).notes, ["d’une porte"])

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
        self.assertEqual(glosses.gloss("sens", "fr", []).words, ["sens"])
        for text, lemma in (("Sans traduction en français.", "an"), ("Autres sens.", "um"), ("Définition manquante ou à compléter.", "Anbetracht"),
                            ("in Ordnung: Correcte, acceptable.", "Ordnung"), ("Note d’usage", "baff"),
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
        turned = {"word": "vers", "pos": "adv", "lang_code": "fr", "translations": [{"lang_code": "de", "word": word} for word in ("hin", "nach", "gegen")]}
        record = self.build("fr", [entry("hin/adverb", ["in Richtung"])], [page, turned]).records["de:word/hin/adverb"][0].record()
        self.assertEqual((record["texts"], record["notes"]), ([{"text": "vers"}], ["Indique un mouvement d’éloignement"]))

    def unkept(self, names, some):
        own = pack.Own(names, {})
        own.name("x", some)
        return own.unkept()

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
        self.assertEqual([self.unkept(names, meanings(own=own)) for own in (True, False)], [0, 0])
        self.assertEqual(self.unkept(self.folder / "none", meanings()), 4)
        self.assertEqual([one.get("name") for one in first], ["afar", "afar-2", "tom-dick-and-harry", "tom"])
        self.assertEqual((build(meanings()), names.read_bytes()), (first, before))
        self.assertNotIn("was", build(meanings(own=False))[0])
        self.assertNotIn("was", build(meanings(own=False))[0])
        self.assertEqual(build(meanings())[1]["name"], "afar-2")

    def test_older_names_stand_in_a_fixed_order(self):
        meaning = pack.Meaning(["mine"], "de-wiktionary", "sr74dh")
        meaning.split = ["c", "b", "a", "c"]
        self.assertEqual(meaning.record()["splitFrom"], ["a", "b", "c"])

    def test_an_older_name_stays_one_when_its_meaning_gets_an_anchor(self):
        own = pack.Own(self.folder / "none", {})
        own.old["x"] = {"kram": (">bazar", ""), "bazar": ("", "bazar")}
        meaning = pack.Meaning(["bazar"], "de-wiktionary", "k7q2mx")
        own.name("x", [meaning])
        self.assertEqual((meaning.name, meaning.was, own.new["x"]["kram"]), ("bazar", ["kram"], (">bazar", "")))

    def test_a_name_stays_when_the_text_is_corrected_and_when_an_anchor_comes(self):
        def page(*senses):
            return [{"word": "Kram", "pos": "noun", "lang_code": "de", "tags": ["masculine"], "senses": [{"glosses": [text]} for text in senses]}]
        word = entry("Kram/noun/der", ["wertlose Dinge"])
        self.assertEqual(self.build("fr", [word], page("Bric-à-brac, bazar.")).records["de:word/Kram/noun/der"][0].name, "bric-a-brac")
        corrected = self.build("fr", [word], page("Bazar, bric-à-brac.", "Affaires.")).records["de:word/Kram/noun/der"]
        self.assertEqual([m.name for m in corrected], ["bric-a-brac", "affaires"])
        anchored = entry("Kram/noun/der", ["wertlose Dinge"], [("1", "wertlose Dinge", "fr", "bazar"), ("1", "wertlose Dinge", "fr", "bric-à-brac")])
        first = self.build("fr", [anchored]).records["de:word/Kram/noun/der"][0].record()
        self.assertEqual((first["anchor"], first["name"], "was" in first), (token("wertlose Dinge"), "bric-a-brac", False))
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
        built.old["de:word/Fußwaschung/noun/die"] = {"maundy": ("", "foot washing maundy"), "but": ("", "but however really")}
        with mock.patch.object(pack, "Own", return_value=built):
            record = self.build("en", [entry("Fußwaschung/noun/die", ["a"], senses=senses)]).records["de:word/Fußwaschung/noun/die"][0].record()
        self.assertEqual((sorted(record["splitFrom"]), "was" in record), (["but", "maundy"], False))

    def test_a_name_is_not_lost_when_its_meaning_has_fewer_or_more_words(self):
        names = self.folder / "own.tsv.xz"
        def build(*some, older="x\tentretenir\t\tentretenir le soigner transitif\n"):
            with lzma.open(names, "wt", encoding="utf-8") as out:
                out.write(older)
            own = pack.Own(names, {})
            meanings = [pack.Meaning(texts, "fr-wiktionary", anchor) for texts, anchor in some]
            own.name("x", meanings)
            return [one.record() for one in meanings], own.new["x"]
        def names_of(record):
            return record["name"], record.get("was"), record.get("splitFrom")
        self.assertEqual(names_of(build((["entretenir"], None))[0][0]), ("entretenir", None, None))
        self.assertEqual(names_of(build((["entretenir", "nourrir", "garder"], None))[0][0]), ("entretenir-2", None, ["entretenir"]))
        self.assertEqual(names_of(build((["soigner", "entretenir"], "k7q2mx"))[0][0]), ("soigner", None, ["entretenir"]))
        self.assertEqual(build((["attendre"], None))[1]["entretenir"][0], "-")
        lost = "x\tentretenir\t-\tentretenir le soigner transitif\nx\tentretenir-2\t\tentretenir\n"
        self.assertEqual(names_of(build((["entretenir"], None), older=lost)[0][0]), ("entretenir-2", ["entretenir"], None))

    def test_an_expression_keeps_its_english_name_beside_the_translations_of_german_wiktionary(self):
        name = "auf dem absteigenden Ast sein"
        own, theirs = "to go south, to take a turn for the worse", ["be headed south", "go south, really"]
        phrases = {name: [{"tags": [], "region": [], "en": [[word, True, []] for word in theirs]}]}

        def meanings(*glosses):
            built = self.build("en", [], expressions={name: {"glosses": list(glosses), "source": "en"}}, phrases=phrases)
            return [(one["name"], one["source"], one.get("splitFrom")) for one in (m.record() for m in built.records[f"de:expression/{name}"])]
        before = meanings(own)
        self.assertEqual([source for _, source, _ in before], ["en-wiktionary", "de-wiktionary"])
        self.assertEqual(meanings(*theirs, own), before)
        self.assertEqual([one[:2] for one in meanings(*theirs)], [one[:2] for one in before[1:]])

    def test_an_expression_loses_no_english_text_that_only_looks_like_a_translation(self):
        def texts(gloss, word, is_sure):
            phrases = {"Armer Ritter": [{"tags": [], "region": [], "en": [[word, is_sure, []]]}]}
            built = self.build("en", [], expressions={"Armer Ritter": {"glosses": [gloss], "source": "en"}}, phrases=phrases)
            return [m.texts for m in built.records["de:expression/Armer Ritter"]]
        self.assertEqual(texts("French toast", "french toast", True), [["French toast"], ["french toast"]])
        self.assertEqual(texts("french toast", "french toast", False), [["french toast"]])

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

    @staticmethod
    def page(word, pos, *senses, tags=()):
        """A page of the French Wiktionary about a German word. A sense: its text, or (text, tag, ...)."""
        rows = [(one, ()) if isinstance(one, str) else (one[0], one[1:]) for one in senses]
        return {"word": word, "pos": pos, "lang_code": "de", "tags": list(tags), "senses": [{"glosses": [text], "tags": list(said)} for text, said in rows]}

    def test_a_note_stays_only_with_a_word_that_the_page_uses_once(self):
        fall, sink = "sich nach unten bewegen", "eine Klinge ziehen"
        word = entry("fallen/verb", [fall, sink], [("1", fall, "fr", "tomber"), ("2", sink, "fr", "dégainer")])
        records = self.build("fr", [word], [self.page("fallen", "verb", "Tomber.", "Tomber (mourir au combat).", "Dégainer (une arme).")]).records["de:word/fallen/verb"]
        self.assertEqual({m.texts[0]: m.notes for m in records}, {"tomber": [], "dégainer": ["une arme"]})

    def test_a_label_of_one_use_is_no_label_of_the_word(self):
        word = entry("Stein/noun/der", ["Material", "Körper"], [("1", "Material", "fr", "pierre"), ("2", "Körper", "fr", "pierre")])
        word[1]["meant"][0]["tags"] = ["singular-only"]
        self.assertEqual([m.labels for m in self.build("fr", [word]).records["de:word/Stein/noun/der"]], [[]])

    def test_one_source_alone_does_not_make_a_widely_translated_meaning_colloquial(self):
        def labels(languages, english=()):
            word = entry("Auto/noun/das", ["Automobil"], [("1", "Automobil", "fr", "voiture")], senses=[{"glosses": ["car"], "source": "en", "tags": list(english)}])
            word[1]["meant"][0].update(tags=["colloquial"], languages=languages)
            return self.build("fr", [word], [self.page("Auto", "noun", "Voiture.")]).records["de:word/Auto/noun/das"][0].labels
        self.assertEqual((labels(90), labels(3), labels(90, ["colloquial"])), ([], ["colloquial"], ["colloquial"]))

    def test_a_reflexive_verb_keeps_se_and_a_transitive_one_never_gets_it(self):
        sit, scare = "in eine sitzende Position bringen", "jemandem Angst machen"
        words = [entry("setzen/verb", [sit, "sich hinsetzen"], [("1", sit, "fr", "asseoir"), ("2", "sich hinsetzen", "fr", "asseoir")]),
                 entry("erschrecken/verb", [scare], [("1", scare, "fr", "effrayer")])]
        words[0][1]["meant"][1]["tags"], words[1][1]["meant"][0]["tags"] = ["reflexive"], ["transitive"]
        turned = {"word": "effrayer", "pos": "verb", "lang_code": "fr", "translations": [{"lang_code": "de", "word": "erschrecken"}]}
        built = self.build("fr", words, [self.page("setzen", "verb", "Asseoir.", ("S’asseoir.", "reflexive")), self.page("erschrecken", "verb", "S’effrayer."), turned])
        self.assertEqual([(m.texts, m.labels) for m in built.records["de:word/setzen/verb"]], [(["asseoir"], []), (["s’asseoir"], ["reflexive"])])
        self.assertIn(["effrayer"], [m.texts for m in built.records["de:word/erschrecken/verb"]])

    def test_a_word_turned_round_fills_only_if_the_link_is_strong(self):
        def turned(word, *targets):
            return {"word": word, "pos": "noun", "lang_code": "fr", "translations": [{"lang_code": "de", "word": target, "sense": str(at)} for at, target in enumerate(targets)]}
        rows = [turned("hiérarque", "Boss"), turned("lord", "Lord"), turned("maison", "Haus", "Heim", "Hütte"), turned("déjà", "schon", "bereits", "längst", "noch", "eben", "nochmal")]
        built = self.build("fr", [entry(f"{word}/noun/der", ["a"]) for word in ("Boss", "Lord", "Heim", "nochmal")], rows)
        self.assertEqual({item.split("/")[1]: m[0].texts for item, m in built.records.items()}, {"Lord": ["lord"], "Heim": ["maison"]})

    def test_a_word_that_page_and_dictionary_both_give_is_added_behind(self):
        news = "Mitteilung"
        turned = {"word": "nouvelle", "pos": "noun", "lang_code": "fr", "translations": [{"lang_code": "de", "word": "Nachricht"}]}
        word = entry("Nachricht/noun/die", [news], [("1", news, "fr", "information")])
        self.assertEqual(self.build("fr", [word], [self.page("Nachricht", "noun", "Nouvelle, renseignement, information."), turned]).records["de:word/Nachricht/noun/die"][0].texts,
                         ["information", "nouvelle"])

    def test_a_coarse_word_stands_behind_and_has_its_label(self):
        def french(word, *labels):
            return {"word": word, "pos": "verb", "lang_code": "fr", "senses": [{"glosses": ["a"], "tags": list(labels)}], "translations": []}
        words = [entry("fassen/verb", ["a"], [("1", "a", "fr", "choper"), ("1", "a", "fr", "attraper")]), entry("klauen/verb", ["b"], [("1", "b", "fr", "choper")])]
        built = self.build("fr", words, [french("choper", "slang"), french("attraper")])
        self.assertEqual([(m.texts, m.labels) for item in ("fassen", "klauen") for m in built.records[f"de:word/{item}/verb"]],
                         [(["attraper", "choper"], []), (["choper"], ["slang"])])

    def test_a_french_noun_for_both_takes_the_gender_of_a_german_man(self):
        both = {"word": "partenaire", "pos": "noun", "lang_code": "fr", "tags": ["masculine", "feminine"], "translations": []}
        built = self.build("fr", [], [both])
        self.assertEqual(built.french("partenaire", set(), ["der"]), {"text": "partenaire", "article": "le"})
        self.assertEqual(built.french("partenaire", set(), ["die"]), {"text": "partenaire"})

    def test_a_row_of_a_reader_means_its_very_text(self):
        turned = {"word": "du tout", "pos": "adv", "lang_code": "fr", "translations": [{"lang_code": "de", "word": "gar"}]}
        (self.folder / "fr-order.tsv").write_text("de:word/gar/adverb\tdu tout\tgar nicht\n", encoding="utf-8")
        built = self.build("fr", [entry("gar/adverb", ["a"], [("1", "a", "fr", "tout")])], [turned])
        self.assertEqual(self.texts(built, "gar/adverb"), ["du tout", "tout"])

    def test_a_reader_reaches_every_meaning_of_a_source_also_behind_the_limit(self):
        many = [f"Sinn {at}" for at in range(30)]
        word = entry("abnehmen/verb", many, [(str(at), text, "fr", f"mot{at}") for at, text in enumerate(many, 1)])
        turned = {"word": "maigrir", "pos": "verb", "lang_code": "fr", "translations": [{"lang_code": "de", "word": "abnehmen"}]}
        order = self.folder / "fr-order.tsv"
        for wanted in ("mot29", "maigrir"):
            order.write_text(f"de:word/abnehmen/verb\t{wanted}\tcourant\n", encoding="utf-8")
            texts = self.texts(self.build("fr", [word], [turned]), "abnehmen/verb")
            self.assertEqual((texts[0], len(texts)), (wanted, pack.MAX_MEANINGS))

    def test_a_contraction_has_only_a_meaning_that_stands_for_both_its_parts(self):
        rows = [self.page("am", "prep", "Le, introduit la date.", "employé, avec la forme substantivée du verbe, pour exprimer une action en cours:."),
                self.page("vom", "prep", "Contraction de von dem: du..")]
        built = self.build("fr", [entry("am/contraction", []), entry("vom/contraction", [])], rows)
        self.assertEqual({item: m[0].texts for item, m in built.records.items()}, {"de:word/vom/contraction": ["du"]})

    def test_a_use_of_a_number_is_no_meaning_of_it(self):
        page = self.page("acht", "num", "Huit (8).", "Huit heures.", "Âgé de huit ans.", "Multitude.")
        self.assertEqual(self.texts(self.build("fr", [entry("acht/numeral", ["a"], [("1", "a", "fr", "huit")])], [page]), "acht/numeral"), ["huit", "multitude"])

    def test_a_word_is_not_old_where_another_source_knows_it_as_usual(self):
        def labels(*english):
            word = entry("Spital/noun/das", ["Krankenhaus"], [("1", "Krankenhaus", "fr", "hôpital")], senses=[{"glosses": ["hospital"], "source": "en", **one} for one in english])
            word[1]["meant"][0].update(tags=["archaic"], region=["AT", "CH"])
            return self.build("fr", [word]).records["de:word/Spital/noun/das"][0].labels
        self.assertEqual(labels({"region": ["CH"]}), [])
        self.assertEqual(labels({"region": ["DE-N"]}), ["archaic"])
        self.assertEqual(labels({"region": ["CH"], "tags": ["dated"]}), ["archaic"])

    def test_a_common_word_filed_as_a_name_is_a_meaning_and_a_name_of_another_gender_is_not(self):
        franc = {"word": "franc suisse", "pos": "noun", "lang_code": "fr", "tags": ["masculine"], "translations": []}
        rows = [self.page("Franken", "name", "Franconie.", tags=["neuter"]), self.page("Franken", "name", "Franc Suisse."), franc]
        record = [m.record()["texts"] for m in self.build("fr", [entry("Franken/noun/der", ["a"])], rows).records["de:word/Franken/noun/der"]]
        self.assertEqual(record, [[{"text": "franc suisse", "article": "le"}]])
        self.assertEqual(self.texts(self.build("fr", [entry("Franken/noun/der", ["a"])], rows[:1]), "Franken/noun/der"), ["Franconie"])

    def test_a_misspelt_text_is_left_out_only_beside_another_one(self):
        known = [{"word": word, "pos": "verb", "lang_code": "fr", "translations": []} for word in ("attraper", "être", "quelconque", "boîte", "casser", "au-dessus")]
        pages = [self.page(f"wort{at}", "verb", f"{word}.") for word in ("Attraper", "Être", "Quelconque", "Boîte", "Casser", "Au-dessus") for at in range(9)]
        built = self.build("fr", [], known + pages)
        for text, wrong in (("attrapper", True), ("etre", True), ("quelquonque", True), ("au dessus", True), ("d’la s’cousse", True),
                            ("attraper", False), ("boite", False), ("caser", False), ("assentiment", False), ("cassé", False)):
            self.assertEqual(built.misspelt(text), wrong, text)
        words = [entry("fangen/verb", ["a"], [("1", "a", "fr", "attrapper"), ("1", "a", "fr", "saisir")]), entry("packen/verb", ["b"], [("1", "b", "fr", "attrapper")])]
        built = self.build("fr", words, known + pages)
        self.assertEqual([built.records[f"de:word/{word}/verb"][0].texts for word in ("fangen", "packen")], [["saisir"], ["attrapper"]])

    def test_a_woman_is_not_named_by_the_word_for_a_man(self):
        def texts(*others):
            word = entry("Lehrerin/noun/die", ["a"], [("1", "a", "fr", "maître", "masculine"), ("1", "a", "fr", "enseignante", "feminine")])
            return self.build("fr", [word, *others]).records["de:word/Lehrerin/noun/die"][0].texts
        self.assertEqual(texts(entry("Lehrer/noun/der", ["b"])), ["enseignante"])
        self.assertEqual(texts(), ["maître", "enseignante"])

    def test_a_tag_behind_several_words_does_not_drop_the_first(self):
        word = entry("Bus/noun/der", ["a"], [("1", "a", "fr", "bus, baby-car", "Neukaledonien veraltend"), ("1", "a", "fr", "car", "Réunion")])
        self.assertEqual(self.build("fr", [word]).records["de:word/Bus/noun/der"][0].texts, ["bus"])

    def test_a_familiar_word_beside_a_neutral_one_is_named_in_a_note(self):
        (self.folder / "fr-texts.json").write_text('{"label.colloquial": "familier"}', encoding="utf-8")
        gosse = {"word": "gosse", "pos": "noun", "lang_code": "fr", "senses": [{"glosses": ["Enfant."], "tags": ["familiar"]}], "translations": []}
        word = entry("Kind/noun/das", ["a"], [("1", "a", "fr", "enfant"), ("1", "a", "fr", "gosse")])
        record = self.build("fr", [word], [gosse]).records["de:word/Kind/noun/das"][0].record()
        self.assertEqual((record["notes"], "labels" in record), (["gosse : familier"], False))
        familiar, neutral, old = gosse["senses"][0], {"glosses": ["Garçon."]}, {"glosses": ["Valet."], "tags": ["dated"]}
        for change, named in (({"pos": "verb"}, False), ({"senses": [familiar, neutral, old, old]}, True),
                              ({"senses": [old, familiar]}, False), ({"senses": [familiar, neutral, neutral]}, False)):
            record = self.build("fr", [word], [{**gosse, **change}]).records["de:word/Kind/noun/das"][0].record()
            self.assertEqual("notes" in record, named, change)

    def test_a_reader_takes_back_the_anchor_of_a_text_at_the_wrong_definition(self):
        calm, mood = "gelassene Haltung", "gute Laune"
        word = entry("Humor/noun/der", [calm, mood], [("1", calm, "fr", "humeur"), ("1", calm, "en", "humour"), ("2", mood, "fr", "bonne humeur")])
        rows = self.folder / "fr-anchors.tsv"
        rows.write_text(f"de:word/Humor/noun/der\t{token(calm)}\thumeur\tnot a mood\n", encoding="utf-8")
        records = {m.record()["texts"][0]["text"]: m.record() for m in self.build("fr", [word]).records["de:word/Humor/noun/der"]}
        self.assertEqual((records["humeur"]["name"], "anchor" in records["humeur"], records["bonne humeur"]["anchor"]), ("humeur", False, token(mood)))
        self.assertEqual(self.build("en", [word]).records["de:word/Humor/noun/der"][0].anchor, token(calm))
        for wrong in (f"{token(calm)}\tcaprice", "aaaaaa\thumeur"):
            rows.write_text(f"de:word/Humor/noun/der\t{wrong}\tnot a mood\n", encoding="utf-8")
            with self.assertRaises(SystemExit):
                self.build("fr", [word])

    def test_a_row_for_something_that_is_gone_stops_the_build_and_names_it(self):
        word = entry("Hund/noun/der", ["a"], [("1", "a", "fr", "chien")])
        for file, row, named in (("order", "de:word/Katze/noun/die\tchat\tb", "de:word/Katze/noun/die"), ("order", "de:word/Hund/noun/der\tcabot\tb", "cabot"),
                                 ("friends", "de:word/Katze/noun/die\t-\t-\tb", "de:word/Katze/noun/die"), ("friends", "de:word/Katze/noun/die\tchat\tb\tc", "de:word/Katze/noun/die"),
                                 ("anchors", "de:word/Katze/noun/die\taaaaaa\tchat\tb", "de:word/Katze/noun/die"), ("spelling", "chein\twrong\tb", "chein")):
            path = self.folder / f"fr-{file}.tsv"
            path.write_text(row + "\n", encoding="utf-8")
            with self.assertRaises(SystemExit) as stopped:
                self.build("fr", [word])
            self.assertIn(named, str(stopped.exception))
            path.unlink()

    def test_the_last_of_several_rows_of_a_reader_stands_first(self):
        word = entry("vor/preposition", ["a", "b", "c"], [("1", "a", "fr", "de"), ("2", "b", "fr", "devant"), ("3", "c", "fr", "avant")])
        (self.folder / "fr-order.tsv").write_text("de:word/vor/preposition\tdevant\tb\nde:word/vor/preposition\tavant\tc\n", encoding="utf-8")
        self.assertEqual(self.texts(self.build("fr", [word]), "vor/preposition"), ["avant", "devant", "de"])

    def test_a_word_said_elsewhere_never_pushes_the_usual_one_from_its_place(self):
        word = entry("möglicherweise/adverb", ["a"], [("1", "a", "fr", "éventuellement"), ("1", "a", "fr", "possiblement", "Canada")])
        page = self.page("möglicherweise", "adv", "Possiblement, peut-être.")
        texts = [m.texts for m in self.build("fr", [word], [page]).records["de:word/möglicherweise/adverb"]]
        self.assertEqual(texts, [["éventuellement"], ["possiblement", "peut-être"]])

    def test_a_word_said_in_switzerland_is_not_said_elsewhere(self):
        def texts(tag):
            word = entry("neunzig/numeral", ["a"], [("1", "a", "fr", "quatre-vingt-dix"), ("1", "a", "fr", "nonante", tag)])
            return self.build("fr", [word]).records["de:word/neunzig/numeral"][0].texts
        self.assertEqual((texts("Swiss Standard German Belgien"), texts("Belgien")), (["quatre-vingt-dix", "nonante"], ["quatre-vingt-dix"]))

    def test_a_word_said_in_switzerland_stays_behind_the_one_said_everywhere(self):
        word = entry("Föhn/noun/der", ["Wind", "Haartrockner"], [("1", "Wind", "fr", "foehn"), ("2", "Haartrockner", "fr", "sèche-cheveux"),
                                                                  ("2", "Haartrockner", "fr", "foehn", "regional", "Schweiz")])
        built = self.build("fr", [word], [self.page("Föhn", "noun", "Foehn.", "Sèche-cheveux.")])
        self.assertEqual([m.texts for m in built.records["de:word/Föhn/noun/der"]], [["foehn"], ["sèche-cheveux", "foehn"]])

    def test_a_word_said_elsewhere_stays_if_no_word_is_surely_said_everywhere(self):
        word = entry("Bus/noun/der", ["a"], [("1", "a", "fr", "bus, baby-car", "Neukaledonien"), ("1", "a", "fr", "car", "Réunion")])
        page = self.page("Bus", "noun", "Bus, autobus.", "Autocar, car.")
        self.assertEqual(self.build("fr", [word], [page]).records["de:word/Bus/noun/der"][0].texts[:2], ["bus", "car"])

    def test_an_anchor_taken_back_leaves_the_name_as_it_is(self):
        duty = "Pflicht, etwas zu tun"
        word = entry("Schuld/noun/die", [duty], [("1", duty, "en", "guilt")], senses=[{"glosses": ["guilt"], "source": "en"}])
        (self.folder / "en-anchors.tsv").write_text(f"de:word/Schuld/noun/die\t{token(duty)}\tguilt\ta duty\n", encoding="utf-8")
        def names():
            return [(m.name, m.anchor, m.was) for m in self.build("en", [word]).records["de:word/Schuld/noun/die"]]
        rows = self.folder / "en-anchors.tsv"
        taken_back = rows.read_text(encoding="utf-8")
        rows.unlink()
        self.assertEqual(names(), [("guilt", token(duty), [])])
        rows.write_text(taken_back, encoding="utf-8")
        self.assertEqual(names(), [("guilt", None, [])])

    def test_an_anchor_taken_back_makes_no_new_match(self):
        discuss, consider = "erörtern, diskutieren", "etwas als etwas einschätzen"
        word = entry("betrachten/verb", [discuss, consider], [("1", discuss, "en", "regard"), ("2", consider, "en", "regard")],
                     senses=[{"glosses": ["to regard, look upon"], "source": "en"}])

        def anchors():
            return [m.anchor for m in self.build("en", [word]).records["de:word/betrachten/verb"]]
        before = anchors()
        (self.folder / "en-anchors.tsv").write_text(f"de:word/betrachten/verb\t{token(discuss)}\tregard\tto discuss\n", encoding="utf-8")
        self.assertEqual((before, anchors()), ([None], [None]))

    def test_a_usual_word_does_not_get_the_anchor_of_a_special_meaning_with_the_same_word(self):
        animal, gym, chess = "ein Haustier, das Hauspferd", "ein Sportgerät im Turnsport", "eine Schachfigur, der Springer"
        senses = [{"glosses": ["horse"], "source": "en"}]
        special = [("2", gym, "en", "horse"), ("2", gym, "en", "vaulting horse")]
        for beside, anchor in (([("1", animal, "en", "horse")], None), ([("3", chess, "en", "horse")], None), ([], token(gym))):
            word = entry("Pferd/noun/das", [animal, gym, chess], [*beside, *special], senses=senses)
            with self.subTest(anchor):
                records = [m.record() for m in self.build("en", [word]).records["de:word/Pferd/noun/das"]]
                self.assertEqual([one.get("anchor") for one in records], [anchor])
                self.assertEqual([text["text"] for text in records[0]["texts"]], ["horse", "vaulting horse"])

    def test_a_gloss_that_says_several_things_is_taken_apart(self):
        for gloss, texts, notes in (
                ("peanuts; a low, minuscule price", ["peanuts", "a low, minuscule price"], []),
                ("ladies and gentlemen; used to address a group", ["ladies and gentlemen"], ["used to address a group"]),
                ("Indicating that something has ended; end of story", ["end of story"], ["Indicating that something has ended"]),
                ("used to greet; used to say goodbye", ["used to greet"], ["used to say goodbye"]),
                ("to be serious (meaning it (or planning it); not jocular) now", ["to be serious now"], ["meaning it (or planning it); not jocular"]),
                ("court (of justice); tribunal", ["court (of justice)", "tribunal"], []),
                ("open (never closed; rest", ["open (never closed", "rest"], [])):
            with self.subTest(gloss):
                self.assertEqual(pack.apart(gloss), (texts, notes))
        senses = [{"glosses": ["courage; guts; balls", "nerve"], "source": "en"}]
        meaning = self.build("en", [entry("Mumm/noun/der", ["a"], senses=senses)]).records["de:word/Mumm/noun/der"][0].record()
        self.assertEqual([one["text"] for one in meaning["texts"]], ["courage", "guts", "balls", "nerve"])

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
        self.assertIn(" 2.0, ", lines[0])
        dated = {name: {**pin, "sha256": str(at) * 64, "modified": f"2026-12-{10 + at}", "retrieved": "2026-12-25"} for at, (name, pin) in enumerate(PINS.items())}
        built.write(self.folder / "dated.sqlite", "1", dated)
        lines, valid = check.run(self.folder / "dated.sqlite", None)
        self.assertTrue(valid, lines)
        self.assertRegex(lines[0], r" 2\.0\+202612\d\d, ")
        self.assertEqual(*(file.read_bytes() for file in files))


class Texts(unittest.TestCase):
    def test_a_translation_has_every_text_of_the_package(self):
        root = Path(__file__).resolve().parents[4]
        source = (root / "language-plugins/german/src/texts.rs").read_text(encoding="utf-8")
        count, rows = re.search(r"pub const ENGLISH: \[\(&str, &str\); (\d+)\] = \[(.*?)\n\];", source, re.DOTALL).groups()
        names = set(re.findall(r'\(\s*"([^"]+)",\s*"', rows))
        self.assertEqual(len(names), int(count))
        for language in ("fr", "ru"):
            texts = json.loads((root / f"dictionary-packs/german/{language}-texts.json").read_text(encoding="utf-8"))
            self.assertEqual(names - texts.keys(), set(), language)


class FrenchFriends(unittest.TestCase):
    def found(self, *entries):
        rows = sorted((name, *name.split("/")[:2], [[text] for text in texts], texts, 9000) for name, *texts in entries)
        return {f["id"]: (f["word"], f["means"]) for f in falsefriends.find(rows, lambda *_: True, "fr")}

    def test_a_look_alike_is_a_false_friend_only_if_the_word_never_means_it(self):
        self.assertEqual(self.found(("Figur/noun/die", "silhouette"), ("Gesicht/noun/das", "visage, figure")), {"Figur/noun/die": ("figure", "visage")})
        self.assertEqual(self.found(("Figur/noun/die", "silhouette", "figure"), ("Gesicht/noun/das", "visage, figure")), {})
        self.assertEqual(self.found(("blamieren/verb", "ridiculiser"), ("tadeln/verb", "blâmer, réprimander")), {"blamieren/verb": ("blâmer", "réprimander")})

    def test_a_twin_with_the_same_spelling_does_not_hide_a_false_friend(self):
        page = ["jupe", "rock", "université", "uni"]
        def found(ours, theirs, says):
            rows = [("X/noun/der/~a", "X", "noun", [ours], page, 9000), ("X/noun/der/~b", "X", "noun", [theirs], page, 900)]
            rows = [(name, theirs[0].capitalize(), *rest) for name, _, *rest in rows]
            return {f["id"]: (f["word"], f["means"]) for f in falsefriends.find(rows, lambda *_: True, "fr", lambda *_: says)}
        self.assertEqual(found(["jupe"], ["rock"], "style de musique"), {"X/noun/der/~a": ("rock", "style de musique")})
        self.assertEqual(found(["université"], ["uni"], "université"), {})

    def test_a_long_explanation_is_cut_at_a_clause(self):
        said = {("dose", "noun"): "Quantité et proportion déterminées des ingrédients qui entrent dans la composition d’un remède.",
                ("art", "noun"): "Création.", ("long", "noun"): "Un " + "très " * 30 + "long texte."}
        pages = glosses.Pages("fr")
        pages.own = {word: ([text], []) for word, text in said.items()}
        pages.written = {word for word, _ in said}
        one = mock.Mock(language="fr", pages={"fr": pages}, cased=lambda text, _: text[:1].lower() + text[1:])
        self.assertEqual([pack.Pack.explained(one, word, "noun") for word in ("dose", "art", "long")],
                         ["quantité et proportion déterminées des ingrédients", "création", None])


if __name__ == "__main__":
    unittest.main()
