"""Entries of both sources joined into the words of the package, each with its name (README, "Names")."""
import json
import re
from collections import Counter, defaultdict

import verbs
from labels import unique

INTERNAL = ("source", "label", "regionsBySense", "obsolete", "compound", "etymology", "partCandidates", "seqs",
            "faded", "twin")


class Stats:
    def __init__(self):
        self.counts = Counter()
        self.gender_disagreements = []
        self.plural_disagreements = []

    def example(self, kind: str, item) -> None:
        bucket = self.gender_disagreements if kind == "gender" else self.plural_disagreements
        if len(bucket) < 40:
            bucket.append(item)


def noun_key(entry: dict) -> str:
    if entry.get("gender"):
        return entry["gender"][0]
    if entry.get("pluralOnly") or (entry.get("plural") and not entry.get("gender")):
        return "pl"
    return ""


def meaning_words(entry: dict) -> set[str]:
    return {word for sense in entry.get("senses", []) for gloss in sense["glosses"]
            for word in re.findall(r"[a-z]{3,}", gloss.lower())} - {"the", "and", "for", "with", "someone", "something"}


def closest(english: dict, german: list[dict]) -> dict:
    """The German row that shares most words of meaning; the first one when none does."""
    words = meaning_words(english)
    return max(german, key=lambda d: len(words & meaning_words(d)))


def pair_english(german: list[dict], english: list[dict], cls: str) -> tuple[dict, list[dict]]:
    """Which German entry each English entry belongs to; the rest stand alone."""
    pairs, alone = defaultdict(list), []
    for e in english:
        match = None
        if cls == "noun":
            key = noun_key(e)
            same = [d for d in german if noun_key(d) == key] if key else list(german)
            plural = set(e.get("plural", []))
            overlap = [d for d in (same or german)
                       if (plural & set(d.get("plural", [])) if plural else same and not d.get("plural"))]
            if len(same) > 1 or not same:
                same = overlap or same
            if not same and len(german) == 1 and len(english) == 1 and not e.get("obsolete"):
                same = german
            match = closest(e, same) if same else None
        elif cls == "verb":
            same = [d for d in german if bool(d.get("separable")) == bool(e.get("separable"))]
            match = closest(e, same) if same else (german[0] if len(german) == 1 and e.get("separable") is None else None)
        elif german:
            match = closest(e, german)
        if match is None:
            alone.append(e)
        else:
            pairs[id(match)].append(e)
    return pairs, alone


def combine(german: dict | None, english: list[dict], stats: Stats) -> dict:
    base = dict(german) if german else dict(english[0])
    base["partCandidates"] = [e["parts"] for e in english if e.get("parts")] + ([german["parts"]] if german and german.get("parts") else [])
    base["compound"] = any(e.get("compound") for e in english) or bool(german and german.get("compound"))
    english_senses = [s for e in english for s in e.get("senses", [])]
    if english_senses:
        base["senses"] = english_senses
    base["asks"] = unique([a for e in ([german] if german else []) + english for a in e.get("asks", [])])
    base["seqs"] = ([("de", german["seq"])] if german else []) + [("en", e["seq"]) for e in english]
    if german:
        for e in english:
            for field in ("ipa", "auxiliary"):
                if not base.get(field) and e.get(field):
                    base[field] = e[field]
            if base["class"] == "noun":
                compare(base, e, stats)
            if base["class"] == "verb" and base.get("prefix") is None and e.get("prefix"):
                base["prefix"] = e["prefix"]
    return base


def compare(german: dict, english: dict, stats: Stats) -> None:
    """The German Wiktionary wins; a disagreement is counted and kept as an example."""
    if german.get("gender") and english.get("gender"):
        stats.counts["genderCompared"] += 1
        if set(german["gender"]) != set(english["gender"]):
            stats.counts["genderDisagree"] += 1
            stats.example("gender", (german["lemma"], german["gender"], english["gender"]))
    elif english.get("gender") and not german.get("gender"):
        german["gender"] = english["gender"]
        stats.counts["genderFromEnglish"] += 1
    if german.get("plural") and english.get("plural"):
        stats.counts["pluralCompared"] += 1
        if set(german["plural"]) != set(english["plural"]):
            stats.counts["pluralDisagree"] += 1
            stats.example("plural", (german["lemma"], german["plural"], english["plural"]))
    elif english.get("plural") and not german.get("plural"):
        german["plural"] = english["plural"]
        stats.counts["pluralFromEnglish"] += 1


def verb_mark(entry: dict, verb_lemmas: set[str], participles: list[str]) -> None:
    split = verbs.split_prefix(entry["lemma"], verb_lemmas, entry.get("prefix"))
    if split is None:
        stated = entry.get("separable")
        prefix = entry.get("prefix") or next((p for p in verbs.PREFIXES if entry["lemma"].startswith(p)), None)
        if stated is None or prefix is None:
            entry.pop("prefix", None)
            entry.pop("separable", None)
            return
        split = (prefix, None)
    entry["prefix"], entry["baseLemma"] = split
    entry["separable"] = verbs.is_separable(split[0], participles, entry.get("separable"))


