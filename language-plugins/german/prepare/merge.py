"""Entries of both sources joined into the words of the package, each with its name (README, "Names")."""
import json
import re
from collections import Counter, defaultdict

import smallwords
import verbs
from labels import AGED, settled
from names import Names

INTERNAL = ("source", "label", "regionsBySense", "obsolete", "compound", "etymology", "partCandidates", "seqs",
            "faded", "origin", "numbers", "rank", "living", "translations", "heading", "meant", "title", "markedPlural")
ASKS_NOTHING = ("adverb", "conjunction", "interjection", "particle", "pronoun")
NOT_LIVING = {"obsolete", "archaic", "dated", "historical", "rare", "dialectal", "regional"}


class Stats:
    def __init__(self):
        self.counts = Counter()
        self.gender_disagreements = []
        self.replaced = defaultdict(list)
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


def squeezed(text: str) -> str:
    """bird cage, bird-cage and birdcage are one meaning."""
    return re.sub(r"[\s-]", "", text.lower())


def meaning_words(entry: dict) -> set[str]:
    glosses = [gloss.lower() for sense in entry.get("senses", []) for gloss in sense["glosses"]]
    return ({word for gloss in glosses for word in re.findall(r"[a-z]{3,}", gloss)}
            - {"the", "and", "for", "with", "someone", "something"}) | {squeezed(gloss) for gloss in glosses}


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
    # German Wiktionary says of a compound whether its first part is a verb: Kühlschrank is kühlen, not kühl.
    ours = [german["parts"]] if german and german.get("parts") else []
    theirs = [e["parts"] for e in english if e.get("parts")]
    base["partCandidates"] = ours + theirs if german and german.get("compound") else theirs + ours
    base["compound"] = any(e.get("compound") for e in english) or bool(german and german.get("compound"))
    english_senses = [s for e in english for s in e.get("senses", [])]
    if english_senses:
        base["senses"] = english_senses
    base["asks"] = settled(german.get("asks", []) if german else [], [a for e in english for a in e.get("asks", [])])
    base["origin"] = german.get("origin", "") if german else ""
    base["numbers"] = sorted({str(e["etymology"]) for e in english if e.get("etymology")})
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
    if len(german.get("gender", [])) > 1 and len(english.get("gender", [])) == 1 and english["gender"][0] in german["gender"]:
        # The German rows name two genders in the order of the alphabet, the English one the usual gender.
        german["gender"] = english["gender"] + [g for g in german["gender"] if g not in english["gender"]]
    if german.get("gender") and english.get("gender"):
        stats.counts["genderCompared"] += 1
        if set(german["gender"]) != set(english["gender"]):
            stats.counts["genderDisagree"] += 1
            stats.example("gender", (german["lemma"], german["gender"], english["gender"]))
    elif english.get("gender") and not german.get("gender"):
        german["gender"] = english["gender"]
        stats.counts["genderFromEnglish"] += 1
    german["markedPlural"] = german.get("markedPlural", []) + english.get("markedPlural", [])
    if german.get("plural") and english.get("plural"):
        stats.counts["pluralCompared"] += 1
        if set(german["plural"]) != set(english["plural"]):
            stats.counts["pluralDisagree"] += 1
            stats.example("plural", (german["lemma"], german["plural"], english["plural"]))
    elif english.get("plural") and not german.get("plural"):
        german["plural"] = english["plural"]
        stats.counts["pluralFromEnglish"] += 1


def usual_plurals(entry: dict) -> list[str]:
    """What is taught: without a plural that a source marks, unless there is no other. The names of words are made with
    all of them, so that a mark never changes a name."""
    plurals = entry.get("plural", [])
    return [plural for plural in plurals if plural not in entry.get("markedPlural", [])] or plurals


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


def grammar(entry: dict) -> set[str]:
    if entry["class"] == "noun":
        return set(entry.get("gender", [])) or {noun_key(entry)} - {""}
    return {"sep" if entry["separable"] else "insep"} if entry["class"] == "verb" and entry.get("prefix") else set()


