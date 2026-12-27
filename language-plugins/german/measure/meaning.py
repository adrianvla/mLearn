"""How often the meaning that is shown first fits the sentence, beside always the first meaning of the pack.

Usage: python3 -I -B language-plugins/german/measure/meaning.py FILE [--pack PACK] [--each]

Each line of FILE has a sentence, a word in it, the wordings that are `right` there and those that are `wrong`.
Whole wordings are compared, with their brackets; only the article and the gender that the package adds are taken
off. A meaning in neither list is "cannot tell": it is listed and never counted as right. If a meaning has wordings
of both lists, the first one that is in a list decides, and it is listed as mixed. --each prints every sentence.
"""
from collections import Counter
from pathlib import Path
import argparse
import json
import re
import sys
import urllib.parse

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

RIGHT, WRONG, UNKNOWN, NOTHING = "right", "wrong", "cannot tell", "no meaning"
VERDICTS = (RIGHT, WRONG, UNKNOWN, NOTHING)
ARTICLE = re.compile(r"^(?:(?:le|la|les|un|une|des) |l')")
GENDER = re.compile(r" \([mf](?: ?pl)?\)$")


def plain(text: str) -> str:
    return text.replace("’", "'").strip()


def wordings(sense: dict) -> list[set[str]]:
    """Each text of a meaning, as it is shown and without what the package adds to it."""
    out = []
    for text in map(plain, sense["definitions"]):
        bare = GENDER.sub("", text)
        out.append({text, bare, ARTICLE.sub("", bare)})
    return out


def judge(sense: dict | None, right: list[str], wrong: list[str]) -> tuple[str, bool]:
    """The verdict, and whether the meaning has wordings of both lists."""
    if sense is None:
        return NOTHING, False
    lists = {RIGHT: set(map(plain, right)), WRONG: set(map(plain, wrong))}
    hits = [verdict for forms in wordings(sense) for verdict, known in lists.items() if forms & known]
    return (hits[0] if hits else UNKNOWN), len(set(hits)) > 1


def found_at(row: dict, answer: dict) -> dict | None:
    """What the package found at the word: the entry with a word that has one of its places."""
    if "ok" not in answer:
        return None
    spans = row["at"] if isinstance(row["at"][0], list) else [row["at"]]
    wanted = [[len(row["text"][:at].encode()) for at in span] for span in spans]
    for entry in answer["ok"]["found"][0]:
        if any(list(place) in wanted for place in entry["places"]):
            if any(item["item"].startswith("de:word/") for item in entry["items"]):
                return entry
    return None


def is_word(row: dict, item: str) -> bool:
    lemma, kind, *mark = [urllib.parse.unquote(part) for part in item.removeprefix("de:word/").split("/")]
    return lemma == row["lemma"] and kind.startswith(row["class"]) and (not row.get("gender") or row["gender"] in mark)


def look_up(asked: list[tuple[dict, bool]], chosen: dict[str, Path]) -> list[dict | None]:
    """Each item, with or without what the sentence said about it."""
    calls = [{"call": "links", "input": {"of": "items", "items": [item["item"]], "seen": item["dots"] if told else [],
                                         "hints": item.get("hints", []) if told else []}} for item, told in asked]
    return [answer["ok"]["items"][0] if "ok" in answer else None for answer in host.call_shared(calls, chosen)]


def named(items: list[dict | None]) -> list[dict]:
    """The two meanings a learner sees first: of two words the first of each, else the first two of the one."""
    senses = [item.get("senses", []) if item else [] for item in items]
    return [one[0] for one in senses if one][:2] if len(items) > 1 else senses[0][:2]


