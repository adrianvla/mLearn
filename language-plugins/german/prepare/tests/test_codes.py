import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import dewiktionary  # noqa: E402
import enwiktionary  # noqa: E402
import tagcodes  # noqa: E402
from fold import fold, opened, packed  # noqa: E402
import expressions  # noqa: E402
from labels import asks_from_label, english_asks, regions_of, settled  # noqa: E402

MAIN = {"separable", "third-person", "singular", "present", "active", "main-clause", "indicative"}
SUBORDINATE = (MAIN - {"main-clause"}) | {"subordinate-clause"}


class Folding(unittest.TestCase):
    def test_masse_and_masse_share_a_key_and_keep_their_spelling(self):
        self.assertEqual(fold("Maße"), fold("Masse"))
        self.assertEqual(fold("Straße"), "strasse")
        self.assertEqual(fold("Äpfel"), "äpfel")

    def test_packed_values_start_with_x_and_open_again(self):
        value = {"glosses": ["a long gloss that repeats " * 20]}
        data = packed(value)
        self.assertEqual(data[:1], b"x")
        self.assertEqual(opened(data), value)
        self.assertEqual(opened(packed({"a": 1})), {"a": 1})


class VerbCodes(unittest.TestCase):
    def test_separable_main_clause_gives_the_finite_word_without_plus(self):
        self.assertEqual(tagcodes.verb_forms("er/sie/es fährt um", MAIN, [], "um", True), [("fährt", "pi3s")])

    def test_separable_word_written_together_ends_in_plus(self):
        self.assertEqual(tagcodes.verb_forms("er/sie/es umfährt", SUBORDINATE, [], "um", True), [("umfährt", "pi3s+")])

    def test_inseparable_verb_never_has_plus(self):
        tags = (SUBORDINATE - {"separable"}) | {"inseparable"}
        self.assertEqual(tagcodes.verb_forms("er/sie/es umfährt", tags, [], None, False), [("umfährt", "pi3s")])

    def test_zu_inside_one_word_and_participle(self):
        self.assertEqual(tagcodes.verb_forms("aufzustehen", {"separable", "active", "extended", "infinitive"}, [], "auf", True),
                         [("aufzustehen", "izu")])
        self.assertEqual(tagcodes.verb_forms("aufgestanden", {"participle", "perfect", "passive"}, [], "auf", True),
                         [("aufgestanden", "pp")])

    def test_compound_tenses_and_two_word_zu_are_no_forms(self):
        self.assertEqual(tagcodes.verb_forms("ich bin gegangen", {"first-person", "singular", "perfect", "indicative"}, [], None, False), [])
        self.assertEqual(tagcodes.verb_forms("zu gehen", {"extended", "infinitive"}, [], None, False), [])

    def test_konjunktiv_one_and_two_and_imperative(self):
        self.assertEqual(tagcodes.verb_code({"third-person", "singular", "subjunctive-i"}, [], False), "pk3s")
        self.assertEqual(tagcodes.verb_code({"third-person", "singular", "subjunctive-ii"}, [], False), "tk3s")
        self.assertEqual(tagcodes.verb_forms("steh auf!", {"imperative", "singular"}, [], "auf", True), [("steh", "imp-s")])

    def test_one_form_for_several_persons_gives_each(self):
        codes = tagcodes.verb_forms("ging", {"first-person", "third-person", "singular", "preterite"}, [], None, False)
        self.assertEqual(sorted(codes), [("ging", "ti1s"), ("ging", "ti3s")])

    def test_modal_verb_person_from_pronoun(self):
        self.assertEqual(tagcodes.verb_forms("kann", {"present"}, ["ich"], None, False), [("kann", "pi1s")])


class AdjectiveAndNounCodes(unittest.TestCase):
    def test_endings_come_from_declension_case_and_gender(self):
        self.assertEqual(tagcodes.adjective_forms("schöner", {"positive", "strong", "nominative", "singular", "masculine"}),
                         [("schöner", "pos-er")])
        self.assertEqual(tagcodes.adjective_forms("der schöneren", {"comparative", "weak", "genitive", "singular", "feminine"}),
                         [("schöneren", "cmp-en")])
        self.assertEqual(tagcodes.adjective_forms("am schönsten", {"superlative"}), [("schönsten", "sup-en")])
        self.assertEqual(tagcodes.adjective_forms("schön", {"positive", "predicative"}), [("schön", "pos-")])

    def test_a_form_without_its_ending_is_refused(self):
        self.assertEqual(tagcodes.adjective_forms("schön", {"positive", "strong", "nominative", "singular", "masculine"}), [])

    def test_noun_with_several_plurals_keeps_both(self):
        row = {"word": "Bank", "pos": "noun", "lang_code": "de", "tags": ["feminine"], "senses": [{"glosses": ["x"]}],
               "forms": [{"form": "Bank", "tags": ["nominative", "singular"], "article": "die"},
                         {"form": "Bänke", "tags": ["nominative", "plural"], "article": "die"},
                         {"form": "Banken", "tags": ["nominative", "plural"], "article": "die"},
                         {"form": "Bänkchen", "tags": ["diminutive"]}]}
        entry = dewiktionary.parse(row)[0][1]
        self.assertEqual(entry["plural"], ["Bänke", "Banken"])
        self.assertEqual(sorted(entry["forms"]), [("Bank", "ns"), ("Banken", "np"), ("Bänke", "np")])


