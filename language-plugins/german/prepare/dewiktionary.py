"""One row of the German Wiktionary extract to plain records: an entry, form-of rows or a variant."""
import re
from collections import defaultdict

import expressions
import proper
import tagcodes
from labels import ODD_FORM, asks_from_label, regions_of, sense_tags
from names import plain

CLASSES = {"noun": "noun", "verb": "verb", "adj": "adjective", "adv": "adverb", "pron": "pronoun",
           "prep": "preposition", "postp": "preposition", "conj": "conjunction", "particle": "particle",
           "intj": "interjection", "num": "numeral", "det": "determiner", "prefix": "prefix", "suffix": "suffix"}
GENDER_ARTICLE = {"masculine": "der", "feminine": "die", "neuter": "das"}
FORM_PAGES = ("Konjugierte Form", "Deklinierte Form", "Komparativ", "Superlativ", "Partizip I", "Partizip II",
              "Erweiterter Infinitiv")
COMPOUND = re.compile(r"(?i)kompositum|zusammensetzung|zusammengesetzt|zusammenrückung|fugenelement")
FADED = {"obsolete", "archaic", "dated", "outdated"}
TRANSLATED = ("en", "fr", "ru")
SHORT_FOR = re.compile(r"(?i)\b(?:kurz(?:form|wort)?|kose(?:form|wort)|verkürzt|umgangssprachlich)\b[^:;]*?\b(?:für|von)\b:? ?[„‚]?([\wäöüß]+)")
SHORTENED = re.compile(r"(?i)\b(?:ge|ver)kürzt (?:aus|von) „?([\wäöüß]+)“?(?=[.,;]|$)")
PERSON = re.compile(r"(\d)\. Person (Singular|Plural)")


def word_class(row: dict) -> str | None:
    pos = row.get("pos")
    if pos == "abbrev":
        return "contraction" if row.get("pos_title") == "Kontraktion" else "abbreviation"
    if pos == "phrase" and " " not in row.get("word", ""):
        return next((CLASSES[t] for t in row.get("tags", []) if t in CLASSES), None)
    return CLASSES.get(pos)


def sense_numbers(index: str) -> set[str]:
    numbers = set()
    for piece in re.split(r"[,;]\s*", index or ""):
        piece = piece.strip()
        match = re.fullmatch(r"(\d+)\s*[–-]\s*(\d+)", piece)
        if match:
            numbers.update(str(n) for n in range(int(match[1]), int(match[2]) + 1))
        elif piece:
            numbers.add(re.match(r"\d*", piece)[0] or piece)
    return numbers


def ipa_list(row: dict) -> list[str]:
    found = []
    for sound in row.get("sounds", []):
        ipa = sound.get("ipa", "").strip("[]/ ")
        if ipa and ipa not in found:
            found.append(ipa)
    return found[:2]


def senses_from_translations(row: dict) -> list[dict]:
    english = [t for t in row.get("translations", []) if t.get("lang_code") == "en" and t.get("word")]
    senses = []
    used = set()
    for sense in row.get("senses", []):
        number = sense.get("sense_index")
        if not number:
            continue
        glosses = []
        for position, translation in enumerate(english):
            if number in sense_numbers(translation.get("sense_index", "")) and translation["word"] not in glosses:
                glosses.append(translation["word"])
                used.add(position)
        if glosses:
            labels = sense.get("tags", []) + sense.get("raw_tags", [])
            senses.append({"glosses": glosses[:6], "tags": sense_tags(labels), "region": regions_of(labels), "source": "de"})
    rest = [t["word"] for i, t in enumerate(english) if i not in used and not t.get("sense_index")]
    if rest:
        senses.append({"glosses": list(dict.fromkeys(rest))[:6], "tags": [], "region": [], "source": "de"})
    return senses


def agreement(said: str, definition: str) -> float:
    """How well the definition a translation repeats fits a numbered one."""
    ours, theirs = plain(said), plain(definition)
    if not ours or not theirs:
        return 0.0
    if ours in theirs or theirs in ours:
        return 1.0
    a, b = ({word for word in text.split() if len(word) > 2} for text in (ours, theirs))
    return len(a & b) / max(1, min(len(a), len(b)))


