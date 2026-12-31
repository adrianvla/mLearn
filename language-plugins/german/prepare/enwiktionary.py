"""One row of the English Wiktionary extract (German words only) to the records of dewiktionary.parse,
plus ("expression", dict) and ("contraction", word, [[part, ...], ...])."""
import re

import proper
from dewiktionary import FADED, every_sense, form_codes, ipa_list
from labels import AGED, ODD_FORM, english_asks, regions_of, sense_tags

CLASSES = {"noun": "noun", "verb": "verb", "adj": "adjective", "adv": "adverb", "pron": "pronoun",
           "prep": "preposition", "postp": "preposition", "conj": "conjunction", "particle": "particle",
           "intj": "interjection", "num": "numeral", "det": "determiner", "article": "article",
           "contraction": "contraction", "prefix": "prefix", "suffix": "suffix"}
PHRASES = {"phrase", "prep_phrase", "proverb"}
GENDER_ARTICLE = {"m": "der", "f": "die", "n": "das"}
PART_TEMPLATES = {"com", "compound", "com+", "af", "affix", "prefix", "suffix", "confix", "surf"}
NO_MEANING = re.compile(r"(?i)^(inflection|plural|genitive|dative|accusative|nominative|singular|"
                        r"(first|second|third|first/third|second/third)-person|past participle|present participle|"
                        r"comparative degree|superlative degree|strong|weak|mixed)\b.*\bof\b")
ALT_KINDS = (("switzerland", "swiss"), ("swiss", "swiss"), ("formerly standard", "old"), ("obsolete", "old"),
             ("superseded", "old"), ("archaic", "old"), ("dated", "old"), ("pronunciation spelling", "spoken"),
             ("eye dialect", "spoken"), ("apocopic", "spoken"), ("nonstandard", "other"),
             ("alternative", "other"), ("rare", "other"), ("uncommon", "other"))
# Die Pärke is the usual plural in Switzerland, where a class may learn with this.
UNUSUAL = (ODD_FORM | {"uncommon"}) - {"alternative", "regional", "Switzerland", "Liechtenstein"}
SKIPPED_ALT = ("abbreviation", "initialism", "acronym", "clipping", "ellipsis", "misspelling", "symbol",
               "contraction", "letter-case", "short for")
SHORTENED = re.compile(r"(?i)\b(?:clipping|contraction|ellipsis|short) (?:of|for) ([\wäöüß]+)(?=[.,;]|$)")


def short(gloss: str) -> str:
    gloss = gloss.strip().rstrip(":").strip()
    if len(gloss) <= 140:
        return gloss
    cut = gloss.rfind(";", 0, 140)
    return gloss[:cut] if cut > 20 else gloss[:139].rstrip() + "…"


def alt_kind(gloss: str) -> str | None:
    lowered = gloss.lower()
    if "contraction of" in lowered and "+" not in lowered:
        return "spoken"
    if any(word in lowered for word in SKIPPED_ALT):
        return None
    return next((kind for word, kind in ALT_KINDS if word in lowered), "other")


def gender_of(row: dict) -> list[str]:
    for head in row.get("head_templates", []):
        match = re.match(rf"^{re.escape(row['word'])} ((?:[mfn](?: or [mfn])*)|p)\b", head.get("expansion", ""))
        if match:
            return [] if match[1] == "p" else [GENDER_ARTICLE[g] for g in match[1].split(" or ")]
    return []


def plurals_of(row: dict) -> list[str]:
    plurals = []
    for form in row.get("forms", []):
        tags = set(form.get("tags", []))
        if "plural" in tags and tags <= {"plural", "nominative", "definite", "indefinite"} and " " not in form["form"]:
            if form["form"] not in plurals and form["form"] not in ("-", "—"):
                plurals.append(form["form"])
    return plurals


def marked_plurals_of(row: dict) -> list[str]:
    """The plurals that are not the usual one: die Mädchens is nonstandard, die Jungs colloquial."""
    marked = [form["form"] for form in row.get("forms", []) if "plural" in form.get("tags", []) and UNUSUAL & set(form["tags"])]
    return list(dict.fromkeys(marked))


def verb_facts(row: dict) -> dict:
    separable, prefix = None, None
    expansion = " ".join(h.get("expansion", "") for h in row.get("head_templates", []))
    for head in row.get("head_templates", []):
        argument = str(head.get("args", {}).get("1", ""))
        stem = argument.split("<")[0]
        if "." in stem:
            prefix, separable = stem.split(".")[0], True
    for form in row.get("forms", []):
        words = form["form"].split()
        tags = set(form.get("tags", []))
        if ({"present", "third-person"} <= tags and len(words) == 2 and words[1] != row["word"]
                and row["word"].startswith(words[1])):
            prefix, separable = words[1], True
    auxiliary = [verb for verb in ("haben", "sein") if re.search(rf"auxiliary (?:\w+ or )?{verb}\b", expansion)]
    return {"separable": separable, "prefix": prefix, "auxiliary": auxiliary}


def parts_of(row: dict) -> tuple[list[str], bool]:
    for template in row.get("etymology_templates", []):
        if template.get("name") not in PART_TEMPLATES:
            continue
        arguments = template.get("args", {})
        parts = [str(arguments[key]) for key in sorted((k for k in arguments if k.isdigit() and int(k) >= 2), key=int)]
        parts = [part for part in parts if part]
        words = [part for part in parts if not part.startswith("-") and not part.endswith("-")]
        if len(parts) >= 2:
            return parts, len(words) >= 2
    return [], False