def table(title: str, rows: list[dict], key: str) -> None:
    print(f"\n{title:14}{'':>5}  {'always the first':^40}  {'what is shown':^40}")
    print(f"{'':14}{'all':>5}  " + "  ".join("".join(f"{verdict:>10.10}" for verdict in ("right", "wrong", "can't tell", "nothing")) for _ in "12"))
    groups = sorted({str(row[key]) for row in rows}) if key else ["all"]
    for group in groups:
        some = [row for row in rows if not key or str(row[key]) == group]
        cells = [Counter(row[column] for row in some) for column in ("first", "shown")]
        print(f"{group:14}{len(some):>5}  " + "  ".join("".join(f"{cell[verdict]:>10}" for verdict in VERDICTS) for cell in cells))


def main(file: Path, pack: Path, each: bool) -> None:
    rows = [json.loads(line) for line in file.read_text(encoding="utf-8").splitlines() if line]
    chosen = host.packs(pack)
    entries = [found_at(row, answer) for row, answer in zip(rows, host.call_shared([host.request([row["text"]]) for row in rows], chosen))]
    asked, places = [], []
    for entry in entries:
        items = entry["items"] if entry else []
        places.append((len(asked), len(items)))
        asked += [(item, told) for told in (False, True) for item in items]
    answers = look_up(asked, chosen)
    for row, entry, (start, count) in zip(rows, entries, places):
        plainly, told = answers[start : start + count], answers[start + count : start + 2 * count]
        row["item"] = entry["items"][0]["item"].removeprefix("de:word/") if entry else "–"
        row["word found"] = bool(entry) and is_word(row, entry["items"][0]["item"])
        row["also"] = bool(entry) and any(is_word(row, item["item"]) for item in entry["items"][1:])
        for column, items in (("first", plainly), ("shown", told)):
            sense = next(iter((items[0] or {}).get("senses", [])), None) if items else None
            row[column], row[f"{column} mixed"] = judge(sense, row["right"], row["wrong"])
            row[f"{column} text"] = ", ".join(sense["definitions"]) if sense else "–"
            two = named(items) if items else []
            row[f"{column} both"] = bool(row["both"]) and all(
                any(judge(sense, one, [])[0] == RIGHT for sense in two) for one in row["both"])

    print(len(rows), "sentences;", sum(row["word found"] for row in rows), "with the right word first,",
          sum(row["also"] and not row["word found"] for row in rows), "with the right word later")
    table("all", rows, "")
    table("why", rows, "why")
    table("usual", rows, "usual")
    several = [row for row in rows if row["both"]]
    print(f"\ntwo meanings are possible: {len(several)}; both named first: always the first {sum(row['first both'] for row in several)}, "
          f"what is shown {sum(row['shown both'] for row in several)}")

    def lines(title: str, some: list[dict], text) -> None:
        print(f"\n{title}: {len(some)}", *(f"{row['id']} {row['text']} | {text(row)}" for row in some), sep="\n  ")

    def both(row: dict) -> str:
        return f"{row['word']}: {row['first text']} ({row['first']}) -> {row['shown text']} ({row['shown']})"

    lines("won", [row for row in rows if row["first"] != RIGHT and row["shown"] == RIGHT], both)
    lines("lost", [row for row in rows if row["first"] == RIGHT and row["shown"] != RIGHT], both)
    lines("another meaning, but the same count", [row for row in rows if row["first text"] != row["shown text"]
                                                  and (row["first"] == RIGHT) == (row["shown"] == RIGHT)], both)
    lines("cannot tell", [row for row in rows if UNKNOWN in (row["first"], row["shown"])],
          lambda row: f"{both(row)}; right: {', '.join(row['right'])}")
    lines("wordings of both lists", [row for row in rows if row["first mixed"] or row["shown mixed"]], both)
    lines("another word first", [row for row in rows if not row["word found"]], lambda row: f"{row['word']}: {row['item']}")
    if each:
        lines("every sentence", rows, both)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("file", type=Path)
    parser.add_argument("--pack", type=Path, default=host.FRENCH)
    parser.add_argument("--each", action="store_true")
    given = parser.parse_args()
    main(given.file, given.pack, given.each)