def numbered(row: dict) -> list[dict]:
    """The numbered meanings with what each means in other languages. A translation is `sure` of its number only if the
    definition it repeats agrees: numbers move (Bürger 1 became 1a and 1b), and some translations were left behind."""
    out, by_number = [], defaultdict(list)
    for sense in row.get("senses", []):
        labels = sense.get("tags", []) + sense.get("raw_tags", [])
        one = {"text": (sense.get("glosses") or [""])[-1], "tags": sense_tags(labels), "region": regions_of(labels), "languages": set()}
        if found := SHORT_FOR.search(" ".join([one["text"], *sense.get("raw_tags", [])])):
            one["shortFor"] = found[1]
        if number := sense.get("sense_index"):
            by_number[number].append(one)
        out.append(one)
    defined = list(out)
    for translation in row.get("translations", []):
        code, word, number = (translation.get(key, "") for key in ("lang_code", "word", "sense_index"))
        if not word:
            continue
        said = translation.get("sense", "")
        if number not in by_number:
            by_number[number].append({"text": "", "tags": [], "region": [], "languages": set()})
            out.append(by_number[number][0])
        one = max(by_number[number], key=lambda sense: agreement(said, sense["text"]))
        one["languages"].add(code)
        if code in TRANSLATED:
            own = agreement(said, one["text"])
            sure = own >= 0.3 and all(agreement(said, other["text"]) <= own + 0.3 for other in defined)
            one.setdefault(code, []).append([word, sure, translation.get("tags", []) + translation.get("raw_tags", [])])
    for one in out:
        one["languages"] = len(one["languages"])
    return out


def german_asks(row: dict) -> list[dict]:
    asks = []
    lemma = row["word"]
    for sense in row.get("senses", []):
        labels = list(sense.get("raw_tags", []))
        glosses = sense.get("glosses") or [""]
        if glosses[0].startswith("("):
            labels.append(glosses[0][1:glosses[0].find(")")])
        for label in labels:
            asks.extend(asks_from_label(label, lemma))
        tags = set(sense.get("tags", []))
        if "with-dative" in tags:
            asks.append({"case": "dat"})
        if "with-accusative" in tags:
            asks.append({"case": "acc"})
        if "reflexive" in tags and not any(a.get("reflexive") for a in asks):
            asks.append({"reflexive": True})
    return asks


def noun_facts(row: dict) -> tuple[list[str], list[str]]:
    genders = [GENDER_ARTICLE[t] for t in row.get("tags", []) if t in GENDER_ARTICLE]
    plurals = []
    for form in row.get("forms", []):
        tags = set(form.get("tags", []))
        if {"nominative", "plural"} <= tags and form["form"] not in plurals and not tags & tagcodes.SKIP_NOUN:
            if form["form"] not in ("—", "-", "–"):
                plurals.append(form["form"])
        if {"nominative", "singular"} <= tags and form.get("article") in ("der", "die", "das") and form.get("article") not in genders:
            genders.append(form["article"])
    return genders, plurals


def separable_by_origin(row: dict) -> bool | None:
    """Two verbs of one spelling share one page of forms with both conjugations (überziehen); then only the
    etymology of a row tells which one it is."""
    marks = {tag for form in row.get("forms", []) for tag in form.get("tags", [])} & {"separable", "inseparable"}
    if len(marks) < 2:
        return None
    texts = " ".join(row.get("etymology_texts", []))
    if "Verbzusatz" in texts:
        return True
    return False if "Derivat" in texts or "Präfix" in texts else None


def verb_facts(row: dict) -> dict:
    tags = set(row.get("tags", []))
    separable = True if "separable" in tags else False if "inseparable" in tags else None
    prefix = None
    auxiliary = []
    for form in row.get("forms", []):
        ftags = set(form.get("tags", []))
        if {"auxiliary", "perfect"} <= ftags and not form.get("source") and form["form"] in ("haben", "sein"):
            if form["form"] not in auxiliary:
                auxiliary.append(form["form"])
        if prefix is None and "present" in ftags and not form.get("source"):
            words = form["form"].split()
            if len(words) == 2 and words[1] != row["word"] and row["word"].startswith(words[1]):
                prefix, separable = words[1], True
    if separable is None:
        separable = separable_by_origin(row)
    if separable is None:
        for form in row.get("forms", []):
            ftags = form.get("tags", [])
            if "separable" in ftags or "inseparable" in ftags:
                separable = "separable" in ftags
                break
    return {"separable": separable, "prefix": prefix, "auxiliary": auxiliary}


