import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import derive  # noqa: E402
import falsefriends  # noqa: E402
import merge  # noqa: E402
import smallwords  # noqa: E402
import staging  # noqa: E402
import verbs  # noqa: E402
import weights  # noqa: E402
from names import Names as NameList, token  # noqa: E402


def noun(word, gender, plural, english=None, extra=None):
    row = {"word": word, "pos": "noun", "lang_code": "de", "tags": [gender], "senses": [{"glosses": [f"Bedeutung {english or word}"], "sense_index": "1"}],
           "forms": [{"form": word, "tags": ["nominative", "singular"]}, {"form": plural, "tags": ["nominative", "plural"]}],
           "translations": [{"word": english or word.lower(), "lang_code": "en", "sense_index": "1"}]}
    row.update(extra or {})
    return row


def built(german_rows, english_rows=(), names=None):
    import dewiktionary
    import enwiktionary
    db = staging.open_store(":memory:")
    for seq, row in enumerate(german_rows, 1):
        staging.store(db, "de", seq, dewiktionary.parse(row))
    for seq, row in enumerate(english_rows, 1):
        staging.store(db, "en", seq, enwiktionary.parse(row))
    staging.index(db)
    stats = merge.Stats()
    entries = dict(merge.build(db, set(), stats, names or NameList()))
    db.close()
    return entries, stats


def marked(base, english):
    """The name of a word that another one of the same grammar stands beside."""
    return f"{base}/~{token(f'Bedeutung {english}')}"


def verb(word, forms, **extra):
    return {"word": word, "pos": "verb", "lang_code": "de", "senses": [{"glosses": ["x"], "sense_index": "1"}],
            "forms": [{"form": form, "tags": tags} for form, tags in forms], **extra}


def form_lines(german_rows, english_rows=(), subtitles="", treebank="", then=None):
    """key -> [(name, spelling, codes)] in the order of their weight, through the real steps of the build."""
    import dewiktionary
    import enwiktionary
    import lexicon
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / lexicon.SUBTITLES).write_text(subtitles, encoding="utf-8")
        (Path(folder) / lexicon.TREEBANK).write_text(treebank, encoding="utf-8")
        build = lexicon.Build(":memory:")
        for src, parse, rows in (("de", dewiktionary.parse, german_rows), ("en", enwiktionary.parse, english_rows)):
            for seq, row in enumerate(rows, 1):
                staging.store(build.db, src, seq, parse(row))
        staging.index(build.db)
        with mock.patch.object(lexicon, "SOURCES", Path(folder)), mock.patch.object(lexicon, "log"):
            build.entries()
            build.lines()
            build.aggregate()
            build.weigh()
            if then:
                build.facts()
                result = then(build)
                build.db.close()
                return result
        out = {}
        for key, name, spelling, codes in build.query(
                "SELECT key, name, spelling, codes FROM wline ORDER BY key, weight DESC, apart, name, spelling"):
            out.setdefault(key, []).append((name, spelling, codes))
        build.db.close()
        return out


def labelled(*words):
    """One treebank sentence. words: (form, lemma, class); the first is never at the start."""
    rows = [("Heute", "heute", "ADV"), *words]
    return "".join(f"{i}\t{form}\t{lemma}\t{cls}\t_\t_\t0\troot\t_\t_\n" for i, (form, lemma, cls) in enumerate(rows, 1)) + "\n"


