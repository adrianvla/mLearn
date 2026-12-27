"""Weights: subtitle counts of a spelling, divided over its analyses by how often the treebank uses each."""
import math
from collections import Counter, defaultdict

CLASSES = {"NOUN": "noun", "VERB": "verb", "AUX": "verb", "ADJ": "adjective", "ADV": "adverb", "PRON": "pronoun",
           "DET": "determiner", "ADP": "preposition", "CCONJ": "conjunction", "SCONJ": "conjunction",
           "PART": "particle", "INTJ": "interjection", "NUM": "numeral"}
SAME_CLASS = {"article": "determiner", "determiner": "determiner", "pronoun": "pronoun"}
EVIDENCE = 10.0
PRIOR = 0.5
CAPITAL_PRIOR = 0.01
UNSEEN_CAPITAL_PRIOR = 0.25
MIN_GENDERS = 5
NOT_LIVING, NO_MEANING, ONLY_A_FORM = 0.02, 0.1, 0.0005


def treebank_counts(paths) -> Counter:
    """(spelling in lower case, lemma in lower case, class, number) of every word; a verb with a separated
    particle counts as the joined verb (stelle ... vor is vorstellen), and a word the treebank takes apart (im)
    as a contraction."""
    counts = Counter()
    for path in paths:
        sentence = []
        with open(path, encoding="utf-8") as stream:
            for line in stream:
                if line.startswith("#"):
                    continue
                if not line.strip():
                    count_sentence(sentence, counts)
                    sentence = []
                    continue
                columns = line.rstrip("\n").split("\t")
                if columns[0].isdigit():
                    sentence.append(columns)
                elif "-" in columns[0]:
                    for spelling in spellings(columns[1], columns[0].startswith("1-")):
                        counts[(spelling, columns[1].lower(), "contraction", "")] += 1
        count_sentence(sentence, counts)
    return counts


def spellings(form: str, first: bool) -> list[str]:
    """The word in lower case, and with = as it is written, unless it stands at the start of a sentence."""
    return [form.lower()] + ([] if first else ["=" + form])


def count_sentence(sentence, counts: Counter) -> None:
    particles = {}
    for columns in sentence:
        if columns[7] == "compound:prt":
            particles[columns[6]] = columns[2].lower()
    for columns in sentence:
        cls = CLASSES.get(columns[3])
        if cls is None:
            continue
        lemma = columns[2].lower()
        if cls == "verb" and columns[0] in particles:
            lemma = particles[columns[0]] + lemma
        number = next((f.split("=")[1] for f in columns[5].split("|") if f.startswith("Number=")), "")
        cls = SAME_CLASS.get(cls, cls)
        for spelling in spellings(columns[1], columns[0] == "1"):
            counts[(spelling, lemma, cls, number)] += 1
            if number:
                counts[(spelling, lemma, cls, "")] += 1


def gender_counts(path) -> Counter:
    """(noun in lower case, der, die or das) -> how often the treebank uses it with that gender."""
    articles = {"Gender=Masc": "der", "Gender=Fem": "die", "Gender=Neut": "das"}
    counts = Counter()
    with open(path, encoding="utf-8") as stream:
        for line in stream:
            columns = line.split("\t")
            if len(columns) > 5 and columns[3] == "NOUN":
                for feature in columns[5].split("|"):
                    if feature in articles:
                        counts[(columns[2].lower(), articles[feature])] += 1
    return counts


def usage(entries: list[tuple[str, dict]], genders: Counter, plural_count) -> dict[str, float]:
    """How usual each word of one spelling and class is beside the others. Nouns: the gender in the treebank and
    the count of their plurals where they differ. All: into how many languages German Wiktionary translates them,
    which grows with how usual a word is. A word whose meanings are all old, rare or regional gets almost nothing."""
    out = {}
    lemma = entries[0][1]["lemma"].lower()
    seen = {name: genders[(lemma, entry["gender"][0])] if entry.get("gender") else 0 for name, entry in entries}
    total = sum(genders[(lemma, article)] for article in ("der", "die", "das"))
    kinds = {tuple(entry.get("gender", [])[:1]) for _, entry in entries}
    plurals = {name: tuple(entry.get("plural", [])) for name, entry in entries}
    # A plural that looks like the singular (die Reiter) cannot be counted on its own.
    told_apart = len(set(plurals.values())) > 1 and all(
        p and lemma not in [plural.lower() for plural in p] for p in plurals.values())
    for name, entry in entries:
        value = (1.0 + entry.get("translations", 0)) / (1 + 0.01 * entry.get("rank", 0))
        if entry["class"] == "noun":
            by_gender = len(kinds) > 1 and total >= MIN_GENDERS
            if by_gender:
                value *= (seen[name] + 1) / (total + 3)
            if told_apart:
                value *= 1 + sum(plural_count(plural) for plural in plurals[name])
            elif len(kinds) > 1 and not by_gender:
                value *= value
        if not entry.get("living", True):
            value *= NOT_LIVING if entry.get("senses") else NO_MEANING
        out[name] = value
    return out


