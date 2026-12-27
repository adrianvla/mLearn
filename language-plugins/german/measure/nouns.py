"""Gender and plural of the nouns drawn by `material.py`, as the package answers them in the host.

Usage: python3 -I language-plugins/german/measure/nouns.py NOUNS.jsonl

The dictionary is partly made from the same German Wiktionary, so a high number shows that nothing
got lost, not that the source is right. What was worked out from another word or an ending is
counted on its own: only that part is a real prediction.
"""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sqlite3
import sys
import urllib.parse

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

GENDERS = {"der", "die", "das"}


def noun_ids(database: sqlite3.Connection, word: str) -> list[str]:
    key = "form/" + word.lower().replace("ß", "ss")
    row = database.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()
    ids = []
    for line in row[0].decode().splitlines() if row else []:
        name = line.split("\t")[0]
        parts = [urllib.parse.unquote(part) for part in name.split("/")]
        if parts[0] == word and parts[1] == "noun" and name not in ids:
            ids.append(name)
    return ids


def linked(item: dict, kind: str) -> set[str]:
    return {
        variant
        for link in item["links"]
        if link["kind"] == kind
        for shown in link["ends"][kind]["shown"]
        for variant in variants(shown["v"])
    }


def variants(value: str) -> set[str]:
    """`Kerle / Kerls (like Kerl)`: the values without the reason."""
    return set(value.split(" (", 1)[0].split(" / "))


def facts(item: dict, label: str) -> set[str]:
    values = [fact["values"] for fact in item.get("facts", []) if fact["label"].lower() == label]
    return {variant for some in values for value in some for variant in variants(value)}


def verdict(given: set[str], wanted: set[str]) -> str:
    if given == wanted:
        return "right"
    if not given:
        return "nothing said"
    if not wanted:
        return "says one, the source has none"
    if given < wanted:
        return "right, not all"
    return "right and more" if given & wanted else "wrong"


def main(path: Path) -> None:
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    database = sqlite3.connect(f"file:{host.LEXICON}?mode=ro", uri=True)
    ids = [noun_ids(database, row["word"]) for row in rows]
    flat = [name for some in ids for name in some]
    requests = [
        {"call": "links", "input": {"of": "items", "items": [f"de:word/{name}"], "seen": []}}
        for name in flat
    ]
    items, errors = {}, []
    # Without a pack the labels of the facts are in English, and nothing else here needs one.
    for name, answer in zip(flat, host.call_shared(requests, host.packs())):
        if "ok" in answer:
            items[name] = answer["ok"]["items"][0]
        else:
            errors.append(f"{name}: {answer['error']}")

    counts, details = defaultdict(Counter), []
    for row, names in zip(rows, ids):
        found = [(name, items[name]) for name in names if name in items]
        wanted = {
            "gender": {gender for entry in row["entries"] for gender in entry["gender"]},
            "plural": {plural for entry in row["entries"] for plural in entry["plural"]},
        }
        for what in ("gender", "plural"):
            stored = {value for _, item in found for value in linked(item, what)}
            worked_out = {value for _, item in found for value in facts(item, what)}
            given = stored | worked_out
            if what == "gender":
                given = given & GENDERS or {name.split("/")[2] for name, _ in found} & GENDERS
            result = verdict(given, wanted[what]) if found else "noun is missing"
            origin = "worked out" if worked_out - stored else "stored"
            counts[f"{what}, {row['group']}"][result] += 1
            if given:
                counts[f"{what}, {origin}"][result] += 1
            if result != "right":
                details.append([what, row["group"], row["word"], result, sorted(given), sorted(wanted[what])])
    lines = {
        name: {
            "right share": f"{count['right'] / count.total():.1%} of {count.total()}",
            "verdicts": dict(count.most_common()),
        }
        for name, count in sorted(counts.items())
    }
    out = host.OUTPUT / "measured-nouns.json"
    report = {"refused": errors, "lines": lines, "details": details}
    out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps({"refused": len(errors), "lines": lines}, ensure_ascii=False, indent=1))
    print(f"details in {out}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