class Names(unittest.TestCase):
    def test_words_of_another_origin_get_a_mark_and_the_same_meaning_stays_one_word(self):
        court = noun("Gericht", "neuter", "Gerichte", "court", {"etymology_texts": ["zu gerecht"]})
        dish = noun("Gericht", "neuter", "Gerichte", "dish", {"etymology_texts": ["zu richten"]})
        english = [{"word": "Gericht", "pos": "noun", "lang_code": "de", "senses": [{"glosses": [gloss]}],
                    "head_templates": [{"expansion": "Gericht n (genitive Gerichts)"}]}
                   for gloss in ("dish (a type of prepared food)", "court (of justice)")]
        entries, _ = built([court, dish], english)
        self.assertEqual(sorted(entries), sorted([marked("Gericht/noun/das", "court"), marked("Gericht/noun/das", "dish")]))
        self.assertEqual(entries[marked("Gericht/noun/das", "dish")]["senses"][0]["glosses"], ["dish (a type of prepared food)"])
        hunt = noun("Hexenjagd", "feminine", "Hexenjagden", "witch-hunt")
        self.assertEqual(list(built([hunt, dict(hunt)])[0]), ["Hexenjagd/noun/die"])

    def test_two_tables_or_meanings_of_one_etymology_are_one_word(self):
        origin = {"etymology_texts": ["althochdeutsch doh"]}
        same = [noun("Ding", "neuter", "Dinge", meaning, extra) for meaning, extra in
                (("thing", origin), ("matter", origin), ("object", {}))]
        entries, _ = built(same)
        self.assertEqual(list(entries), ["Ding/noun/das"])
        self.assertEqual([s["glosses"] for s in entries["Ding/noun/das"]["senses"]], [["thing"], ["matter"], ["object"]])

    def test_a_second_word_that_is_not_living_is_no_reason_to_split(self):
        car = noun("Auto", "neuter", "Autos", "car", {"etymology_texts": ["kurz für Automobil"]})
        order = noun("Auto", "neuter", "Autos", "order", {
            "etymology_texts": ["spanisch auto"], "senses": [{"glosses": ["x"], "sense_index": "1", "tags": ["historical"]}]})
        entries, _ = built([car, order])
        self.assertEqual({name: entry["senses"][0]["glosses"] for name, entry in entries.items()}, {"Auto/noun/das": ["car"]})

    def test_one_meaning_in_two_spellings_is_one_word_named_by_the_free_gender(self):
        farmer = noun("Bauer", "masculine", "Bauern", "farmer", {"etymology_texts": ["zu Bur"]})
        cage = noun("Bauer", "masculine", "Bauer", "bird cage", {"tags": ["masculine", "neuter"], "etymology_texts": ["zu Wohnung"]})
        english = {"word": "Bauer", "pos": "noun", "lang_code": "de", "senses": [{"glosses": ["birdcage"]}], "etymology_number": 2,
                   "head_templates": [{"expansion": "Bauer n or m (strong)"}], "forms": [{"form": "Bauer", "tags": ["plural"]}]}
        self.assertEqual(sorted(built([farmer, cage], [english])[0]), ["Bauer/noun/das", "Bauer/noun/der"])

    def test_a_meaning_without_plural_goes_to_the_row_without_plural(self):
        voice = noun("Tenor", "masculine", "Tenöre", "tenor", {"etymology_texts": ["italienisch tenore"]})
        gist = noun("Tenor", "masculine", "—", "gist", {"translations": [], "etymology_texts": ["lateinisch tenor"]})
        english = [{"word": "Tenor", "pos": "noun", "lang_code": "de", "senses": [{"glosses": [gloss]}], "forms": forms,
                    "head_templates": [{"expansion": "Tenor m (strong)"}]}
                   for gloss, forms in (("tenor", [{"form": "Tenöre", "tags": ["plural"]}]), ("the general content; tenor", []))]
        self.assertEqual(sorted(built([voice, gist], english)[0]),
                         sorted([marked("Tenor/noun/der", "tenor"), marked("Tenor/noun/der", "gist")]))

    def test_a_known_word_stays_a_word_when_a_source_calls_it_regional(self):
        rows = [noun("Hader", "masculine", "Hader", english, {"etymology_texts": [origin]}) for english, origin in (("quarrel", "von hadu"), ("rag", "von hadara"))]
        rows[1]["senses"][0]["tags"] = ["regional"]
        self.assertEqual(len(built(rows)[0]), 1)
        names = NameList()
        for english in ("quarrel", "rag"):
            name = marked("Hader/noun/der", english)
            names.old[name] = {token(f"Bedeutung {english}"): ("", f"bedeutung {english}")}
            names.of_word["Hader", "noun"].append(name)
        self.assertEqual(set(built(rows, names=names)[0]), set(names.old))
        # The same definition as the word beside it (Tate) is no sign of a second word.
        names = NameList()
        names.old["Hader/noun/der"] = {token("Bedeutung quarrel"): ("", "bedeutung quarrel")}
        names.of_word["Hader", "noun"].append("Hader/noun/der")
        rows[1]["senses"][0]["glosses"] = ["Bedeutung quarrel"]
        self.assertEqual(set(built(rows, names=names)[0]), {"Hader/noun/der"})

    def test_two_words_of_one_spelling_are_told_apart_by_gender_then_plural(self):
        entries, _ = built([noun("See", "masculine", "Seen", "lake"), noun("See", "feminine", "Seen", "sea"),
                            noun("Bank", "feminine", "Bänke", "bench", {"etymology_texts": ["althochdeutsch bank"]}),
                            noun("Bank", "feminine", "Banken", "bank", {"etymology_texts": ["italienisch banco"]})])
        self.assertEqual(sorted(entries), ["Bank/noun/die/Banken", "Bank/noun/die/Bänke", "See/noun/der", "See/noun/die"])

    def test_separable_and_inseparable_verb_keep_their_mark(self):
        rows = [{"word": "fahren", "pos": "verb", "lang_code": "de", "senses": [{"glosses": ["x"]}]},
                {"word": "umfahren", "pos": "verb", "lang_code": "de", "tags": ["separable"], "senses": [{"glosses": ["x"]}]},
                {"word": "umfahren", "pos": "verb", "lang_code": "de", "tags": ["inseparable"], "senses": [{"glosses": ["x"]}]}]
        entries, _ = built(rows)
        self.assertEqual(sorted(entries), ["fahren/verb", "umfahren/verb/insep", "umfahren/verb/sep"])
        self.assertEqual(entries["umfahren/verb/sep"]["baseLemma"], "fahren")

    def test_german_wins_and_the_disagreement_is_counted(self):
        english = {"word": "Joghurt", "pos": "noun", "lang_code": "de", "senses": [{"glosses": ["yogurt"]}],
                   "head_templates": [{"expansion": "Joghurt n (genitive Joghurts, plural Joghurts)"}],
                   "forms": [{"form": "Joghurte", "tags": ["plural"]}]}
        entries, stats = built([noun("Joghurt", "masculine", "Joghurts")], [english])
        self.assertEqual(list(entries), ["Joghurt/noun/der"])
        entry = entries["Joghurt/noun/der"]
        self.assertEqual((entry["gender"], entry["plural"]), (["der"], ["Joghurts"]))
        self.assertEqual(entry["senses"][0]["glosses"], ["yogurt"])
        self.assertEqual(stats.counts["pluralDisagree"], 1)

    def test_a_plural_that_a_source_marks_is_not_taught_unless_it_is_the_only_one(self):
        def english(word, *plurals):
            forms = [{"form": form, "tags": ["plural", *tags]} for form, *tags in plurals]
            return {"word": word, "pos": "noun", "lang_code": "de", "senses": [{"glosses": [word]}], "forms": forms}
        two = {"forms": [{"form": form, "tags": ["nominative", "plural"]} for form in ("Mädchen", "Mädchens")]}
        parks = {"forms": [{"form": form, "tags": ["nominative", "plural"]} for form in ("Parks", "Parke", "Pärke")]}
        entries, _ = built([noun("Mädchen", "neuter", "", extra=two), noun("Bub", "masculine", "Buben"), noun("Park", "masculine", "", extra=parks)],
                           [english("Mädchen", ("Mädchen",), ("Mädchens", "nonstandard", "uncommon")), english("Bub", ("Buben", "dated")),
                            english("Park", ("Parks",), ("Parke", "rare"), ("Pärke", "Switzerland"))])
        self.assertEqual(merge.usual_plurals(entries["Park/noun/der"]), ["Parks", "Pärke"])
        girl, boy = entries["Mädchen/noun/das"], entries["Bub/noun/der"]
        self.assertEqual((girl["plural"], merge.usual_plurals(girl)), (["Mädchen", "Mädchens"], ["Mädchen"]))
        self.assertEqual(merge.usual_plurals(boy), ["Buben"])

    def test_obsolete_english_word_without_german_partner_is_dropped(self):
        english = {"word": "Gift", "pos": "noun", "lang_code": "de", "senses": [{"glosses": ["gift"], "tags": ["obsolete"]}],
                   "head_templates": [{"expansion": "Gift f (genitive Gift, plural Giften)"}]}
        entries, stats = built([noun("Gift", "neuter", "Gifte", "poison")], [english])
        self.assertEqual(list(entries), ["Gift/noun/das"])
        self.assertEqual(stats.counts["englishObsoleteSkipped"], 1)


class Parts(unittest.TestCase):
    def test_linking_letters_are_found_between_parts(self):
        self.assertEqual(derive.align("Arbeitszimmer", ["Arbeit", "Zimmer"]),
                         [{"text": "Arbeit", "lemma": "Arbeit", "kind": "word"}, {"text": "s", "link": True},
                          {"text": "zimmer", "lemma": "Zimmer", "kind": "word"}])
        self.assertEqual([p["text"] for p in derive.align("Handschuh", ["Hand", "Schuh"])], ["Hand", "schuh"])

    def test_parts_that_do_not_add_up_are_refused(self):
        self.assertIsNone(derive.align("Handschuh", ["Hand", "Socke"]))

    def test_german_etymology_links_are_cleaned_to_the_parts(self):
        links = ["Determinativkompositum", "Substantiv", "Arbeit", "Fugenelement", "-s", "Zimmer"]
        self.assertEqual(derive.clean_links("Arbeitszimmer", links), ["Arbeit", "-s-", "Zimmer"])


    def test_a_vowel_may_change_before_a_linking_letter(self):
        self.assertEqual([p["text"] for p in derive.align("Wörterbuch", ["Wort", "Buch"])], ["Wört", "er", "buch"])
        self.assertEqual([p["text"] for p in derive.align("Wortart", ["Wort", "Art"])], ["Wort", "art"])

    def test_the_compounds_of_the_dictionary_say_what_a_first_part_is(self):
        found = {"straf": Counter({"Strafe/noun/die": 40, "strafen/verb": 3}), "miet": Counter({"Miete/noun/die": 16, "mieten/verb": 12}),
                 "wart": Counter({"Warte/noun/die": 1})}
        lines = {text: derive.first_lines(text, names) for text, names in found.items()}
        self.assertEqual(lines, {"straf": ["Strafe/noun/die\tstraf\tfirst\t40"], "wart": [],
                                 "miet": ["Miete/noun/die\tmiet\tfirst\t16", "mieten/verb\tmiet\tfirst\t12"]})


