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
    here) goes to the lines of its lemma."""
    known_small = "=" + lines[0]["low"] in spelled
    exact = [(line["lemma"].lower(), SAME_CLASS.get(line["cls"], line["cls"])) for line in lines]
    seen = []
    for line, (lemma, cls) in zip(lines, exact):
        written = line["low"] if cls == "noun" else "=" + line["spelling"]
        seen.append(float(treebank.get((written, lemma, cls, line["number"]), 0)))
    for written in dict.fromkeys(line["spelling"] for line in lines):
        for (lemma, cls), count in spelled.get("=" + written, {}).items():
            if (lemma, cls) in exact:
                continue
            takers = [i for i, line in enumerate(lines) if line["spelling"] == written and same_lemma(exact[i][0], lemma)]
            for i in takers:
                seen[i] += count / len(takers)
    scores = []
    for line, word, count in zip(lines, exact, seen):
        prior = PRIOR
        if line["spelling"] != line["low"]:
            prior = CAPITAL_PRIOR if known_small else UNSEEN_CAPITAL_PRIOR
        scores.append(EVIDENCE * count + prior * line["prior"] * (1 + math.log2(1 + words[word])))
    total = sum(scores)
    return [score / total for score in scores]