def name(entry: dict) -> str:
    parts = [entry["lemma"], entry["class"]]
    if entry["class"] == "noun" and (key := noun_key(entry)):
        parts.append(key)
    if entry["class"] == "verb" and entry.get("prefix"):
        parts.append("sep" if entry["separable"] else "insep")
    return "/".join(parts)


def first_meaning(entry: dict) -> str:
    """The first English meaning as a mark: court (of justice) -> court."""
    for sense in entry.get("senses", []):
        for gloss in sense["glosses"]:
            mark = re.split(r"[;,/:]", re.sub(r"\([^)]*\)|\[[^\]]*\]", "", gloss))[0]
            if mark := re.sub(r"^(?:an?|the|to) (?=\S)", "", " ".join(mark.split())):
                return mark
    return ""


def by_origin(base_name: str, group: list[dict]) -> dict[str, dict]:
    """Rows a dictionary lists apart, told apart by their first meaning. A row with the meaning of another one
    joins that one, a row without a meaning joins the first."""
    marked = {}
    for entry in group:
        if mark := first_meaning(entry):
            if mark in marked:
                absorb(marked[mark], entry)
            else:
                marked[mark] = entry
    first = next(iter(marked.values()), group[0])
    for entry in group:
        if entry is not first and not first_meaning(entry):
            absorb(first, entry)
    if len(marked) < 2:
        return {base_name: first}
    for rank, entry in enumerate(marked.values()):
        entry["twin"] = rank
    return {f"{base_name}/={mark}": entry for mark, entry in marked.items()}


def absorb(target: dict, other: dict) -> None:
    seen = {tuple(s["glosses"]) for s in target.get("senses", [])}
    for sense in other.get("senses", []):
        if tuple(sense["glosses"]) not in seen:
            target.setdefault("senses", []).append(sense)
            seen.add(tuple(sense["glosses"]))
    target["seqs"] = target["seqs"] + other["seqs"]
    target["asks"] = unique(target.get("asks", []) + other.get("asks", []))
    target["partCandidates"] = target.get("partCandidates", []) + other.get("partCandidates", [])
    for field in ("ipa", "gender", "plural", "auxiliary"):
        if not target.get(field) and other.get(field):
            target[field] = other[field]


def named(entries: list[dict]) -> dict[str, dict]:
    """Names for the words of one spelling and class; still-equal nouns get their plural, the
    rest their first meaning."""
    by_name = defaultdict(list)
    for entry in entries:
        by_name[name(entry)].append(entry)
    out = {}
    for base_name, group in by_name.items():
        if len(group) > 1 and group[0]["class"] == "noun":
            plurals = [tuple(e.get("plural", [])) for e in group]
            if len(set(plurals)) == len(plurals) and all(plurals):
                for entry in group:
                    out[f"{base_name}/{entry['plural'][0]}"] = entry
                continue
        out.update(by_origin(base_name, group))
    return out


def build(db, owned: set[tuple[str, str]], stats: Stats):
    """Yields (name, entry) in name order of each group; entry["seqs"] lists the staged rows it owns."""
    # English Wiktionary files ordinals as adjectives, the German one as numerals: one word, not two.
    db.execute("""UPDATE rec SET cls='numeral', data=json_set(data, '$.class', 'numeral')
                  WHERE src='en' AND cls='adjective'
                  AND EXISTS (SELECT 1 FROM rec d WHERE d.lemma=rec.lemma AND d.cls='numeral' AND d.src='de')
                  AND NOT EXISTS (SELECT 1 FROM rec d WHERE d.lemma=rec.lemma AND d.cls='adjective' AND d.src='de')""")
    verb_lemmas = {lemma for (lemma,) in db.execute("SELECT DISTINCT lemma FROM rec WHERE cls='verb'")}
    current, rows = None, []
    query = "SELECT lemma, cls, src, seq, data FROM rec ORDER BY lemma, cls, src, seq"
    for lemma, cls, src, seq, data in list_rows(db, query):
        if (lemma, cls) != current:
            if rows:
                yield from group(db, current, rows, owned, verb_lemmas, stats)
            current, rows = (lemma, cls), []
        entry = json.loads(data)
        entry["seq"] = seq
        rows.append((src, entry))
    if rows:
        yield from group(db, current, rows, owned, verb_lemmas, stats)


def list_rows(db, query):
    cursor = db.cursor()
    cursor.execute(query)
    while batch := cursor.fetchmany(5000):
        yield from batch


def group(db, key, rows, owned, verb_lemmas, stats):
    lemma, cls = key
    if key in owned:
        stats.counts["replacedBySmallWords"] += len(rows)
        return
    german = [e for src, e in rows if src == "de"]
    english = [e for src, e in rows if src == "en"]
    pairs, alone = pair_english(german, english, cls)
    entries = [combine(d, pairs.get(id(d), []), stats) for d in german]
    for e in alone:
        if german and e.get("obsolete"):
            stats.counts["englishObsoleteSkipped"] += 1
            continue
        stats.counts["englishOnly"] += 1
        entries.append(combine(None, [e], stats))
    for entry in entries:
        if cls == "verb":
            participles = [s for (s,) in db.execute(
                "SELECT spelling FROM sform WHERE src=? AND seq=? AND code='pp'", entry["seqs"][0])]
            verb_mark(entry, verb_lemmas, participles)
    for entry_name, entry in sorted(named(entries).items()):
        yield entry_name, entry