class GenderAndPlural(unittest.TestCase):
    def test_an_ending_is_a_rule_only_at_98_percent_of_50_nouns(self):
        nouns = [(f"Wort{i}ung", "die", f"Wort{i}ungen") for i in range(48)] + [("Sprung", "der", "Sprünge")] * 2
        row = derive.ending_table(nouns)["ung"]
        self.assertFalse(row["genderRule"], "48 of 50 is 96 percent")
        row = derive.ending_table([(f"Wort{i}ung", "die", f"Wort{i}ungen") for i in range(49)])["ung"]
        self.assertFalse(row["genderRule"], "49 nouns are too few")
        nouns += [(f"Satz{i}ung", "die", f"Satz{i}ungen") for i in range(50)]
        row = derive.ending_table(nouns)["ung"]
        self.assertTrue(row["genderRule"] and row["pluralRule"])
        self.assertEqual((row["gender"], row["plural"]), ("die", ["", "en"]))

    def test_compound_takes_gender_and_plural_from_its_last_part_and_exceptions_keep_their_own(self):
        table = derive.ending_table([(f"W{i}ung", "die", f"W{i}ungen") for i in range(60)])
        glove = {"lemma": "Handschuh", "gender": ["der"], "plural": ["Handschuhe"]}
        derive.noun_reasons(glove, {"text": "schuh", "id": "Schuh/noun/der"}, {"gender": ["der"], "plural": ["Schuhe"]}, table)
        self.assertEqual((glove["genderFrom"], glove["pluralFrom"]), ("Schuh/noun/der", "Schuh/noun/der"))
        paper = {"lemma": "Zeitung", "gender": ["die"], "plural": ["Zeitungen"]}
        derive.noun_reasons(paper, None, None, table)
        self.assertEqual((paper["genderFrom"], paper["pluralFrom"]), ("-ung", "-ung"))
        leap = {"lemma": "Sprung", "gender": ["der"], "plural": ["Sprünge"]}
        derive.noun_reasons(leap, None, None, table)
        self.assertNotIn("genderFrom", leap)
        self.assertNotIn("pluralFrom", leap)


class VerbForms(unittest.TestCase):
    def test_weak_verb_stores_nothing_strong_verb_stores_what_cannot_be_worked_out(self):
        self.assertEqual(verbs.weak("warten"), {"ti3s": ["wartete"], "pp": ["gewartet"], "pi2s": ["wartest"], "pi3s": ["wartet"]})
        wait = {"lemma": "warten"}
        derive.verb_reasons(wait, verbs.weak("warten"), None, None, False)
        self.assertEqual(set(wait), {"lemma"})
        go = {"lemma": "gehen"}
        derive.verb_reasons(go, {"ti3s": ["ging"], "pp": ["gegangen"], "pi2s": ["gehst"], "pi3s": ["geht"]}, None, None, False)
        self.assertEqual((go["past"], go["participle"], "present" in go), (["ging"], ["gegangen"], False))

    def test_prefixed_verb_follows_its_base(self):
        stand = {"ti3s": ["stand"], "pp": ["gestanden"], "pi2s": ["stehst"], "pi3s": ["steht"]}
        up = {"lemma": "aufstehen", "prefix": "auf", "separable": True, "baseLemma": "stehen"}
        own = {"ti3s": ["stand"], "pp": ["aufgestanden"], "pi2s": ["stehst"], "pi3s": ["steht"]}
        derive.verb_reasons(up, own, "stehen/verb", stand, True)
        self.assertEqual(up["formsFrom"], "stehen/verb")
        self.assertNotIn("past", up)
        get = {"lemma": "bekommen", "prefix": "be", "separable": False, "baseLemma": "kommen"}
        come = {"ti3s": ["kam"], "pp": ["gekommen"], "pi2s": ["kommst"], "pi3s": ["kommt"]}
        derive.verb_reasons(get, {"ti3s": ["bekam"], "pp": ["bekommen"], "pi2s": ["bekommst"], "pi3s": ["bekommt"]},
                            "kommen/verb", come, True)
        self.assertEqual(get["formsFrom"], "kommen/verb")

    def test_a_verb_without_a_base_stores_only_what_its_rest_does_not_give(self):
        forms = {"ti3s": ["strengte"], "pp": ["angestrengt"], "pi2s": ["strengst"], "pi3s": ["strengt"]}
        strain = {"lemma": "anstrengen", "prefix": "an", "separable": True}
        derive.verb_reasons(strain, forms, None, None, False)
        self.assertEqual(set(strain), {"lemma", "prefix", "separable"})
        derive.verb_reasons(strain, {**forms, "ti3s": ["strang"]}, None, None, False)
        self.assertEqual((strain["past"], "participle" in strain), (["strang"], False))

    def test_mixed_and_modal_verbs_store_their_forms(self):
        think = {"lemma": "denken"}
        derive.verb_reasons(think, {"ti3s": ["dachte"], "pp": ["gedacht"], "pi3s": ["denkt"]}, None, None, False)
        self.assertEqual((think["past"], think["participle"]), (["dachte"], ["gedacht"]))
        can = {"lemma": "können"}
        derive.verb_reasons(can, {"ti3s": ["konnte"], "pp": ["gekonnt"], "pi2s": ["kannst"], "pi3s": ["kann"]}, None, None, False)
        self.assertEqual((can["past"], can["present"]), (["konnte"], ["kannst", "kann"]))

    def test_separability_from_the_participle(self):
        self.assertTrue(verbs.is_separable("um", ["umgefahren"], None))
        self.assertFalse(verbs.is_separable("um", ["umfahren"], None))
        self.assertFalse(verbs.is_separable("be", ["bekommen"], None))