def heading_forms(row: dict, prefix: str | None) -> dict[str, list[str]]:
    """The past and the participle a row names itself. Two verbs can share one page of forms: erschrecken with erschrak
    (to be frightened) and with erschreckte (to frighten)."""
    out = {}
    for form in row.get("forms", []):
        tags, words = set(form.get("tags", [])), form["form"].split()
        if form.get("source") or ODD_FORM & tags or len(words) > 1 and words[1:] != [prefix]:
            continue
        if tags == {"past"}:
            out.setdefault("ti3s", []).append(words[0])
        elif "participle-2" in tags and len(words) == 1:
            out.setdefault("pp", []).append(words[0])
    return out


def table_forms(row: dict, cls: str, facts: dict) -> list[tuple[str, str]]:
    forms = row.get("forms", [])
    flexion = [f for f in forms if str(f.get("source", "")).startswith("Flexion:")]
    chosen = flexion if flexion else [f for f in forms if not f.get("source")]
    separable, prefix = bool(facts.get("separable")), facts.get("prefix")
    if cls == "verb" and facts.get("separable") is not None:
        other = "inseparable" if separable else "separable"
        chosen = [f for f in chosen if other not in f.get("tags", [])]
    out = []
    participle = None
    if cls == "verb":
        for form in chosen:
            tags = set(form.get("tags", []))
            if tags & {"participle", "participle-2"} and tags & {"perfect", "past", "participle-2"} and " " not in form["form"]:
                participle = form["form"]
                break
    labelled = set()
    for form in chosen:
        found = form_codes(cls, form["form"], set(form.get("tags", [])), form.get("pronouns", []), prefix, separable, participle)
        if ODD_FORM & set(form.get("tags", [])):
            labelled.update(found)
        else:
            out.extend(found)
    odd = sorted(labelled - set(out))
    return out + odd, odd


def form_codes(cls, text, tags, pronouns, prefix, separable, participle=None) -> list[tuple[str, str]]:
    """Shared by both sources. A declined participle on a verb page gets `pp-<ending>`."""
    if cls == "noun":
        return tagcodes.noun_forms(text, tags)
    if cls == "verb":
        if tags & {"positive", "comparative", "superlative"}:
            if "positive" not in tags or not participle or "predicative" in tags:
                return []
            return [(word, "pp-" + code.split("-")[1]) for word, code in tagcodes.adjective_forms(text, tags)
                    if word.startswith(participle) and word != participle]
        return tagcodes.verb_forms(text, tags, pronouns, prefix, separable)
    if cls == "adjective":
        return tagcodes.adjective_forms(text, tags)
    if cls in ("determiner", "pronoun", "numeral", "article"):
        return tagcodes.determiner_forms(text, tags, cls == "pronoun")
    return []


def form_of_codes(cls: str, word: str, sense: dict) -> list[tuple[str, str]]:
    tags = set(sense.get("tags", [])) - {"form-of", "active"}
    gloss = (sense.get("glosses") or [""])[0]
    if cls == "noun":
        return tagcodes.noun_forms(word, tags)
    if cls == "adjective":
        if "Komparativ" in gloss:
            tags.add("comparative")
        if "Superlativ" in gloss:
            tags.add("superlative")
        for label, declension in (("starken", "strong"), ("schwachen", "weak"), ("gemischten", "mixed")):
            if label in gloss:
                tags.add(declension)
        return tagcodes.adjective_forms(word, tags)
    if cls == "verb":
        person = PERSON.search(gloss)
        if person:
            tags.add({"1": "first-person", "2": "second-person", "3": "third-person"}[person[1]])
            tags.add("singular" if person[2] == "Singular" else "plural")
        if "Konjunktiv II" in gloss:
            tags.add("subjunctive-ii")
        elif "Konjunktiv I" in gloss:
            tags.add("subjunctive-i")
        if "Partizip I" in gloss and "Partizip II" not in gloss:
            tags |= {"participle", "present"}
        if "Partizip II" in gloss:
            tags |= {"participle", "perfect"}
        if "Nebensatz" in gloss:
            tags.add("subordinate-clause")
        if "Imperativ" in gloss:
            tags.add("imperative")
        return tagcodes.verb_forms(word, tags, [], None, "Nebensatz" in gloss)
    if cls in ("determiner", "pronoun", "numeral"):
        return tagcodes.determiner_forms(word, tags, cls == "pronoun")
    return []


