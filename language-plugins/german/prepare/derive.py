"""What is worked out instead of stored: compound parts, gender and plural from a last part or an ending,
and the verb forms a prefixed verb takes from its base."""
import re
from collections import Counter

import verbs

LINKS = ("s", "es", "n", "en", "e", "er", "ns", "ens")
ENDINGS = ("ung", "heit", "keit", "schaft", "ion", "tion", "tät", "ität", "chen", "lein", "ismus", "ist", "ment",
           "um", "ling", "ei", "erei", "ik", "ur", "enz", "anz", "nis", "tum", "sal", "eur", "ie", "age", "ade",
           "ette", "in", "or", "er", "el", "e", "ant", "ent", "at", "ent", "eit")
UMLAUT = re.compile(r"^(.*)(au|[aou])([^aeiouäöüy]*(?:e[lnr]?)?)$")
VOWELS = {"a": "ä", "o": "ö", "u": "ü", "au": "äu"}
MIN_NOUNS = 50
MIN_COMPOUNDS = 2
MIN_SHARE = 0.98


def candidates(part: str) -> list[str]:
    p = part.strip("-").lower()
    out = [p]
    for cut in ("en", "n", "e"):
        if p.endswith(cut) and len(p) > len(cut) + 2:
            out.append(p[:-len(cut)])
    out = sorted(dict.fromkeys(out), key=len, reverse=True)
    # Wort in Wörterbuch: the vowel changes as in the plural, and only where nothing else fits.
    return out + [changed for text in out if (changed := UMLAUT.sub(lambda m: m[1] + VOWELS[m[2]] + m[3], text, count=1)) != text]


def clean_links(word: str, links: list[str]) -> list[str]:
    """German etymology links hold the parts among other words; keep those found in the word, in order."""
    lowered = word.lower()
    out = []
    for link in links:
        if link == word or link in out:
            continue
        if link.startswith("-") and link.strip("-") in LINKS:
            out.append("-" + link.strip("-") + "-")
        elif len(link) >= 2 and any(c in lowered for c in candidates(link)):
            out.append(link)
    return out


def align(word: str, parts: list[str]) -> list[dict] | None:
    """The parts laid on the word, with linking letters: Arbeit·s·zimmer. None when they do not add up."""
    lowered, position, out = word.lower(), 0, []
    parts = [p for p in parts if p.strip("-")]
    for index, part in enumerate(parts):
        inner = index not in (0, len(parts) - 1)
        if (part.startswith("-") and part.endswith("-") and len(part) > 2) or (inner and part.lower() in LINKS):
            link = part.strip("-").lower()
            if not lowered.startswith(link, position):
                return None
            out.append({"text": word[position:position + len(link)], "link": True})
            position += len(link)
            continue
        last = index == len(parts) - 1
        found = None
        joins = ("",) + LINKS if out and not out[-1].get("link") else ("",)
        for candidate in candidates(part):
            for link in joins:
                end = position + len(link) + len(candidate)
                if lowered.startswith(link + candidate, position) and (not last or end == len(lowered)):
                    found = (link, candidate)
                    break
            if found:
                break
        if not found:
            return None
        link, candidate = found
        if link:
            out.append({"text": word[position:position + len(link)], "link": True})
            position += len(link)
        kind = "prefix" if part.endswith("-") else "suffix" if part.startswith("-") else "word"
        out.append({"text": word[position:position + len(candidate)], "lemma": part.strip("-"), "kind": kind})
        position += len(candidate)
    words = [p for p in out if p.get("kind") == "word"]
    return out if position == len(lowered) and words and len(out) >= 2 else None


def first_lines(text: str, found: Counter) -> list[str]:
    """What a text means as the first part of a compound, as the dictionary divides its own: Straf- is Strafe 40 times and
    strafen 3 times. One compound alone proves nothing, and a word much rarer than the first is left out."""
    most = max(found.values())
    usual = sorted(((count, name) for name, count in found.items() if count >= MIN_COMPOUNDS and count * 2 >= most),
                   key=lambda one: (-one[0], one[1]))
    return [f"{name}\t{text}\tfirst\t{count}" for count, name in usual]


def plural_rule(lemma: str, plural: str) -> tuple[str, str]:
    """A plural as (letters taken off, letters added): Zentrum -> (um, en)."""
    common = 0
    while common < min(len(lemma), len(plural)) and lemma[common] == plural[common]:
        common += 1
    return lemma[common:], plural[common:]