class FalseFriends(unittest.TestCase):
    def test_a_look_alike_with_another_meaning_is_a_false_friend_a_cognate_is_not(self):
        def entry(name, glosses, weight):
            senses = [[gloss] for gloss in glosses]
            return (name, name.split("/")[0], name.split("/")[1], senses, glosses, weight)
        entries = sorted([
            entry("Gift/noun/das", ["poison; toxin"], 90000),
            entry("Geschenk/noun/das", ["present, gift"], 80000),
            entry("schenken/verb", ["to gift"], 85000),
            entry("Arm/noun/der", ["arm"], 70000),
            entry("bekommen/verb/insep", ["to get, to receive"], 60000),
            entry("werden/verb", ["will (future)", "to become; to get"], 900000),
            entry("suchen/verb", ["to look for"], 50000),
            entry("so/adverb", ["so, such"], 800000),
            entry("okay/adjective", ["OK"], 40000),
            entry("Ordnung/noun/die", ["okay, order"], 30000),
            entry("Summer/noun/der", ["buzzer"], 40000),
            entry("Sommer/noun/der", ["summer"], 40000)])
        german_text = {"gift", "geschenk", "arm", "bekommen", "werden", "suchen", "so", "okay", "ordnung", "sommer"}
        found = {f["id"]: (f["word"], f["means"]) for f in falsefriends.find(entries, lambda name, lemma, cls: lemma.lower() in german_text)}
        self.assertEqual(found["Gift/noun/das"], ("gift", "present"))
        self.assertEqual(found["bekommen/verb/insep"], ("become", "come to be"))
        self.assertNotIn("Arm/noun/der", found)
        self.assertNotIn("suchen/verb", found, "a verb stem alone (such) is no look-alike")
        self.assertNotIn("okay/adjective", found, "OK is okay shortened")
        self.assertNotIn("Summer/noun/der", found, "not in German text, its weight comes from English subtitles")


    def test_near_spellings_and_words_with_a_rare_partner_are_found_but_shared_meanings_are_not(self):
        def entry(name, weight, *senses):
            return (name, name.split("/")[0], name.split("/")[1], [[g] for g in senses[:4]], list(senses), weight)
        entries = sorted([
            entry("Chef/noun/der", 12000, "boss, chief"), entry("Chefkoch/noun/der", 340, "chef"),
            entry("Fabrik/noun/die", 3000, "plant"), entry("Stoff/noun/der", 9000, "cloth, fabric"),
            entry("Rede/noun/die", 9000, "speech"), entry("Rot/noun/das", 900, "red"),
            entry("spenden/verb", 2000, "to donate", "to cause", "to provide", "to administer", "to spend generously"),
            entry("verbringen/verb/insep", 16000, "to spend, to pass"),
            entry("gratis/adverb", 900, "free"), entry("umsonst/adverb", 5000, "gratis, free"),
            entry("Berliner/adjective", 900, "of Berlin"), entry("Krapfen/noun/der", 900, "berliner"),
            entry("Personal/noun/das", 3000, "staff, personnel"), entry("persönlich/adjective", 9000, "personal"),
            entry("Wand/noun/die", 9000, "wall")])
        found = {f["id"]: (f["word"], f["means"]) for f in falsefriends.find(entries, lambda name, lemma, cls: True)}
        self.assertEqual(found, {"Chef/noun/der": ("chef", "cook"), "Fabrik/noun/die": ("fabric", "cloth"),
                                 "Personal/noun/das": ("personal", "private"),
                                 "spenden/verb": ("spend", "pay out"), "Wand/noun/die": ("wand", "magic stick")})


    def test_a_pair_nobody_mistakes_is_left_out(self):
        def entry(name, weight, gloss):
            return (name, name.split("/")[0], name.split("/")[1], [[gloss]], [gloss], weight)
        entries = sorted([entry("gut/adjective", 9000, "good"), entry("aufbrechen/verb/sep", 9000, "to gut"),
                          entry("See/noun/der", 9000, "lake"), entry("Stuhl/noun/der", 9000, "chair, see")])
        found = falsefriends.find(entries, lambda name, lemma, cls: True)
        self.assertEqual([(f["word"], f["means"]) for f in found], [("see", "use the eyes")])


class Taught(unittest.TestCase):
    """The forms of a verb that are taught as past, participle and present."""
    PAST = ["first-person", "singular", "past", "active", "indicative"]

    def forms(self, name, german, english=(), subtitles=""):
        return form_lines(german, english, subtitles, then=lambda build: build.usual_forms(name))

    def past(self, word, *pairs):
        tags = ["third-person", "singular", "past", "active", "indicative"]
        return verb(word, [(form, tags + list(more)) for form, *more in pairs])

    def test_of_a_shared_page_each_verb_teaches_the_forms_of_its_heading(self):
        third = ["third-person", "singular", "past", "active", "indicative"]
        page = [{"form": "er/sie/es " + form, "tags": third, "source": "Flexion:erschrecken"} for form in ("erschrak", "erschreckte")]

        def row(meaning, past):
            return verb("erschrecken", [], senses=[{"glosses": [f"Bedeutung {meaning}"], "sense_index": "1"}], etymology_texts=[meaning], translations=[{"word": meaning, "lang_code": "en", "sense_index": "1"}]) | {
                "forms": [{"form": past, "tags": ["past"]}, *page]}
        rows = [row("startle", "erschreckte"), row("be frightened", "erschrak")]
        counts = "erschreckte 100\nerschrak 100\n"
        self.assertEqual(self.forms(marked("erschrecken/verb", "be frightened"), rows, subtitles=counts)["ti3s"], ["erschrak"])
        self.assertEqual(self.forms(marked("erschrecken/verb", "startle"), rows, subtitles=counts)["ti3s"], ["erschreckte"])

    def test_an_english_participle_gives_way_to_the_german_one(self):
        done = ["participle", "past"]
        row = verb("timen", [("getimt", done), ("getimed", done)])
        self.assertEqual(self.forms("timen/verb", [row], subtitles="getimt 9\ngetimed 9\n")["pp"], ["getimt"])

    def test_a_form_one_source_marks_or_does_not_have_is_not_taught(self):
        english = {**self.past("fragen", ("fragte",), ("frug", "colloquial")), "senses": [{"glosses": ["to ask"]}]}
        german = self.past("fragen", ("frug",), ("fragte",), ("fragete", "archaic"))
        self.assertEqual(self.forms("fragen/verb", [german], [english], "frug 900\nfragte 100\n")["ti3s"], ["fragte"])

    def test_two_forms_in_use_are_both_taught_and_a_rare_one_is_not(self):
        counts = "hing 100\nhängte 20\nhieng 1\n"
        self.assertEqual(self.forms("hängen/verb", [self.past("hängen", ("hängte",), ("hing",))], subtitles=counts)["ti3s"], ["hing", "hängte"])
        self.assertEqual(self.forms("hängen/verb", [self.past("hängen", ("hieng",), ("hing",))], subtitles=counts)["ti3s"], ["hing"])

    def test_only_the_regular_form_is_taught_when_it_is_the_usual_one(self):
        found = self.forms("backen/verb", [self.past("backen", ("buk",), ("backte",))], subtitles="buk 10\nbackte 90\n")
        self.assertEqual(found["ti3s"], ["backte"])

    def test_a_much_used_form_stays_beside_the_regular_one(self):
        hang = verb("hängen", [(form, ["participle", "perfect"]) for form in ("gehangen", "gehängt")])
        self.assertEqual(self.forms("hängen/verb", [hang], subtitles="gehängt 100\ngehangen 40\n")["pp"], ["gehängt", "gehangen"])

    def test_the_count_of_the_third_person_does_not_decide_the_second(self):
        def now(form, person):
            return form, [person, "singular", "present", "active", "indicative"]
        wish = verb("wünschen", [now("wünscht", "second-person"), now("wünschst", "second-person"), now("wünscht", "third-person")])
        self.assertEqual(self.forms("wünschen/verb", [wish], subtitles="wünscht 900\nwünschst 5\n")["pi2s"], ["wünschst"])

    def test_a_form_page_decides_nothing_beside_a_table_and_is_still_read(self):
        def page(spelling, target, *tags):
            return {"word": spelling, "pos": "verb", "lang_code": "de", "tags": ["form-of"], "senses": [
                {"glosses": [f"3. Person Singular Indikativ Präsens Aktiv des Verbs {target}"], "form_of": [{"word": target}],
                 "tags": ["form-of", "present", "indicative", *tags]}]}
        now = ["third-person", "singular", "present", "active", "indicative"]
        rows = [verb("kommen", [("kommt", now)]), page("kömmt", "kommen", "obsolete"), verb("folgen", [("folgt", now)]), page("entfolgt", "folgen")]
        self.assertEqual(self.forms("kommen/verb", rows)["pi3s"], ["kommt"])
        found = form_lines(rows)
        self.assertEqual([name for name, *_ in found["kömmt"]], ["kommen/verb"])
        self.assertNotIn("entfolgt", found, "a prefix before a form of folgen makes another verb")