class Meanings(unittest.TestCase):
    def test_inflection_of_is_no_meaning_and_form_of_becomes_a_form(self):
        row = {"word": "ging", "pos": "verb", "lang_code": "de", "senses": [
            {"glosses": ["first/third-person singular preterite of gehen"], "tags": ["form-of", "first-person", "third-person", "singular", "preterite"],
             "form_of": [{"word": "gehen"}]}]}
        records = enwiktionary.parse(row)
        self.assertEqual(sorted(records), [("formof", "ging", "gehen", "verb", "ti1s"), ("formof", "ging", "gehen", "verb", "ti3s")])
        row = {"word": "hasten", "pos": "verb", "lang_code": "de", "senses": [{"glosses": ["inflection of hasten:"]}]}
        self.assertEqual(enwiktionary.parse(row), [])

    def test_a_declined_adjective_page_keeps_its_own_spelling(self):
        row = {"word": "schönen", "pos": "adj", "lang_code": "de", "tags": ["form-of"], "senses": [
            {"glosses": ["Genitiv Singular Maskulinum der gemischten Deklination des Positivs"],
             "tags": ["genitive", "singular", "masculine", "positive"], "form_of": [{"word": "schön"}]}]}
        self.assertEqual(dewiktionary.parse(row), [("formof", "schönen", "schön", "adjective", "pos-en")])

    def test_spoken_shortening_is_a_variant_and_a_page_of_forms_is_no_word(self):
        row = {"word": "drüber", "pos": "adv", "lang_code": "de", "senses": [
            {"glosses": ["contraction of darüber"], "tags": ["alt-of", "contraction"], "alt_of": [{"word": "darüber"}]}]}
        self.assertEqual(enwiktionary.parse(row), [("alt", "drüber", "darüber", "spoken", [])])

    def test_a_shortened_word_names_the_whole_one(self):
        row = {"word": "rausfinden", "lang_code": "de", "pos": "verb", "senses": [
            {"glosses": ["clipping of herausfinden"], "tags": ["alt-of", "clipping"], "alt_of": [{"word": "herausfinden"}]}]}
        self.assertEqual(enwiktionary.parse(row), [("lead", "rausfinden", "herausfinden")])
        row = {"word": "rüber", "lang_code": "de", "pos": "adv", "etymology_texts": ["gekürzt aus herüber"], "senses": [{"glosses": ["hierher"]}]}
        self.assertIn(("lead", "rüber", "herüber"), dewiktionary.parse(row))
        row = {"word": "jemandem", "pos": "pron", "lang_code": "de", "forms": [{"form": "jemandem", "tags": ["dative"]}],
               "senses": [{"glosses": ["dative of jemand"], "tags": ["dative", "form-of"], "form_of": [{"word": "jemand"}]}]}
        self.assertEqual(enwiktionary.parse(row), [("formof", "jemandem", "jemand", "pronoun", "3s-dat")])
        row = {"word": "wär", "pos": "verb", "pos_title": "Konjugierte Form", "lang_code": "de", "senses": [{"glosses": ["x"]}]}
        self.assertEqual(dewiktionary.parse(row), [])

    def test_a_word_made_from_another_one_stays_a_word_with_its_own_table(self):
        nose = {"word": "Näschen", "pos": "noun", "lang_code": "de",
                "forms": [{"form": "Näschens", "tags": ["genitive", "singular"]},
                          {"form": "Näschen", "tags": ["nominative", "plural"]}],
                "senses": [{"glosses": ["diminutive of Nase"], "tags": ["diminutive", "form-of"], "form_of": [{"word": "Nase"}]}]}
        hang = {"word": "rumhängen", "pos": "verb", "lang_code": "de",
                "forms": [{"form": "rumhängen", "tags": ["infinitive"]}, {"form": "rumgehangen", "tags": ["participle", "past"]}],
                "senses": [{"glosses": ["clipping of herumhängen"], "tags": ["alt-of", "clipping"],
                            "alt_of": [{"word": "herumhängen"}]}]}
        for row in (nose, hang):
            self.assertEqual([record[0] for record in enwiktionary.parse(row) if record[0] != "lead"], ["entry"], row["word"])
        self.assertIn(("rumgehangen", "pp"), enwiktionary.parse(hang)[-1][1]["forms"])

    def test_german_translations_are_grouped_by_sense(self):
        row = {"word": "Bank", "pos": "noun", "lang_code": "de", "tags": ["feminine"],
               "senses": [{"glosses": ["Sitz"], "sense_index": "1"}, {"glosses": ["Formation"], "sense_index": "2"}],
               "translations": [{"word": "bench", "lang_code": "en", "sense_index": "1"},
                                {"word": "bank", "lang_code": "en", "sense_index": "1, 2"},
                                {"word": "banc", "lang_code": "fr", "sense_index": "1"}]}
        senses = dewiktionary.parse(row)[0][1]["senses"]
        self.assertEqual([s["glosses"] for s in senses], [["bench", "bank"], ["bank"]])
        self.assertTrue(all(s["source"] == "de" for s in senses))