def subtitle_counts(path):
    """(word, count) of the subtitle list, which is written in lower case."""
    with open(path, encoding="utf-8") as stream:
        for line in stream:
            word, _, count = line.rstrip("\n").rpartition(" ")
            if word and count.isdigit():
                yield word, int(count)


def by_spelling(treebank: Counter) -> dict[str, dict[tuple[str, str], int]]:
    """spelling -> {(lemma, class): count}, without the split by number."""
    out = defaultdict(dict)
    for (spelling, lemma, cls, number), count in treebank.items():
        if not number:
            out[spelling][(lemma, cls)] = count
    return out


def by_word(treebank: Counter) -> Counter:
    """(lemma, class) -> how often the treebank uses the word in any form."""
    out = Counter()
    for (spelling, lemma, cls, number), count in treebank.items():
        if not number and not spelling.startswith("="):
            out[(lemma, cls)] += count
    return out


def same_lemma(ours: str, theirs: str) -> bool:
    """The treebank writes an ordinal without its ending: erst for erste."""
    return theirs in (ours, ours.removesuffix("e"))


def shares(lines: list[dict], treebank: Counter, spelled: dict, words: Counter) -> list[float]:
    """lines: dicts with low, spelling, lemma, cls, number, prior; spelled: `by_spelling` and words: `by_word` of
    the treebank. The treebank decides, a prior keeps unseen ones apart: a form it never shows more likely
    belongs to a word it often uses. The subtitle list is in lower case, so Sie and sie,
    Ihr and ihr are told apart by how the treebank writes them inside a sentence; nouns are always written with
    a capital and are matched in lower case. Where the treebank knows the word in small letters, a capital gets
    only what the treebank shows. A count whose class no line has (erste is an adjective there and a numeral
    here) goes to the lines of its lemma. Words of one spelling and class (der and das Mensch), which the
    treebank does not tell apart, are measured by their `usage`: the usual one keeps the score of the word, so that
    a third word does not overtake it, and the others get their part of it."""
    known_small = "=" + lines[0]["low"] in spelled
    exact = [(line["lemma"].lower(), SAME_CLASS.get(line["cls"], line["cls"])) for line in lines]
    # The treebank gives a variant spelling (ok) its own basic form or that of the usual word (okay).
    variants = [(line["variant"].lower(), cls) if line.get("variant") else None for line, (_, cls) in zip(lines, exact)]
    seen = []
    for line, (lemma, cls) in zip(lines, exact):
        written = line["low"] if cls == "noun" else "=" + line["spelling"]
        seen.append(float(treebank.get((written, lemma, cls, line["number"]), 0)))
        if variants[len(seen) - 1]:
            seen[-1] += treebank.get((written, *variants[len(seen) - 1], ""), 0)
    for written in dict.fromkeys(line["spelling"] for line in lines):
        for (lemma, cls), count in spelled.get("=" + written, {}).items():
            if (lemma, cls) in exact or (lemma, cls) in variants:
                continue
            takers = [i for i, line in enumerate(lines) if line["spelling"] == written and same_lemma(exact[i][0], lemma)]
            for i in takers:
                seen[i] += count / len(takers)
    scores = []
    for line, word, count in zip(lines, exact, seen):
        prior = PRIOR
        if line["spelling"] != line["low"]:
            prior = CAPITAL_PRIOR if known_small else UNSEEN_CAPITAL_PRIOR
        # A rare spelling (Au for Aue) is not as usual as its word.
        known = 0 if line.get("variant") else words[word]
        scores.append(EVIDENCE * count + prior * line["prior"] * (1 + math.log2(1 + known)))
    usual = defaultdict(float)
    for line in lines:
        word = (line["lemma"], line["cls"], line["spelling"])
        usual[word] = max(usual[word], line.get("usage", 0))
    for i, line in enumerate(lines):
        if most := usual[(line["lemma"], line["cls"], line["spelling"])]:
            scores[i] *= line.get("usage", 0) / most
    total = sum(scores)
    return [score / total for score in scores]
