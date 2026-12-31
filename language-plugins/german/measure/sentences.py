"""Scores the package on sentences that an independent author wrote and a second one checked.

Usage: python3 -I language-plugins/german/measure/sentences.py NAME FILE.jsonl...

An entry is right if the package puts the expected word at exactly the expected places. It must name
every reading the sentence allows and no other word, and each reading needs a word of its own: the two
verbs *umfahren* are two answers. Where the marks of two such words cannot be compared here, the entry
is counted apart and somebody has to look at it.
"""
from collections import Counter, defaultdict
from itertools import permutations
from pathlib import Path
from typing import NamedTuple
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

GENDERS = {"der", "die", "das"}
BY_HAND = "right word, its mark is to be compared by hand"
CLAIMED = "claims a word that is in no dictionary"
NOT_FIRST = ("not found", "another word", "right one is not first", "split wrongly", CLAIMED)
# Dictionaries draw these borders differently. All other classes are kept apart.
SAME_CLASS = [
    {"noun", "name"},
    {"adjective", "adverb"},
    {"adverb", "particle", "interjection"},
    {"number", "numeral"},
    {"number", "adjective", "pronoun"},
    {"pronoun", "determiner"},
]
# How the package marks the persons that the answers name in words.
PERSONS = {"3s": "she", "3p": "they"}


class Answer(NamedTuple):
    basic: str
    word_class: str
    gender: str = ""
    mark: str = ""


def places(text: str, entry: dict) -> list[tuple[int, int]]:
    """The places of the pieces in UTF-8 bytes."""
    pieces = entry["pieces"]
    out = []
    for piece, number in zip(pieces, entry.get("nth") or [1] * len(pieces)):
        start = -1
        for _ in range(number):
            start = text.index(piece, start + 1)
        before = len(text[:start].encode())
        out.append((before, before + len(piece.encode())))
    return sorted(out)


def given(found: host.Found) -> list[Answer]:
    """What the package named here, the likeliest first."""
    out = []
    for name in found.names:
        kind, *parts = name.split(":", 1)[1].split("/")
        if kind != "word":
            out.append(Answer(" ".join(parts), kind))
    for basic, word_class, rest in found.words():
        gender, _, mark = rest.partition("/")
        if gender in GENDERS:
            out.append(Answer(basic, word_class, gender, mark))
        else:
            out.append(Answer(basic, word_class, mark=rest))
    return out


def fits(reading: dict, answer: Answer) -> bool:
    if answer.basic in reading.get("also", []):
        return True
    kind, word_class = reading["kind"], answer.word_class
    same_class = kind == word_class or any({kind, word_class} <= group for group in SAME_CLASS)
    wanted = reading.get("gender")
    if answer.basic != reading["basic"] or not same_class:
        return False
    if wanted and answer.gender and wanted != answer.gender:
        return False
    return not comparable(reading, answer) or reading["mark"] == PERSONS.get(answer.mark, answer.mark)


def comparable(reading: dict, answer: Answer) -> bool:
    mark = reading.get("mark", "")
    if not mark or not answer.mark or mark.startswith("=") or answer.mark.startswith(("=", "~")):
        return False
    return reading["kind"] in ("verb", "noun") or answer.mark in PERSONS


def different_words(readings: list[dict]) -> list[dict]:
    """Two meanings of one word are one answer."""
    meanings = [r for r in readings if r.get("mark", "").startswith("sense")]
    words = [r for r in readings if r not in meanings]
    return words + [{**r, "mark": ""} for r in meanings[:1]]


def pairs(readings: list[dict], answers: list[Answer]) -> list[tuple[dict, Answer]]:
    """The most readings that can each have an answer of their own."""
    best: list[tuple[dict, Answer]] = []
    for order in permutations(readings):
        free, chosen = list(answers), []
        for reading in order:
            answer = next((a for a in free if fits(reading, a)), None)
            if answer:
                free.remove(answer)
                chosen.append((reading, answer))
        if len(chosen) > len(best):
            best = chosen
    return best


def letters(text: str) -> str:
    return "".join(c for c in text.lower() if c.isalpha())