class Meanings(unittest.TestCase):
    def test_an_old_meaning_is_never_the_first(self):
        senses = merge.in_order([{"glosses": ["to listen up"], "source": "en", "tags": ["obsolete"]}, {"glosses": ["to stop"], "source": "en", "tags": []}])
        self.assertEqual([s["glosses"][0] for s in senses], ["to stop", "to listen up"])

    def test_small_words_start_with_a_meaning_that_is_true_for_both_cases(self):
        row = {"word": "in", "pos": "prep", "lang_code": "de", "senses": [{"glosses": ["[with dative] in, inside"]}]}
        entries, _ = built([], [row])
        self.assertEqual([(s["glosses"][0], s["source"]) for s in entries["in/preposition"]["senses"]],
                         [("in, into", "hand"), ("[with dative] in, inside", "en")])

    def test_english_meanings_come_first_and_each_is_named_once(self):
        def sense(gloss, source, *tags):
            return {"glosses": [gloss], "source": source, "tags": list(tags)}
        senses = merge.in_order([sense("can", "de"), sense("can", "de"), sense("stick", "de"), sense("to be able, can.", "en", "intransitive"),
                                 sense("to be able, can.", "en")])
        self.assertEqual([(s["glosses"][0], s["tags"]) for s in senses], [("to be able, can.", []), ("stick", [])])

    def test_the_usual_meaning_of_an_auxiliary_verb_comes_first(self):
        english = {"word": "werden", "pos": "verb", "lang_code": "de", "senses": [
            {"glosses": ["will, forms the future tense"]}, {"glosses": ["forms the passive voice"]}, {"glosses": ["to become; to get"]}]}
        entries, _ = built([], [english])
        self.assertEqual([s["glosses"][0] for s in entries["werden/verb"]["senses"]],
                         ["to become; to get", "will, forms the future tense", "forms the passive voice"])


class Weights(unittest.TestCase):
    def test_treebank_joins_the_particle_and_divides_the_count(self):
        sentence = ("1\tIch\tich\tPRON\t_\tNumber=Sing\t2\tnsubj\t_\t_\n"
                    "2\tstelle\tstellen\tVERB\t_\t_\t0\troot\t_\t_\n"
                    "3\tmich\tich\tPRON\t_\t_\t2\tobj\t_\t_\n"
                    "4\tvor\tvor\tADP\t_\t_\t2\tcompound:prt\t_\t_\n\n")
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "t.conllu"
            path.write_text(sentence, encoding="utf-8")
            counts = weights.treebank_counts([path])
        self.assertEqual(counts[("=stelle", "vorstellen", "verb", "")], 1)
        lines = [{"low": "stelle", "spelling": "stelle", "lemma": "vorstellen", "cls": "verb", "number": "", "prior": 1},
                 {"low": "stelle", "spelling": "Stelle", "lemma": "Stelle", "cls": "noun", "number": "", "prior": 1}]
        shares = weights.shares(lines, counts, weights.by_spelling(counts), weights.by_word(counts))
        self.assertGreater(shares[0], shares[1])
        self.assertAlmostEqual(sum(weights.shares(lines, Counter(), {}, Counter())), 1.0)

    def test_a_form_the_treebank_never_shows_goes_to_the_word_it_often_uses(self):
        lines = [{"low": "leine", "spelling": "Leine", "lemma": lemma, "cls": "noun", "number": "", "prior": 1}
                 for lemma in ("Lein", "Leine")]
        rare, usual = weights.shares(lines, Counter(), {}, Counter({("leine", "noun"): 5}))
        self.assertGreater(usual, rare)