def first_meaning(entry: dict) -> str:
    """The first English meaning without its remarks: court (of justice) -> court."""
    for sense in entry.get("senses", []):
        for gloss in sense["glosses"]:
            mark = re.split(r"[;,/:]", re.sub(r"\([^)]*\)|\[[^\]]*\]", "", gloss))[0]
            if mark := re.sub(r"^(?:an?|the|to) (?=\S)", "", " ".join(mark.split())):
                return mark
    return ""


def is_living(entry: dict) -> bool:
    """At least one meaning that is used today and everywhere."""
    return any(not NOT_LIVING & set(s.get("tags", [])) and not s.get("region") for s in entry.get("senses", []))


def another_word(a: dict, b: dict) -> bool:
    """Two rows are two words only if German Wiktionary gives each its own etymology, or English Wiktionary has
    them in different etymology sections. Two meanings or two tables of one word are not enough."""
    ours, theirs = a.get("origin", ""), b.get("origin", "")
    if ours and theirs and not ours.startswith(theirs) and not theirs.startswith(ours):
        return True
    return bool(a.get("numbers") and b.get("numbers") and not set(a["numbers"]) & set(b["numbers"]))


def same_meaning(a: dict, b: dict) -> bool:
    """birdcage and bird cage, nod and nod off."""
    ours, theirs = first_meaning(a).lower(), first_meaning(b).lower()
    if not ours or not theirs:
        return False
    return squeezed(ours) == squeezed(theirs) or ours.startswith(theirs + " ") or theirs.startswith(ours + " ")


def heads(entry: dict) -> set[str]:
    pieces = [piece for sense in entry.get("senses", []) for gloss in sense["glosses"]
              for piece in re.split(r"[;,]", re.sub(r"\([^)]*\)|\[[^\]]*\]", "", gloss.lower()))]
    return {squeezed(re.sub(r"^(?:an?|the|to) (?=\S)", "", piece.strip(" ."))) for piece in pieces} - {""}


def means_the_same(variant: dict, usual: dict) -> bool:
    """Photographie and Fotografie, but not bummeln (slack) and baumeln (hang slack), nor Münze (coin; mint, the
    building) and Minze (mint)."""
    return bool(heads({"senses": variant.get("senses", [])[:1]}) & heads(usual))


def words_of(group: list[dict], stats: Stats, names: Names) -> list[dict]:
    """The words behind the rows of one name. Rows of one word join; a second word that is not living is dropped, unless it
    has a name already: a new label (Hader, rags: regional) takes nothing from a learner."""
    words = []
    for entry in sorted(group, key=lambda e: not is_living(e)):
        same = next((w for w in words if same_meaning(w, entry)), None) or next(
            (w for w in words if not another_word(w, entry)), None)
        if same:
            absorb(same, entry)
        elif not words or is_living(entry) or names.knows(entry, words):
            words.append(entry)
        else:
            stats.counts["secondWordsNotLiving"] += 1
    return words


def absorb(target: dict, other: dict) -> None:
    seen = {tuple(s["glosses"]) for s in target.get("senses", [])}
    for sense in other.get("senses", []):
        if tuple(sense["glosses"]) not in seen:
            target.setdefault("senses", []).append(sense)
            seen.add(tuple(sense["glosses"]))
    target["seqs"] = target["seqs"] + other["seqs"]
    target["asks"] = settled([], target.get("asks", []) + other.get("asks", []))
    target["partCandidates"] = target.get("partCandidates", []) + other.get("partCandidates", [])
    target["numbers"] = sorted(set(target.get("numbers", [])) | set(other.get("numbers", [])))
    target["origin"] = target.get("origin") or other.get("origin", "")
    target["meant"] = target.get("meant", []) + other.get("meant", [])
    target["translations"] = target.get("translations", 0) + other.get("translations", 0)
    headings = [entry.get("heading") or {} for entry in (target, other)]
    target["heading"] = {code: list(dict.fromkeys(form for heading in headings for form in heading.get(code, [])))
                         for code in sorted(set().union(*headings))}
    for field in ("ipa", "gender", "auxiliary"):
        if not target.get(field) and other.get(field):
            target[field] = other[field]
    target["markedPlural"] = target.get("markedPlural", []) + other.get("markedPlural", [])
    if other.get("plural"):
        target["plural"] = list(dict.fromkeys(target.get("plural", []) + other["plural"]))