def in_pattern(reading: dict, wanted: list, found: list[host.Found]) -> list[Answer]:
    """*Wartest … auf*: the package names the verb at its place and the pattern at both."""
    here = {place for place in wanted}
    pattern = any(set(one.places) >= here and one.names and not one.words() for one in found)
    verbs = [a for one in found if one.places and set(one.places) < here for a in given(one) if fits(reading, a)]
    return verbs[:1] if pattern else []


def judge(entry: dict, text: str, found: list[host.Found]) -> tuple[str, list]:
    """One word for how the entry went, and what the package said."""
    wanted = places(text, entry)
    readings = different_words(entry["readings"])
    is_rule = readings[0]["kind"] in ("rule", "expression")
    here = [one for one in found if sorted(one.places) == wanted]
    if is_rule:
        # A rule or a fixed expression may take in more or fewer of the words around it.
        here = here or [one for one in found if set(one.places) & set(wanted)]
    answers = [answer for one in here for answer in given(one)]
    if not is_rule:
        answers = [answer for one in here if one.words() for answer in given(one)]
    if readings[0]["basic"] is None:
        parts = [found[at] for one in here for at in one.parts]
        if answers:
            return CLAIMED, answers
        split = [form for part in parts for form, *_ in part.words()[:1]]
        allowed = [readings[0].get("parts", []), *readings[0].get("partsAlso", [])]
        return ("right" if split in allowed else "split wrongly"), split
    if not answers and any(letters(a.basic) == letters(readings[0]["basic"]) for one in here for a in given(one)):
        return "right", []
    if not answers and readings[0]["kind"] == "verb" and len(wanted) > 1:
        answers = in_pattern(readings[0], wanted, found)
    if not answers:
        return "not found", [name for one in found if set(one.places) & set(wanted) for name in one.names]
    if is_rule:
        allowed = {readings[0]["basic"], *readings[0].get("also", [])}
        return ("right" if any(a.basic in allowed for a in answers) else "another word"), answers
    matched = pairs(readings, answers)
    if not matched:
        return "another word", answers
    if not any(fits(reading, answers[0]) for reading in readings):
        return "right one is not first", answers
    if len(matched) < len(readings):
        return "a reading is missing", answers
    if len(answers) > len(matched):
        return "doubt that the sentence does not have", answers
    if any(r.get("mark") and a.mark and not comparable(r, a) for r, a in matched) and len(matched) == 1:
        return BY_HAND, answers
    return "right", answers


def main(name: str, files: list[Path]) -> None:
    rows = [json.loads(line) for file in files for line in file.read_text().splitlines() if line]
    found, errors = host.read([row["text"] for row in rows])
    verdicts, whole = defaultdict(Counter), Counter()
    details = []
    for row, entries in zip(rows, found):
        judged = [judge(entry, row["text"], entries or []) for entry in row["expect"]]
        for entry, (verdict, answers) in zip(row["expect"], judged):
            verdicts[row["line"]][verdict] += 1
            if verdict != "right":
                expected = [[r["basic"], r["kind"], r.get("gender"), r.get("mark")] for r in entry["readings"]]
                details.append([row["id"], row["line"], row["text"], entry["pieces"], verdict, expected, answers])
        whole[row["line"], all(verdict == "right" for verdict, _ in judged)] += 1
    report = {"refused": errors, "lines": {}, "details": details}
    for line, counts in sorted(verdicts.items()):
        good, bad = whole[line, True], whole[line, False]
        first_right = counts.total() - sum(counts[verdict] for verdict in NOT_FIRST)
        report["lines"][line] = {
            "sentences right": f"{good} of {good + bad}",
            "words right": f"{counts['right'] / counts.total():.1%} of {counts.total()}",
            "right word named first": f"{first_right / counts.total():.1%}",
            "verdicts": dict(counts.most_common()),
        }
    out = host.OUTPUT / f"measured-{name}.json"
    out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps({"refused": len(errors), "lines": report["lines"]}, ensure_ascii=False, indent=1))
    print(f"details in {out}")


if __name__ == "__main__":
    main(sys.argv[1], [Path(file) for file in sys.argv[2:]])