class Lines(unittest.TestCase):
    def test_a_variant_spelling_leads_to_the_usual_word_unless_it_means_something_else(self):
        now = ["third-person", "singular", "present", "active", "indicative"]
        swiss = {"word": "reissen", "pos": "verb", "lang_code": "de", "senses": [
            {"glosses": ["Switzerland and Liechtenstein standard spelling of reißen"], "alt_of": [{"word": "reißen"}]}],
                 "forms": [{"form": "reisst", "tags": now}, {"form": "reissen", "tags": ["infinitive"]}]}
        stroll = {"word": "bummeln", "pos": "verb", "lang_code": "de", "senses": [
            {"glosses": ["to slack, to stroll"]}, {"glosses": ["obsolete form of baumeln"], "alt_of": [{"word": "baumeln"}]}]}
        dangle = {"word": "baumeln", "pos": "verb", "lang_code": "de", "senses": [{"glosses": ["to dangle, to hang slack"]}]}
        found = form_lines([verb("reißen", [("reißt", now)])], [swiss, stroll, dangle])
        self.assertEqual({(name, spelling) for name, spelling, _ in found["reisst"]}, {("reißen/verb", "reißt"), ("reißen/verb", "reisst")})
        self.assertEqual([name for name, *_ in found["bummeln"]], ["bummeln/verb"])

    def test_a_variant_is_not_added_beside_a_word_with_meanings_of_its_own(self):
        create = verb("schaffen", [], senses=[{"glosses": ["Bedeutung create"], "sense_index": "1"}], translations=[{"word": "create", "lang_code": "en", "sense_index": "1"}], etymology_texts=["eins"])
        manage = verb("schaffen", [], senses=[{"glosses": ["Bedeutung manage"], "sense_index": "1"}], translations=[{"word": "manage", "lang_code": "en", "sense_index": "1"}], etymology_texts=["zwei"])
        scoop = {"word": "schöpfen", "pos": "verb", "lang_code": "de", "senses": [
            {"glosses": ["to scoop up"]}, {"glosses": ["obsolete form of schaffen"], "alt_of": [{"word": "schaffen"}]}]}
        found = form_lines([create, manage], [scoop])
        self.assertEqual({name for name, *_ in found["schaffen"]}, {marked("schaffen/verb", "create"), marked("schaffen/verb", "manage")})
        self.assertEqual({name for name, *_ in found["schöpfen"]}, {"schöpfen/verb"})

    def test_the_word_with_more_translations_stands_first(self):
        def maker(meaning, count):
            return noun("Schöpfer", "masculine", "Schöpfer", meaning, {"etymology_texts": [meaning], "translations": [
                {"word": meaning, "lang_code": "en", "sense_index": "1"}] + [{"word": "x", "lang_code": "fr"}] * count})
        found = form_lines([maker("ladle", 3), maker("creator", 30)], subtitles="schöpfer 1000\n")
        self.assertEqual([name for name, *_ in found["schöpfer"]], [marked("Schöpfer/noun/der", "creator"), marked("Schöpfer/noun/der", "ladle")])

    def test_a_variant_counts_under_its_own_basic_form_and_does_not_borrow_that_of_the_usual_word(self):
        counts = Counter({("=ok", "ok", "adjective", ""): 3, ("ok", "ok", "adjective", ""): 3})
        lines = [{"low": "ok", "spelling": "ok", "lemma": "okay", "variant": "ok", "cls": "adjective", "number": "", "prior": 1},
                 {"low": "ok", "spelling": "OK", "lemma": "OK", "cls": "abbreviation", "number": "", "prior": 1}]
        usual, short = weights.shares(lines, counts, weights.by_spelling(counts), weights.by_word(counts))
        self.assertGreater(usual, short)
        lines = [{"low": "au", "spelling": "Au", "lemma": "Aue", "variant": "Au", "cls": "noun", "number": "", "prior": 1},
                 {"low": "au", "spelling": "au", "lemma": "au", "cls": "interjection", "number": "", "prior": 1}]
        meadow, ouch = weights.shares(lines, Counter(), {}, Counter({("aue", "noun"): 9}))
        self.assertGreater(ouch, meadow)

    def test_a_later_meaning_does_not_make_a_word_a_variant(self):
        coin = {"senses": [{"glosses": ["a coin"]}, {"glosses": ["mint (building)"]}]}
        mint, photo = {"senses": [{"glosses": ["mint (plant)"]}]}, {"senses": [{"glosses": ["photography; photo"]}]}
        self.assertFalse(merge.means_the_same(coin, mint))
        self.assertTrue(merge.means_the_same({"senses": [{"glosses": ["photography"]}]}, photo))

    def test_the_basic_form_of_a_noun_wins_a_tie_with_a_noun_but_not_with_an_interjection(self):
        rare = noun("Kek", "masculine", "Keks")
        sorry = {"word": "Entschuldigung", "pos": "intj", "lang_code": "de", "senses": [{"glosses": ["x"]}]}
        found = form_lines([rare, noun("Keks", "masculine", "Kekse"), noun("Entschuldigung", "feminine", "Entschuldigungen"), sorry],
                           subtitles="keks 1000\nentschuldigung 1000\n")
        self.assertEqual(found["keks"][0][0], "Keks/noun/der")
        self.assertEqual(found["entschuldigung"][0][0], "Entschuldigung/interjection")

    def test_a_participle_with_ge_inside_belongs_only_to_the_separable_verb(self):
        def page(word, *participles):
            return [verb(word, [(form, ["participle", "perfect"]) for form in participles], tags=[mark]) for mark in ("separable", "inseparable")]
        done = ["participle", "perfect"]
        rows = [verb("stellen", [("gestellt", done)]), verb("essen", [("gegessen", done), ("gessen", done)]),
                *page("umstellen", "umgestellt", "umstellt"),
                verb("überessen", [("übergegessen", done)], tags=["separable"]), verb("überessen", [("übergessen", done)], tags=["inseparable"])]
        found = form_lines(rows)
        self.assertEqual([name for name, *_ in found["umgestellt"]], ["umstellen/verb/sep"])
        self.assertIn("umstellen/verb/insep", [name for name, *_ in found["umstellt"]])
        self.assertIn("überessen/verb/insep", [name for name, *_ in found["übergessen"]])

    def test_a_variant_that_other_verbs_are_built_on_keeps_its_forms(self):
        now = ["third-person", "singular", "present", "active", "indicative"]
        rows = [verb("gucken", [("guckt", now)]), verb("kucken", [("kuckt", now)]), verb("beißen", [("beißt", now)]),
                verb("beissen", [("beisst", now)]), self.two_pieces("wegkucken", "weg", "kuckt", "kuck"),
                self.two_pieces("zubeissen", "zu", "beisst", "beiss")]
        variants = [{"word": word, "pos": "verb", "lang_code": "de", "senses": [
            {"glosses": [f"alternative form of {usual}"], "alt_of": [{"word": usual}]}]} for word, usual in (("kucken", "gucken"), ("beissen", "beißen"))]
        found = form_lines(rows, variants)
        self.assertEqual({name for name, *_ in found["kuckt"]}, {"kucken/verb"})
        self.assertEqual({name for name, *_ in found["beisst"]}, {"beißen/verb"})

    def test_an_old_spelling_keeps_its_basic_form_beside_a_living_word(self):
        old = {"word": "Haß", "pos": "noun", "lang_code": "de", "tags": ["alt-of", "obsolete"], "senses": [{"alt_of": [{"word": "Hass"}]}]}
        hate = verb("hassen", [("hass!", ["imperative", "singular"]), ("haß!", ["imperative", "singular"])])
        found = form_lines([noun("Hass", "masculine", "—"), old, hate])
        self.assertIn(("Hass/noun/der", "Haß"), {(name, spelling) for name, spelling, _ in found["hass"]})

    def test_a_plural_like_the_singular_is_not_counted_against_the_word(self):
        rider = {"lemma": "Reiter", "class": "noun", "gender": ["der"], "plural": ["Reiter"], "translations": 40}
        sieve = {"lemma": "Reiter", "class": "noun", "gender": ["die"], "plural": ["Reitern"], "translations": 1}
        usage = weights.usage([("der", rider), ("die", sieve)], Counter(), lambda word: 500)
        self.assertGreater(usage["der"], usage["die"])

    def test_two_words_of_one_spelling_do_not_lose_the_form_to_a_third(self):
        def line(name, cls, usage):
            return {"low": "x", "spelling": "x", "lemma": "x", "cls": cls, "number": "", "prior": 1, "usage": usage}
        sep, insep, adjective = weights.shares([line("sep", "verb", 5), line("insep", "verb", 4), line("a", "adjective", 0)],
                                               Counter(), {}, Counter())
        self.assertAlmostEqual(sep, adjective)
        self.assertAlmostEqual(insep / sep, 0.8)

    def test_selben_without_an_article_is_derselbe(self):
        same = {"word": "derselbe", "pos": "det", "lang_code": "de", "senses": [{"glosses": ["the same"]}]}
        found = form_lines([], [same])
        self.assertEqual({name for name, *_ in found["selben"]}, {"derselbe/determiner"})

    def test_a_capital_pronoun_is_the_same_word(self):
        polite = {"word": "Du", "pos": "pron", "lang_code": "de", "forms": [{"form": "dich", "tags": ["accusative"]}],
                  "senses": [{"glosses": ["you"]}]}
        found = form_lines([], [polite], "dich 100\ndu 100\n")
        self.assertEqual({name for key in ("du", "dich") for name, *_ in found[key]}, {"du/pronoun"})

    def test_a_listed_expression_that_its_verb_explains_is_kept(self):
        look = verb("wegsehen", [("wegsehen", ["infinitive"])], expressions=[{"word": "über etwas wegsehen"}, {"word": "von allem wegsehen"}])
        senses = [("wegsehen", {"glosses": ["to overlook"], "asks": [{"preposition": "über", "case": "acc"}]})]
        found = form_lines([look], then=lambda build: build.expression_values(senses))
        self.assertIn("über etwas wegsehen", [one["name"] for some in found.values() for one in some])
        self.assertNotIn("von allem wegsehen", [one["name"] for some in found.values() for one in some])

    def test_a_plural_that_only_the_english_source_calls_a_word_does_not_take_the_form(self):
        dream = noun("Traum", "masculine", "Träume", "dream")
        plural = {"word": "Träume", "pos": "noun", "pos_title": "Deklinierte Form", "lang_code": "de", "tags": ["form-of"],
                  "senses": [{"glosses": ["Nominativ Plural"], "tags": ["form-of", "nominative", "plural"], "form_of": [{"word": "Traum"}]}]}
        dreams = {"word": "Träume", "pos": "noun", "lang_code": "de", "senses": [{"glosses": ["dreams"]}],
                  "forms": [{"form": "Träume", "tags": ["nominative", "singular"]}, {"form": "Träumen", "tags": ["dative", "plural"]}]}

        def weights_of(build):
            return dict(build.query("SELECT name, weight FROM wline WHERE spelling='Träume'"))
        found = form_lines([dream, plural], [dreams], subtitles="träume 4600\n", then=weights_of)
        self.assertEqual(sorted(found), ["Traum/noun/der", "Träume/noun"])
        self.assertLess(found["Träume/noun"] * 100, found["Traum/noun/der"])

    def test_the_usual_gender_and_plural_stand_first(self):
        def treebank(form, gender):
            return labelled((form, form, "NOUN")).replace("\tNOUN\t_\t_", f"\tNOUN\t_\tGender={gender}") * 6
        rows = [noun("Mensch", "neuter", "Menscher", "woman"), noun("Mensch", "masculine", "Menschen", "human"),
                noun("Mutter", "feminine", "Muttern", "nut", {"etymology_texts": ["Metapher"]}),
                noun("Mutter", "feminine", "Mütter", "mother", {"etymology_texts": ["althochdeutsch muoter"]})]
        found = form_lines(rows, subtitles="mensch 900\nmutter 900\nmütter 1000\nmuttern 40\n", treebank=treebank("Mensch", "Masc"))
        self.assertEqual([name for name, *_ in found["mensch"]], ["Mensch/noun/der", "Mensch/noun/das"])
        self.assertEqual([name for name, *_ in found["mutter"]], ["Mutter/noun/die/Mütter", "Mutter/noun/die/Muttern"])

    def test_a_capital_does_not_take_the_count_of_the_common_word(self):
        two = {"word": "zwei", "pos": "num", "lang_code": "de", "senses": [{"glosses": ["x"]}]}
        declined = {"word": "zweien", "pos": "num", "lang_code": "de", "tags": ["form-of"],
                    "senses": [{"glosses": ["x"], "tags": ["dative", "plural"], "form_of": [{"word": "zwei"}]}]}
        found = form_lines([noun("Zwei", "feminine", "Zweien"), two, declined], subtitles="zwei 1000\n",
                           treebank=labelled(("zwei", "zwei", "NUM")))
        self.assertEqual([name for name, *_ in found["zwei"]], ["zwei/numeral", "Zwei/noun/die"])

    def test_a_faded_word_keeps_its_own_form_and_loses_that_of_a_living_word(self):
        faded = {"word": "zween", "pos": "num", "lang_code": "de", "senses": [{"glosses": ["two"], "tags": ["dated"]}],
                 "forms": [{"form": "zwei", "tags": ["neuter", "nominative"]}]}
        living = {"word": "zwei", "pos": "num", "lang_code": "de", "senses": [{"glosses": ["two"]}]}
        found = form_lines([], [faded, living])
        self.assertEqual([name for name, *_ in found["zwei"]], ["zwei/numeral"])
        self.assertEqual([name for name, *_ in found["zween"]], ["zween/numeral"])

    def test_a_separable_verb_is_only_listed_under_forms_written_together(self):
        main = ["separable", "third-person", "singular", "present", "active", "indicative"]
        rows = [verb("fahren", [("fährt", main[1:])]),
                verb("umfahren", [("fährt um", main + ["main-clause"]), ("umfährt", main + ["subordinate-clause"])],
                     tags=["separable"])]
        found = form_lines(rows)
        self.assertEqual(found["fährt"], [("fahren/verb", "fährt", "pi3s")])
        self.assertEqual(found["umfährt"], [("umfahren/verb/sep", "umfährt", "pi3s+")])
        self.assertEqual(form_lines([verb("Recht haben", [("habe Recht", main)])]).get("habe"), None)

    def two_pieces(self, lemma, prefix, finite, imperative):
        main = ["separable", "present", "active", "singular"]
        return verb(lemma, [(f"{finite} {prefix}", main + ["third-person", "indicative", "main-clause"]),
                            (prefix + finite, main + ["third-person", "indicative", "subordinate-clause"]),
                            (f"{imperative} {prefix}!", main + ["second-person", "imperative"])], tags=["separable"])

    def test_a_separable_verb_without_a_base_verb_has_lines_for_its_first_piece(self):
        found = form_lines([self.two_pieces("anstrengen", "an", "strengt", "streng")])
        self.assertEqual(found["strengt"], [("anstrengen/verb/sep", "strengt", "pi3s-")])
        self.assertEqual(found["streng"], [("anstrengen/verb/sep", "streng", "imp-s-")])
        self.assertEqual(found["anstrengt"], [("anstrengen/verb/sep", "anstrengt", "pi3s+")])

    def test_the_first_piece_is_read_off_the_joined_form_where_only_that_is_given(self):
        row = verb("aufschlauen", [("aufschlaut", ["separable", "present", "active", "singular", "third-person", "indicative",
                                                   "subordinate-clause"])], tags=["separable"])
        self.assertEqual(form_lines([row])["schlaut"], [("aufschlauen/verb/sep", "schlaut", "pi3s-")])

    def test_a_base_verb_without_a_table_takes_its_forms_from_its_separable_verb(self):
        found = form_lines([verb("ahmen", []), self.two_pieces("nachahmen", "nach", "ahmt", "ahm")])
        self.assertEqual(found["ahmt"], [("ahmen/verb", "ahmt", "pi3s")])
        self.assertEqual(found["ahm"], [("ahmen/verb", "ahm", "imp-s")])

    def old_spelling(self, word, target):
        return {"word": word, "pos": "verb", "lang_code": "de", "tags": ["alt-of", "obsolete"], "senses": [{"alt_of": [{"word": target}]}]}

    def test_an_old_spelling_without_a_table_is_regular_only_when_its_usual_word_is(self):
        past = ["third-person", "singular", "past", "active", "indicative"]
        rows = [verb("telefonieren", [("telefonierte", past)]), self.old_spelling("telephonieren", "telefonieren"),
                verb("antelephonieren", [], tags=["separable"]),
                verb("gehen", [("ging", past)]), self.old_spelling("gehn", "gehen"), verb("angehn", [], tags=["separable"])]
        found = form_lines(rows)
        self.assertEqual(found["telephoniert"], [("telefonieren/verb", "telephoniert", "imp-p pi3s pi2p")])
        self.assertIn("telephonierte", found)
        self.assertNotIn("gehte", found)

    def test_a_base_without_any_table_is_regular(self):
        found = form_lines([verb("samen", []), verb("ansamen", [], tags=["separable"])])
        self.assertEqual(found["samte"][0][0], "samen/verb")

    def test_joined_forms_without_a_mark_of_the_source_give_the_first_piece_too(self):
        past, now = ["third-person", "singular", "past", "active", "indicative"], ["third-person", "singular", "present", "active"]
        found = form_lines([verb("teilen", [("teilte", past)]), self.old_spelling("theilen", "teilen"),
                            verb("mittheilen", [("mittheilt", now + ["indicative"])], tags=["separable"])])
        self.assertIn("teilen/verb", {name for name, *_ in found["theilt"]})
        self.assertIn("teilen/verb", {name for name, *_ in found["theilte"]})

    def test_a_participle_with_ge_inside_shows_that_the_verb_is_separable(self):
        upload = self.two_pieces("uploaden", "up", "loadet", "load")
        upload["forms"].append({"form": "upgeloadet", "tags": ["participle", "perfect"]})
        found = form_lines([verb("uploaden", []), upload])
        self.assertEqual(found["loadet"], [("uploaden/verb/sep", "loadet", "pi3s-")])

    def test_a_verb_that_also_stands_without_a_prefix_gets_no_first_piece(self):
        right, wrong = verb("machinieren", []), self.two_pieces("machinieren", "ma", "chiniert", "chinier")
        self.assertNotIn("chiniert", form_lines([right, wrong]))

    def test_a_reflexive_verb_is_not_its_own_prefix(self):
        row = verb("sputen", [("sich sputen", ["present", "third-person", "plural"])])
        english = {**row, "senses": [{"glosses": ["to hurry"]}]}
        self.assertEqual(list(built([row], [english])[0]), ["sputen/verb"])

    def test_every_verb_without_a_base_that_shares_the_first_piece_has_its_line(self):
        found = form_lines([self.two_pieces("abtörnen", "ab", "törnt", "törn"), self.two_pieces("antörnen", "an", "törnt", "törn")])
        self.assertEqual({(name, codes) for name, _, codes in found["törnt"]},
                         {("abtörnen/verb/sep", "pi3s-"), ("antörnen/verb/sep", "pi3s-")})

    def test_another_word_of_the_form_keeps_its_weight_and_stands_first(self):
        word = {"word": "strengt", "pos": "adv", "lang_code": "de", "senses": [{"glosses": ["x"]}]}
        rows, treebank = [self.two_pieces("anstrengen", "an", "strengt", "streng"), word], labelled(("strengt", "anstrengen", "VERB"))
        found = form_lines(rows, subtitles="strengt 1000\n", treebank=treebank)
        self.assertEqual([name for name, *_ in found["strengt"]], ["strengt/adverb", "anstrengen/verb/sep"])

    def test_an_obsolete_base_verb_keeps_the_form_that_joins_lead_from(self):
        base = verb("ahmen", [("ahmt", ["third-person", "singular", "present", "active", "indicative"])])
        base["senses"][0]["tags"] = ["obsolete"]
        found = form_lines([base, self.two_pieces("nachahmen", "nach", "ahmt", "ahm")])
        self.assertEqual(found["ahmt"], [("ahmen/verb", "ahmt", "pi3s")])

    def test_small_words_have_their_basic_form_and_other_words_of_the_form_stand_behind(self):
        einig = {"word": "einig", "pos": "adj", "lang_code": "de", "senses": [{"glosses": ["x"]}],
                 "forms": [{"form": "einige", "tags": ["strong", "nominative", "singular", "feminine"]}]}
        found = form_lines([einig], subtitles="einige 100\n", treebank=labelled(("einige", "einige", "DET")))
        self.assertEqual([name for name, *_ in found["einige"]], ["einige/determiner", "einig/adjective"])
        for form, lemma in (("viele", "viel"), ("viel", "viel"), ("wenig", "wenig"), ("alles", "alle"), ("beiden", "beide"),
                            ("mehreren", "mehrere"), ("manche", "mancher"), ("manch", "mancher"), ("welch", "welcher"),
                            ("solch", "solcher"), ("all", "alle"), ("wenigsten", "wenig"), ("unsre", "unser"),
                            ("jedem", "jeder")):
            self.assertEqual(found[form][0][0], f"{lemma}/determiner", form)

    def test_an_ordinal_of_both_sources_is_one_word_and_takes_the_count_of_the_treebank(self):
        german = {"word": "erste", "pos": "num", "lang_code": "de", "senses": [{"glosses": ["x"]}]}
        english = {"word": "erste", "pos": "adj", "lang_code": "de", "senses": [{"glosses": ["first"]}]}
        found = form_lines([german, noun("Erste", "feminine", "Ersten")], [english], "erste 100\n",
                           labelled(("erste", "erst", "ADJ")))
        self.assertEqual([name for name, *_ in found["erste"]], ["erste/numeral", "Erste/noun/die"])

    def test_an_old_spelling_leads_to_its_own_word_not_to_another_one(self):
        that = {"word": "dass", "pos": "conj", "lang_code": "de", "senses": [{"glosses": ["x"]}]}
        old = {"word": "daß", "pos": "conj", "lang_code": "de", "senses": [
            {"glosses": [f"obsolete spelling of {target}"], "alt_of": [{"word": target}]} for target in ("das", "dass")]}
        spoken = {"word": "es", "pos": "article", "lang_code": "de", "senses": [
            {"glosses": ["alternative form of das"], "alt_of": [{"word": "das"}]}]}
        found = form_lines([that], [old, spoken])
        self.assertEqual({(name, spelling) for name, spelling, _ in found["dass"]}, {("dass/conjunction", "dass"), ("dass/conjunction", "daß")})
        self.assertEqual({name for name, *_ in found["es"]}, {"es/pronoun"})

    def test_the_region_of_a_word_without_a_translation_is_kept(self):
        import lexicon
        build = lexicon.Build.__new__(lexicon.Build)
        build.entry_weight, build.names = Counter(), NameList()
        entry = build.finish({"lemma": "heuer", "class": "adverb", "regionsBySense": [["AT"], ["CH", "AT"]]}, "heuer/adverb")
        self.assertEqual(entry["region"], ["AT", "CH"])
        entry = build.finish({"lemma": "nun", "class": "adverb", "regionsBySense": [["AT"], []]}, "nun/adverb")
        self.assertNotIn("region", entry)

    def test_a_word_says_that_it_has_a_meaning_but_never_which(self):
        import lexicon
        build = lexicon.Build.__new__(lexicon.Build)
        build.entry_weight, build.names = Counter(), NameList()
        build.names.define("gift/adverb", [{"text": "ein Beispiel"}])
        entry = build.finish({"lemma": "gift", "class": "adverb", "senses": [{"glosses": ["x"], "source": "en"}]}, "gift/adverb")
        self.assertEqual(entry, {"lemma": "gift", "class": "adverb", "hasMeaning": True, "anchors": [token("ein Beispiel")], "weight": 0})


