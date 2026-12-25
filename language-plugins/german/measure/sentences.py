"""Scores the package on sentences that an independent author wrote and a second one checked.

Usage: python3 -I language-plugins/german/measure/sentences.py NAME FILE.jsonl...

An entry is right if the package puts the expected word at exactly the expected places. It must name
every reading the sentence allows, the likeliest first, and no other word.
"""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

ARTICLES = {"der": "masculine", "die": "feminine", "das": "neuter"}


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


def given(found: host.Found) -> list[tuple[str, str]]:
    """What the package named here: each basic form with the gender of a noun."""
    out = []
    for name in found.names:
        kind, *parts = name.split(":", 1)[1].split("/")
        if kind != "word":
            out.append((" ".join(parts), ""))
    for basic, word_class, mark in found.words():
        gender = mark.split("/")[0]
        out.append((basic, gender if word_class == "noun" and gender in ARTICLES else ""))
    return out


def fits(reading: dict, answer: tuple[str, str]) -> bool:
    basic, gender = answer
    wanted = reading.get("gender")
    allowed = {reading["basic"], *reading.get("also", [])}
    return basic in allowed and (not wanted or not gender or wanted == gender)


def judge(entry: dict, text: str, found: list[host.Found]) -> tuple[str, list]:
    """One word for how the entry went, and what the package said."""
    wanted = places(text, entry)
    readings = entry["readings"]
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
            return "claims a word that is in no dictionary", answers
        split = [form for part in parts for form, *_ in part.words()[:1]]
        allowed = [readings[0].get("parts", []), *readings[0].get("partsAlso", [])]
        return ("right" if split in allowed else "split wrongly"), split
    if not answers:
        return "not found", [name for one in found if set(one.places) & set(wanted) for name in one.names]
    named = [any(fits(reading, answer) for answer in answers) for reading in readings]
    if is_rule:
        return ("right" if named[0] else "another word"), answers
    first = next((reading for reading in readings if fits(reading, answers[0])), None)
    extra = [a for a in answers if not any(fits(reading, a) for reading in readings)]
    if not any(named):
        return "another word", answers
    if not all(named):
        return "a reading is missing", answers
    if first is None:
        return "right one is not first", answers
    if extra:
        return "doubt that the sentence does not have", answers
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
                details.append([row["id"], row["line"], row["text"], entry["pieces"], verdict,
                                [reading["basic"] for reading in entry["readings"]], answers])
        whole[row["line"], all(verdict == "right" for verdict, _ in judged)] += 1
    report = {"refused": errors, "lines": {}, "details": details}
    for line, counts in sorted(verdicts.items()):
        good, bad = whole[line, True], whole[line, False]
        first_right = counts.total() - sum(counts[v] for v in ("not found", "another word", "right one is not first"))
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