class Labels(unittest.TestCase):
    def test_what_a_verb_asks_for_in_english_brackets(self):
        self.assertEqual(english_asks("(reflexive) to look forward to [with auf (+ accusative)]"),
                         [{"preposition": "auf", "case": "acc", "reflexive": True}])
        self.assertEqual(english_asks("to help (someone) [with dative ‘someone’ and bei (+ dative) ‘with’]"),
                         [{"case": "dat"}, {"preposition": "bei", "case": "dat"}])

    def test_a_note_about_the_grammar_is_no_pattern_with_mit(self):
        self.assertEqual(asks_from_label("meistens mit „nach“ (Dativ), manchmal mit doppeltem Akkusativ, jemanden nach etwas fragen", "fragen"),
                         [{"preposition": "nach", "case": "dat"}] * 2)
        self.assertEqual(asks_from_label("mit Akkusativ, früher auch mit Genitiv, etwas vergessen", "vergessen"), [{"case": "acc"}])
        self.assertEqual(asks_from_label("mit der Hand/einem Gegenstand in/über etwas (Akkusativ) fahren", "fahren"),
                         [{"preposition": "mit", "case": "dat"}, {"preposition": "in", "case": "acc"}, {"preposition": "über", "case": "acc"}])

    def test_a_preposition_keeps_its_fixed_case_and_the_english_source_decides_the_others(self):
        self.assertEqual(english_asks("to fill something [with mit (+ accusative) ‘something’]"), [{"preposition": "mit", "case": "dat"}])
        self.assertEqual(settled([{"preposition": "an", "case": "acc"}, {"preposition": "auf"}], [{"preposition": "an", "case": "dat"}]),
                         [{"preposition": "auf"}, {"preposition": "an", "case": "dat"}])

    def test_the_most_common_verbs_make_no_expression_with_a_bare_preposition(self):
        free = [name for name in ("in etwas kommen", "zu etwas kommen", "bei jemandem sein", "zu sich kommen", "auf etwas warten", "zu haben")
                if expressions.is_free_use(name)]
        self.assertEqual(free, ["in etwas kommen", "zu etwas kommen", "bei jemandem sein"])

    def test_german_wiktionary_gives_pages_of_expressions_and_lists_without_an_article(self):
        page = {"word": "jemandem die Daumen drücken", "pos_title": "Redewendung"}
        self.assertEqual(expressions.from_german(page, ["to cross one's fingers"]),
                         [("jemandem die Daumen drücken", ["to cross one's fingers"], False)])
        self.assertEqual(expressions.from_german({"word": "schräger Vogel", "pos_title": "Wortverbindung", "tags": ["noun"]}, []), [])
        listed = [{"word": name} for name in ("Pech haben", "jemandem den Kopf waschen", "zum Kopf steigen", "Kopf hoch!", "Kopf")]
        self.assertEqual(expressions.from_german({"word": "Pech", "expressions": listed}, []), [("Pech haben", [], True)])

    def test_a_listed_expression_is_a_verb_with_a_bare_noun(self):
        known = {"Pech": ("Pech/noun/das", "Pech"), "haben": ("haben/verb", "haben"), "blaues": ("blau/adjective", "blau"),
                 "Auge": ("Auge/noun/das", "Auge"), "wieder": ("wieder/adverb", "wieder")}
        said = [name for name in ("Pech haben", "blaues Auge", "wieder haben") if expressions.is_said_so(expressions.words_of(name, known.get))]
        self.assertEqual(said, ["Pech haben"])

    def test_sein_at_the_end_is_the_verb_and_a_hyphen_is_no_letter(self):
        words = expressions.words_of("über den Berg sein", {"sein": ("sein/determiner", "sein")}.get)
        self.assertEqual(words[-1]["id"], "sein/verb")
        self.assertEqual(expressions.words_of("Hals- und Beinbruch", {}.get)[0]["text"], "Hals")

    def test_what_a_verb_asks_for_in_german_labels(self):
        self.assertEqual(asks_from_label("sich auf etwas freuen", "freuen"), [{"preposition": "auf", "reflexive": True}])
        self.assertEqual(asks_from_label("warten auf das Ereignis (Akkusativ)", "warten"), [{"preposition": "auf", "case": "acc"}])
        self.assertEqual(asks_from_label("mit Dativ, seltener mit Akkusativ", "helfen"), [{"case": "dat"}])

    def test_regions(self):
        self.assertEqual(regions_of(["Austrian German", "Swiss Standard German", "Süddeutschland"]), ["AT", "CH", "DE-S"])
        self.assertEqual(regions_of(["colloquial"]), [])


if __name__ == "__main__":
    unittest.main()