def contraction_parts(gloss: str) -> list[str] | None:
    match = re.search(r"(?i)contraction of ([\wäöüß']+(?: \+ [\wäöüß']+)+)", gloss)
    return match[1].split(" + ") if match else None


def parse(row: dict) -> list[tuple]:
    word = row.get("word", "")
    if not word or row.get("lang_code") != "de":
        return []
    pos = row.get("pos")
    if pos == "name":
        return proper.english(row)
    if pos in PHRASES or (" " in word and pos in ("verb", "noun", "adv", "adj", "conj", "intj")):
        senses = [short(s["glosses"][-1]) for s in row.get("senses", [])
                  if s.get("glosses") and not s.get("form_of") and not s.get("alt_of")]
        senses = [gloss for gloss in senses if gloss and not gloss.lower().startswith(("alternative form", "for non-idiomatic"))]
        return [("expression", {"name": word, "glosses": list(dict.fromkeys(senses))[:4]})] if senses else []
    cls = CLASSES.get(pos)
    if cls is None:
        return []
    out, senses, asks = [], [], []
    facts = verb_facts(row) if cls == "verb" else {}
    for sense in row.get("senses", []):
        glosses = sense.get("glosses") or []
        gloss = glosses[-1] if glosses else ""
        if sense.get("alt_of"):
            kind = alt_kind(gloss)
            for target in sense["alt_of"]:
                if kind:
                    out.append(("alt", word, re.split(r" (?:which|used|that) ", target["word"])[0], kind, regions_of(sense.get("tags", []))))
            out += [("lead", word, found[1])] if kind is None and (found := SHORTENED.search(gloss)) else []
            if kind is None and "contraction" in gloss.lower() and (pieces := contraction_parts(gloss)):
                out.append(("contraction", word, [pieces]))
            continue
        if sense.get("form_of"):
            tags = set(sense.get("tags", [])) - {"form-of"}
            for target in sense["form_of"]:
                if cls == "adverb":
                    out.append(("lead", word, target["word"]))
                for spelling, code in form_codes(cls, word, tags, [], None, "dependent" in tags):
                    if "dependent" in tags and cls == "verb" and not code.endswith("+") and code[:1] in "pt":
                        code += "+"
                    out.append(("oldform" if tags & ODD_FORM else "formof", spelling, target["word"], cls, code))
            continue
        if cls == "contraction" or (pieces := contraction_parts(gloss)):
            pieces = contraction_parts(gloss)
            if pieces:
                out.append(("contraction", word, [pieces]))
            continue
        if not gloss or "no-gloss" in sense.get("tags", []) or NO_MEANING.match(gloss):
            continue
        raw = " ".join(sense.get("raw_glosses", [])) or gloss
        qualifiers = re.findall(r"^\(([^)]*)\)", raw)
        labels = sense.get("tags", []) + sense.get("raw_tags", []) + [q.strip() for qs in qualifiers for q in qs.split(",")]
        # lachen with dative is poetic, to smile upon someone: true for that meaning, not for the word.
        if not (AGED | {"poetic", "literary", "rare", "regional", "dialectal"}) & set(labels):
            asks.extend(english_asks(raw))
        senses.append({"glosses": [short(gloss)], "tags": sense_tags(labels), "region": regions_of(labels),
                       "source": "en", "asks": english_asks(raw)})
    if cls == "contraction":
        return out
    entry = {"lemma": word, "class": cls, "source": "en", "ipa": ipa_list(row), "senses": senses, "asks": asks,
             "label": [], "etymology": row.get("etymology_number")}
    entry["obsolete"] = every_sense(senses, {"obsolete", "archaic"})
    # Internet slang from English (haten) must not own a form of a living word (hat) either.
    entry["faded"] = every_sense(senses, FADED) or bool(senses) and all("Internet" in s.get("tags", []) for s in row["senses"])
    if cls == "noun":
        entry["gender"], entry["plural"], entry["markedPlural"] = gender_of(row), plurals_of(row), marked_plurals_of(row)
    if cls == "verb":
        entry.update(facts)
    entry["parts"], entry["compound"] = parts_of(row)
    participle = next((f["form"] for f in row.get("forms", [])
                       if {"participle", "past"} <= set(f.get("tags", [])) and " " not in f["form"]), None)
    forms, labelled = [], set()
    for form in row.get("forms", []):
        found = form_codes(cls, form["form"], set(form.get("tags", [])), [], facts.get("prefix"), bool(facts.get("separable")), participle)
        if ODD_FORM & set(form.get("tags", [])):
            labelled.update(found)
        else:
            forms.extend(found)
    entry["odd"] = sorted(labelled - set(forms))
    forms += entry["odd"]
    # A page without a meaning is a form (wurde), or a word with its own table (Näschen, diminutive of Nase).
    if not senses and (len(set(forms)) < 2 or any(record[0] in ("formof", "oldform") for record in out)):
        return out
    entry["forms"] = forms
    if found := SHORTENED.match(row.get("etymology_text", "")):
        out.append(("lead", word, found[1]))
    out.append(("entry", entry))
    return out