def in_order(senses: list[dict]) -> list[dict]:
    """English Wiktionary comes first; a translation from the German one stays only if it says something else (backen,
    stick). Every meaning is named once, without the limits of one of its uses. An old meaning is never the first:
    aufhören is to stop, not to listen up."""
    known = heads({"senses": [s for s in senses if s.get("source") == "en"]})
    out = {}
    for sense in sorted(senses, key=lambda s: (bool(AGED & set(s.get("tags", []))), s.get("source") == "de")):
        if known and sense.get("source") == "de" and heads({"senses": [sense]}) <= known:
            continue
        kept = out.setdefault((tuple(sense["glosses"]), json.dumps(sense.get("asks", []))), sense)
        if kept is not sense:
            for field in ("tags", "region"):
                kept[field] = [value for value in kept.get(field, []) if value in sense.get(field, [])]
    return list(out.values())


def usual_first(senses: list[dict], beginning: str) -> list[dict]:
    at = next((i for i, sense in enumerate(senses) if sense["glosses"][0].startswith(beginning)), 0)
    return senses[at:at + 1] + senses[:at] + senses[at + 1:]


def free_gender(entry: dict, entries: list[dict]) -> None:
    """der or das Bauer (cage) is named by the gender that the usual word, der Bauer, does not have."""
    genders = entry.get("gender", [])
    taken = {e["gender"][0] for e in entries
             if len(e.get("gender", [])) == 1 and e.get("translations", 0) >= entry.get("translations", 0)}
    if len(genders) > 1 and genders[0] in taken and (free := [g for g in genders if g not in taken]):
        entry["gender"] = free + [g for g in genders if g not in free]


def named(entries: list[dict], stats: Stats, names: Names) -> dict[str, dict]:
    """The words of one spelling and class with the names that the list of names keeps or gives."""
    for rank, entry in enumerate(entries):
        entry["rank"] = rank
        free_gender(entry, entries)
    by_name = defaultdict(list)
    for entry in entries:
        by_name[name(entry)].append(entry)
    words = []
    for base_name, rows in by_name.items():
        group = words_of(rows, stats, names) if len(rows) > 1 else rows
        for entry in group:
            words.append({"base": base_name, "grammar": grammar(entry), "plural": tuple(entry.get("plural", [])),
                          "meant": entry.get("meant", []), "first": first_meaning(entry), "entry": entry})
            entry["senses"] = in_order(entry.get("senses", []))
    given = names.name(entries[0]["lemma"], entries[0]["class"], words)
    out = {word_name: word["entry"] for word_name, word in zip(given, words)}
    if len(out) != len(words):
        raise ValueError(f"two words have one name: {given}")
    for entry_name, entry in out.items():
        entry["living"] = is_living(entry)
        if entry_name in smallwords.FIRST_MEANING:
            entry["senses"] = usual_first(entry["senses"], smallwords.FIRST_MEANING[entry_name])
        if entry_name in smallwords.HAND_MEANING:
            entry["senses"] = smallwords.hand(smallwords.HAND_MEANING[entry_name]) + entry["senses"]
        if entry["class"] in ASKS_NOTHING or entry_name in smallwords.AUXILIARIES:
            entry["asks"] = []
    return out


def build(db, owned: set[tuple[str, str]], stats: Stats, names: Names):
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
                yield from group(db, current, rows, owned, verb_lemmas, stats, names)
            current, rows = (lemma, cls), []
        entry = json.loads(data)
        entry["seq"] = seq
        rows.append((src, entry))
    if rows:
        yield from group(db, current, rows, owned, verb_lemmas, stats, names)


def list_rows(db, query):
    cursor = db.cursor()
    cursor.execute(query)
    while batch := cursor.fetchmany(5000):
        yield from batch


def group(db, key, rows, owned, verb_lemmas, stats, names):
    lemma, cls = key
    if key in owned or cls in ("pronoun", "determiner") and (lemma.lower(), cls) in owned:
        stats.counts["replacedBySmallWords"] += len(rows)
        stats.replaced[lemma] += [(e["title"], e["meant"]) for src, e in rows if src == "de"]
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
    for entry_name, entry in sorted(named(entries, stats, names).items()):
        yield entry_name, entry