class FormOfRows(unittest.TestCase):
    def test_a_form_of_row_goes_only_where_it_cannot_be_wrong(self):
        import lexicon
        build = lexicon.Build.__new__(lexicon.Build)
        build.counts = Counter()
        build.by_lemma_class = {("Bank", "noun"): ["Bank/noun/die/Banken", "Bank/noun/die/Bänke"],
                                ("sehen", "verb"): ["sehen/verb"], ("viel", "adverb"): ["viel/adverb"]}
        tabled = {"Bank/noun/die/Banken", "Bank/noun/die/Bänke", "sehen/verb"}
        self.assertEqual(build.form_of_targets("Bank", "noun", tabled), [])
        self.assertEqual(build.form_of_targets("sehen", "verb", tabled), ["sehen/verb"])
        self.assertEqual(build.form_of_targets("viel", "adjective", tabled), ["viel/adverb"])
        self.assertEqual(build.form_of_targets("Quatsch", "noun", tabled), [])


class SmallWords(unittest.TestCase):
    def test_every_form_of_the_closed_list_has_a_code_and_zum_has_both_readings(self):
        entries = {e["id"]: e for e in smallwords.all_entries()}
        for entry in entries.values():
            for spelling, code in entry["forms"]:
                self.assertTrue(spelling and code, entry["id"])
        self.assertEqual(len(entries["zum/contraction"]["contracts"]), 2)
        self.assertIn(("'ne", "f-ns"), entries["ein/article"]["forms"])
        der = dict((code, spelling) for spelling, code in entries["der/article"]["forms"])
        self.assertEqual((der["m-as"], der["f-gs"], der["dp"]), ("den", "der", "den"))
        self.assertIn(("eurem", "m-ds"), entries["euer/determiner"]["forms"])


if __name__ == "__main__":
    unittest.main()
