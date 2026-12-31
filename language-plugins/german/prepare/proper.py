"""Names of people and places. They are found in a text as names and are never words to learn, so they get lines of
their own in `form/` and no entry. The dictionaries say what a name is the name of; where a name is also a word, the
treebank says which of the two is usual."""
import re
from collections import Counter, defaultdict

from fold import fold

TITLES = {"Toponym": "place", "Vorname": "first", "Nachname": "family", "Eigenname": "other"}
SORT_OF = {"place": "place", "first": "person", "family": "person", "other": "other"}
CASES = {"nominative", "genitive", "dative", "accusative"}
OTHER_WORD = {"variant", "alternative", "abbreviation", "diminutive", "augmentative", "obsolete", "archaic"}
LEADS = re.compile(r"^(?:\((?:das|der|die|des|dem|den)\)|das|der|die|des|dem|den|ein|eine|eines|einem|einen|einer) ")
SPELLED = re.compile(r"[^\W\d_]+(?:[-' ][^\W\d_]+)*")
NAMED_AFTER = re.compile(r"^German (?:[a-z]+ )?(given names|surnames)\b")
PLACES = re.compile(r"^de:(?:Places|Cities|Towns|Villages|Municipalities|Districts|Rivers|Countries|States|Islands|Mountains|"
                    r"Lakes|Seas|Cantons|Regions|Continents|Provinces|Boroughs|Neighborhoods|Neighbourhoods|Valleys|Counties)\b")
PREPOSITIONS = {"in", "nach", "aus", "bei"}
MOST_WORDS, LONGEST_LIST = 4, 300
ENOUGH = 3
# Films hardly ever show a word of less than this weight.
SELDOM = 10


def spellings(word: str, forms: list[dict]) -> list[str]:
    """The basic form, and each case that the table has. A table that names none leaves the genitive, which is regular.
    `forms` is empty for a person: *Frieden* is no form of *Frieda* any more."""
    out = [word]
    for form in forms:
        tags = set(form.get("tags", []))
        if tags & CASES and not tags & OTHER_WORD:
            out.append(LEADS.sub("", form["form"]))
    if len(out) == 1 and not word.endswith(("s", "ß", "x", "z")):
        out.append(word + "s")
    return [text for text in dict.fromkeys(out) if is_usable(text)]


def is_usable(text: str) -> bool:
    return bool(SPELLED.fullmatch(text)) and text[0].isupper() and len(text) > 1 and len(text.split()) <= MOST_WORDS


def german(row: dict) -> list[tuple]:
    """("name", name, kind, article, translations, spellings) of a row of German Wiktionary, and one for each variant."""
    kind = TITLES.get(row.get("pos_title"))
    word = row.get("word", "")
    if kind is None or not is_usable(word) or "form-of" in row.get("tags", []):
        return []
    genders = {"masculine": "der", "feminine": "die", "neuter": ""}
    found = [genders[tag] for tag in row.get("tags", []) if tag in genders]
    article = found[0] if kind == "place" and len(found) == 1 else ""
    forms = row.get("forms", [])
    out = [("name", word, kind, article, len(row.get("translations", [])),
            spellings(word, forms if SORT_OF[kind] != "person" else []))]
    for form in forms:
        if {"variant", "alternative"} & set(form.get("tags", [])) and " " not in form["form"] and is_usable(form["form"]):
            out.append(("name", form["form"], kind, "other", 0, spellings(form["form"], [])))
    return out


def english(row: dict) -> list[tuple]:
    """The same of English Wiktionary, which says in its categories what a name is the name of."""
    word = row.get("word", "")
    if row.get("pos") != "name" or not is_usable(word):
        return []
    kinds = []
    for sense in row.get("senses", []):
        if sense.get("form_of") or not sense.get("glosses"):
            continue
        said = [c.get("name", "") if isinstance(c, dict) else c for c in sense.get("categories", [])]
        person = next((m[1] for m in map(NAMED_AFTER.match, said) if m), None)
        if person:
            kinds.append("first" if person == "given names" else "family")
        else:
            kinds.append("place" if any(map(PLACES.match, said)) else "other")
    known = [kind for kind in kinds if kind != "other"] or kinds[:1]
    return [("name", word, kind, "", 0, spellings(word, row.get("forms", []) if SORT_OF[kind] != "person" else []))
            for kind in dict.fromkeys(known)]