def every_sense(senses: list[dict], tags: set[str]) -> bool:
    return bool(senses) and all(tags & set(sense.get("tags", [])) for sense in senses)


def parse(row: dict) -> list[tuple]:
    """Records: ("entry", dict), ("formof", spelling, lemma, class, code), ("alt", spelling, target, kind, regions)."""
    word = row.get("word", "")
    if not word or row.get("lang_code") != "de":
        return []
    tags = set(row.get("tags", []))
    if "alt-of" in tags:
        out = []
        for sense in row.get("senses", []):
            for target in sense.get("alt_of", []):
                kind = "old" if "obsolete" in tags or "archaic" in tags else "other"
                out.append(("alt", word, target["word"], kind, regions_of(sense.get("tags", []))))
        return out
    cls = word_class(row)
    extra = [("phrase", word, numbered(row))] if " " in word and "form-of" not in tags and row.get("translations") else []
    if row.get("pos") == "name" or cls == "noun" and {"name", "proper-noun"} & tags:
        extra.append(("proper", word))
    extra += proper.german(row)
    glosses = [gloss for sense in senses_from_translations(row) for gloss in sense["glosses"]] if " " in word else []
    extra += [("expression", {"name": name, "glosses": list(dict.fromkeys(said))[:4], "listed": listed})
              for name, said, listed in expressions.from_german(row, glosses)]
    if cls is None:
        return extra
    if cls == "verb" and " " in word:
        return extra + ([("expression", {"name": word, "glosses": list(dict.fromkeys(glosses))[:4]})] if glosses else [])
    senses = row.get("senses", [])
    if "form-of" in tags or any(page in str(row.get("pos_title", "")) for page in FORM_PAGES):
        out = []
        for sense in row.get("senses", []):
            for target in sense.get("form_of", []):
                for spelling, code in form_of_codes(cls, word, sense):
                    old = ODD_FORM & (tags | set(sense.get("tags", [])))
                    out.append(("oldform" if old else "formof", spelling, target["word"], cls, code))
        return out
    entry = {"lemma": word, "class": cls, "source": "de", "ipa": ipa_list(row),
             "senses": senses_from_translations(row), "asks": german_asks(row),
             "label": row.get("raw_tags", []), "parts": [], "compound": False,
             "meant": numbered(row), "title": row.get("pos_title", "")}
    labels = [label for sense in row.get("senses", []) for label in sense.get("tags", []) + sense.get("raw_tags", [])]
    entry["regionsBySense"] = [regions_of(s.get("tags", []) + s.get("raw_tags", [])) for s in row.get("senses", [])]
    entry["obsolete"] = every_sense(senses, {"obsolete", "archaic"})
    entry["faded"] = every_sense(senses, FADED)
    facts = {}
    if cls == "noun":
        entry["gender"], entry["plural"] = noun_facts(row)
        if "Pluraletantum" in labels or "plural-only" in labels:
            entry["pluralOnly"] = True
    if cls == "verb":
        facts = verb_facts(row)
        entry.update(facts)
        entry["heading"] = heading_forms(row, facts.get("prefix"))
    texts = " ".join(row.get("etymology_texts", []))
    entry["translations"] = len(row.get("translations", []))
    entry["origin"] = " ".join(re.findall(r"\w+", re.sub(r"\^\([^)]*\)", "", texts).lower()))
    links = [target for _, target in row.get("etymology_links", []) if target]
    if links and (COMPOUND.search(texts) or cls == "verb"):
        entry["parts"] = links
        entry["compound"] = bool(COMPOUND.search(texts))
    entry["forms"], entry["odd"] = table_forms(row, cls, facts)
    extra += [("lead", word, found[1]) for text in row.get("etymology_texts", []) if (found := SHORTENED.search(text))]
    return [("entry", entry), *extra]
