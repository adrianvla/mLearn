"""Draws the nouns and compounds that the package is measured with.

Usage: python3 -I material.py SOURCES OUTPUT

`nouns.jsonl` has the gender and plural of 1,000 random and the 1,000 most frequent nouns of German
Wiktionary. `compound-candidates.txt` has long nouns from real text that neither Wiktionary has; a
person or an independent agent decides which of them are compounds and how they are split.
"""
from concurrent.futures import ProcessPoolExecutor
from itertools import islice
from pathlib import Path
import gzip
import json
import random
import sys

GENDERS = {"der": "der", "die": "die", "das": "das"}
SEED = 20261225
WORKERS = 3
BATCH = 4000


def parse(lines):
    words, nouns = [], []
    for line in lines:
        row = json.loads(line)
        word = row.get("word")
        if not word:
            continue
        words.append(word)
        if row.get("pos") != "noun":
            continue
        genders, plurals = set(), set()
        for form in row.get("forms", []):
            tags = set(form.get("tags", []))
            if tags == {"nominative", "singular"} and form.get("article") in GENDERS:
                genders.add(form["article"])
            if tags == {"nominative", "plural"} and form.get("form", "—") != "—":
                plurals.add(form["form"])
        if genders:
            nouns.append((word, sorted(genders), sorted(plurals)))
    return words, nouns


def batches(path):
    with gzip.open(path, "rb") as stream:
        while batch := list(islice(stream, BATCH)):
            yield batch


def dictionary(paths):
    words, nouns = set(), {}
    with ProcessPoolExecutor(WORKERS) as pool:
        for path in paths:
            is_german_edition = path.name.startswith("de")
            for some_words, some_nouns in pool.map(parse, batches(path), buffersize=2 * WORKERS):
                words.update(some_words)
                if is_german_edition:
                    for word, genders, plurals in some_nouns:
                        nouns.setdefault(word, []).append({"gender": genders, "plural": plurals})
    return words, nouns


def treebank_nouns(path):
    for line in path.open(encoding="utf-8"):
        fields = line.rstrip("\n").split("\t")
        if len(fields) == 10 and fields[3] == "NOUN" and fields[4] == "NN":
            yield fields[1]


def main(sources, output):
    output.mkdir(parents=True, exist_ok=True)
    words, nouns = dictionary(
        [sources / "dewiktionary-german.jsonl.gz", sources / "enwiktionary-german.jsonl.gz"]
    )
    draw = random.Random(SEED)

    frequent = []
    with (sources / "subtitle-frequency.txt").open(encoding="utf-8") as stream:
        for line in stream:
            word = line.split(" ")[0]
            word = word[:1].upper() + word[1:]
            # The list has small letters only, so a word such as `Sein` would count as its verb.
            if word in nouns and word.lower() not in words and word not in frequent:
                frequent.append(word)
                if len(frequent) == 1000:
                    break
    rest = sorted(set(nouns) - set(frequent))
    with (output / "nouns.jsonl").open("w", encoding="utf-8") as out:
        for group, chosen in (("frequent", frequent), ("random", draw.sample(rest, 1000))):
            for word in chosen:
                row = {"group": group, "word": word, "entries": nouns[word]}
                out.write(json.dumps(row, ensure_ascii=False) + "\n")

    seen = set()
    for name in ("hdt-test.conllu", "gsd-test.conllu", "gsd-dev.conllu"):
        for word in treebank_nouns(sources / name):
            if len(word) >= 9 and word.isalpha() and word[1:].islower() and word not in words:
                seen.add(word)
    candidates = draw.sample(sorted(seen), min(700, len(seen)))
    (output / "compound-candidates.txt").write_text("\n".join(candidates) + "\n")
    print("words", len(words), "nouns", len(nouns), "frequent", len(frequent))
    print("long nouns in no dictionary", len(seen), "drawn", len(candidates))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