def ending_of(lemma: str, endings) -> str | None:
    lowered = lemma.lower()
    for ending in sorted(endings, key=len, reverse=True):
        if lowered.endswith(ending) and len(lowered) > len(ending) + 1:
            return ending
    return None


def ending_table(nouns) -> dict[str, dict]:
    """How often each ending holds in the dictionary. nouns: (lemma, gender, plural) of single-gender nouns."""
    genders, plurals = {e: Counter() for e in ENDINGS}, {e: Counter() for e in ENDINGS}
    for lemma, gender, plural in nouns:
        lowered = lemma.lower()
        for ending in set(ENDINGS):
            if lowered.endswith(ending) and len(lowered) > len(ending) + 1:
                if gender:
                    genders[ending][gender] += 1
                if plural:
                    plurals[ending][plural_rule(lemma, plural)] += 1
    table = {}
    for ending in sorted(set(ENDINGS)):
        g, p = genders[ending], plurals[ending]
        row = {"nouns": sum(g.values()), "withPlural": sum(p.values())}
        if g:
            gender, count = g.most_common(1)[0]
            row.update(gender=gender, genderShare=count / row["nouns"])
        if p:
            rule, count = p.most_common(1)[0]
            row.update(plural=list(rule), pluralShare=count / row["withPlural"])
        row["genderRule"] = row["nouns"] >= MIN_NOUNS and row.get("genderShare", 0) >= MIN_SHARE
        row["pluralRule"] = row["withPlural"] >= MIN_NOUNS and row.get("pluralShare", 0) >= MIN_SHARE
        table[ending] = row
    return table


def apply_plural(lemma: str, rule) -> str:
    taken, added = rule
    return (lemma[:-len(taken)] if taken else lemma) + added


def noun_reasons(entry: dict, last: dict | None, last_facts: dict | None, table: dict) -> None:
    """Sets genderFrom and pluralFrom where the value can be worked out; exceptions keep only their value."""
    gender, plural = entry.get("gender", []), entry.get("plural", [])
    if last and last_facts:
        prefix = entry["lemma"][:len(entry["lemma"]) - len(last["text"])]
        if gender and last_facts.get("gender") and gender[0] == last_facts["gender"][0]:
            entry["genderFrom"] = last["id"]
        if plural and last_facts.get("plural"):
            other = last_facts["plural"][0]
            expected = prefix + (other[0].lower() + other[1:] if last["text"][:1].islower() else other)
            if plural[0] == expected:
                entry["pluralFrom"] = last["id"]
    ending = ending_of(entry["lemma"], [e for e, row in table.items() if row["genderRule"] or row["pluralRule"]])
    if ending is None:
        return
    row = table[ending]
    if "genderFrom" not in entry and row["genderRule"] and gender and gender[0] == row["gender"]:
        entry["genderFrom"] = "-" + ending
    if "pluralFrom" not in entry and row["pluralRule"] and plural and plural[0] == apply_plural(entry["lemma"], row["plural"]):
        entry["pluralFrom"] = "-" + ending


def verb_reasons(entry: dict, forms: dict, base_name: str | None, base_forms: dict | None,
                 base_is_irregular: bool) -> None:
    """Stores past, participle and present only where they cannot be worked out."""
    prefix, separable = entry.get("prefix"), bool(entry.get("separable"))
    if base_name:
        entry["base"] = base_name
        regular = verbs.from_base(prefix, separable, verbs.weak(entry["baseLemma"]))
    else:
        regular = verbs.without_base(entry["lemma"], prefix, separable)
    if not forms or verbs.same(forms, regular):
        return
    if base_name and base_forms and base_is_irregular and verbs.same(forms, verbs.from_base(prefix, separable, base_forms)):
        entry["formsFrom"] = base_name
        return
    if forms.get("ti3s") and set(forms["ti3s"]) != set(regular["ti3s"]):
        entry["past"] = forms["ti3s"]
    if forms.get("pp") and set(forms["pp"]) != set(regular["pp"]):
        entry["participle"] = forms["pp"]
    present = [f for code in ("pi2s", "pi3s") for f in forms.get(code, []) if f not in regular[code]]
    if present:
        entry["present"] = list(dict.fromkeys(present))