def seen(path) -> dict[str, Counter]:
    """How the treebank uses each word. Inside a sentence with a capital: as a `name` or a `word`, `led` by an article or
    an adjective or `bare`, and `after` a preposition that places stand behind. In small letters: `small`."""
    out = defaultdict(Counter)
    before = None
    with open(path, encoding="utf-8") as stream:
        for line in stream:
            columns = line.rstrip("\n").split("\t")
            if len(columns) != 10:
                before = before if line.strip() else None
                continue
            if not columns[0].isdigit():
                continue
            form, cls = columns[1], columns[3]
            if form[:1].islower():
                out[form]["small"] += 1
            elif before:
                what = "name" if cls == "PROPN" else "word"
                out[form][what, "led" if before[1] in ("DET", "ADJ", "NUM") else "bare"] += 1
                out[form][what, "after"] += before[1] == "ADP" and before[0].lower() in PREPOSITIONS
            before = (form, cls)
    return out


def beside_a_word(translations: int, use: Counter, word: dict, shared: bool) -> list[str]:
    """Where the name comes before the word of the same spelling: `mostly` everywhere, `alone` without an article,
    `there` after a preposition of place, `one` where a counted noun would need an article. `word` says whether it is
    counted, how often any of its forms stands after such a preposition, into how many languages it is translated, and
    its weight.
    `shared`: a place with the name of a person, so that only the preposition shows which of them the treebank means."""
    names, words = (use[what, "led"] + use[what, "bare"] for what in ("name", "word"))
    names = use["name", "after"] if shared else names
    known = translations > word["translations"] or word["weight"] < SELDOM
    mostly = names > words and (names >= ENOUGH or known) or not names + words and known
    codes = ["mostly"] if mostly else []
    if mostly or use["name", "bare"] > use["word", "bare"] and names >= ENOUGH:
        codes.append("alone")
    after = use["name", "after"]
    if after >= 2 and after > word["after"] or not word["after"] and (mostly or names >= ENOUGH):
        codes.append("there")
    if word["counted"] and not use["word", "bare"]:
        codes.append("one")
    return codes


def lines(rows, use: dict[str, Counter], word_of) -> dict[str, list[str]]:
    """Folded last word of a name -> its lines for `form/`. `rows` as `german` gives them, without the first field;
    `word_of(spelling)` is what `beside_a_word` needs to know about the word of that spelling."""
    names = {}
    for name, kind, article, translations, forms in rows:
        one = names.setdefault((name, SORT_OF[kind]), {"kinds": set(), "article": article, "translations": 0, "forms": []})
        one["kinds"].add(kind)
        if one["article"] == "other":
            one["article"] = article
        one["translations"] = max(one["translations"], translations)
        one["forms"] += [form for form in forms if form not in one["forms"]]
    out = defaultdict(list)
    for (name, sort), one in sorted(names.items()):
        for spelling in one["forms"]:
            word = None if " " in spelling else word_of(spelling)
            if word and "other" in (sort, one["article"]):
                continue
            used = use.get(spelling, Counter())
            shared = sort == "place" and (name, "person") in names
            codes = beside_a_word(one["translations"], used, word, shared) if word else []
            small = use.get(spelling.lower(), Counter())["small"]
            codes += ["starts"] if not word and used["name", "led"] + used["name", "bare"] > small else []
            person = names.get((name, "person"))
            if sort == "place" and person and one["translations"] >= ENOUGH and one["translations"] > person["translations"]:
                codes.append("known")
            codes += sorted(one["kinds"] & {"first", "family"})
            codes += ["article"] if one["article"] in ("der", "die") else []
            out[fold(spelling.split()[-1])].append(f"{name}/name/{sort}\t{spelling}\t{' '.join(codes) or '-'}\t0")
    # *River* and *City* end more names than a text is worth being compared with.
    return {key: found for key, found in out.items() if len(found) <= LONGEST_LIST}
