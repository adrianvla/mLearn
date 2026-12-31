"""Scores names, expressions, starts of sentences, compounds, class sentences and false friends in the real host.

Usage: python3 -I -B language-plugins/german/measure/pilot.py KIND FILE [--each]

KIND is names, expressions, starts, compounds, class or friends. What counts as right:

names        a name is named first at exactly its place, with the right sort. Beside a word that looks like a
             name, the word stands first. "both" counts those where the other one is named too.
expressions  meant: the expression is found at one of its words. Not meant: it is not found there. One that is only
             called possible is counted apart: found where it is meant, and not right where it is not.
starts       the right word stands first. "both" as above.
compounds    the parts are `parts` or a list of `parts_also`. A word of the dictionary has them in its entry.
class        basic form, class and gender stand first. The first meaning of the French pack is compared with
             `fr`; one that is not in the list is "to be read" by a person, not wrong.
friends      the first meaning is in `fr` and none of its wordings is in `not`. Where the line has `not`, two things are
             counted: a warning is there, and it names a word of `not`. No warning is there where the word means the same.

What the package refused to answer is "refused" in every kind and never right.

Every line that is not right is printed; --each prints all of them.
"""
from collections import Counter
from pathlib import Path
import argparse
import functools
import json
import re
import sqlite3
import sys
import urllib.parse
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402
import meaning  # noqa: E402

RIGHT, BOTH, POSSIBLE, REFUSED, NOTHING = "right", "right, both named", "right, called possible", "refused", "nothing found"
SAME_CLASS = [{"adjective", "adverb"}, {"adverb", "particle"}, {"numeral", "number"}, {"determiner", "pronoun"}]
# Words of an expression that dictionaries write in different ways or leave out.
LOOSE = re.compile(r"^(jemand\w*|jmdn?\.|jmdm\.|etwas|etw\.|sich|der|die|das|den|dem|ein|eine|einen|einem|einer|es|haben|sein)$")


def plain(name: str) -> list[str]:
    """`de:word/Tisch/noun/der` as its parts, without `de:`."""
    return [urllib.parse.unquote(part) for part in name.split(":", 1)[1].split("/")]


def places(row: dict, word: dict) -> list[tuple[int, int]]:
    spans = word["at"] if isinstance(word["at"][0], list) else [word["at"]]
    return [tuple(len(row["text"][:at].encode()) for at in span) for span in spans]


def items_at(found: list[host.Found], wanted: list[tuple[int, int]], kinds: tuple[str, ...]) -> list[list[str]]:
    """The words and names at exactly these places, else those at one of them, such as the verb of *Macht … zu*."""
    def of(entry: host.Found) -> list[list[str]]:
        return [parts for parts in map(plain, entry.names) if parts[0] in kinds]
    exact = [parts for entry in found if sorted(entry.places) == sorted(wanted) for parts in of(entry)]
    return exact or [parts for entry in found if set(entry.places) & set(wanted) for parts in of(entry)]


def is_word(word: dict, parts: list[str]) -> bool:
    kinds = {parts[2], word["class"]} if len(parts) > 2 else set()
    same = len(kinds) == 1 or any(kinds <= group for group in SAME_CLASS)
    gender = word.get("gender")
    marks = [mark for mark in parts[3:4] if mark in ("der", "die", "das")]
    return parts[0] == "word" and parts[1] == word["lemma"] and same and (not gender or not marks or gender in marks)


def is_name(word: dict, parts: list[str]) -> bool:
    return parts[0] == "name" and parts[1] == word["lemma"] and parts[2] == word["sort"]


def refusals_apart(score):
    """No answer looks like an answer without the expression or the warning, but it says nothing about either."""
    @functools.wraps(score)
    def scored(rows: list[dict], found: list) -> list[tuple]:
        refused = {id(row) for row, entries in zip(rows, found) if entries is None}
        return [(group, REFUSED if id(row) in refused else result, row, *rest) for group, result, row, *rest in score(rows, found)]
    return scored


def verdict(items: list[list[str]], fits) -> str:
    if not items:
        return NOTHING
    if not fits(items[0]):
        return "later" if any(map(fits, items)) else "another"
    return BOTH if len(items) > 1 else RIGHT


@refusals_apart
def names(rows: list[dict], found: list) -> list[tuple]:
    out = []
    for row, entries in zip(rows, found):
        for word in row["words"]:
            items = items_at(entries or [], places(row, word), ("word", "name"))
            fits = is_name if word["name"] else is_word
            group = ("name" if word["name"] else "word beside a name") + (", trap" if row.get("trap") else "")
            out.append((group, verdict(items, lambda parts: fits(word, parts)), row, word["text"], items))
    return out


def core(expression: str) -> set[str]:
    """The words that make the expression what it is, so that *jemandem die Daumen drücken* is *die Daumen drücken*."""
    return {word.lower() for word in expression.split() if not LOOSE.match(word.lower())}


@refusals_apart
def expressions(rows: list[dict], found: list) -> list[tuple]:
    out = []
    for row, entries in zip(rows, found):
        here = {place for word in row["words"] for place in places(row, word)}
        inside = lambda place: any(place[0] < end and start < place[1] for start, end in here)
        there = [plain(name) for entry in entries or [] if any(map(inside, entry.places))
                 for name in entry.names if ":expression/" in name]
        doubtful = {tuple(plain(name)) for entry in entries or [] if entry.possible for name in entry.names}
        same = [parts for parts in there if core(parts[1]) == core(row["expression"])]
        near = [parts for parts in there if parts not in same and len(core(parts[1]) & core(row["expression"])) > 0]
        if row["meant"]:
            found_it = RIGHT if any(tuple(parts) not in doubtful for parts in same) else POSSIBLE
            result = found_it if same else "only a part or a longer one" if near else NOTHING
        else:
            wrong = same + [p for p in near if core(row["expression"]) >= core(p[1]) and len(core(p[1])) > 1]
            sure = any(tuple(parts) not in doubtful for parts in wrong)
            result = "found, but not meant" if sure else "not meant, called possible" if wrong else RIGHT
        out.append(("meant" if row["meant"] else "not meant", result, row, row["expression"], there))
    return out


@refusals_apart
def starts(rows: list[dict], found: list) -> list[tuple]:
    out = []
    for row, entries in zip(rows, found):
        word = row["words"][0]
        items = items_at(entries or [], places(row, word), ("word", "name"))
        out.append((row["starts_with"], verdict(items, lambda parts: is_word(word, parts)), row, word["text"], items))
    return out


def entry_of(database: sqlite3.Connection, name: str) -> dict:
    row = database.execute("SELECT value FROM resource_entries WHERE key=?", ("entry/" + name,)).fetchone()
    value = row[0] if row else b"{}"
    return json.loads(zlib.decompress(value) if value[:1] == b"x" else value)


@refusals_apart
def compounds(rows: list[dict], found: list) -> list[tuple]:
    database = sqlite3.connect(f"file:{host.LEXICON}?mode=ro", uri=True)
    out = []
    for row, entries in zip(rows, found):
        word = row["words"][0]
        here = [entry for entry in entries or [] if entry.places == places(row, word)]
        whole = [parts for entry in here for parts in map(plain, entry.names) if parts[0] == "word"]
        if whole:
            stored = entry_of(database, "/".join(whole[0][1:])).get("parts", [])
            split = [part["id"].split("/")[0] if "id" in part else part["text"] for part in stored if not part.get("link")]
        else:
            split = [entries[at].words()[0][0] for entry in here for at in entry.parts if entries[at].words()]
        allowed = [word["parts"], *word.get("parts_also", [])]
        result = RIGHT if split in allowed else "no division" if not split else "divided wrongly"
        out.append(("in the dictionary" if whole else "in no dictionary", result, row, word["text"], split))
    return out


def shown(rows: list[dict], found: list) -> list[tuple[dict, dict, list[list[str]], dict | None]]:
    """Each word with what was found there, and what the package shows for the first of it. `None`: it refused."""
    asked = [(row, word, items_at(entries or [], places(row, word), ("word", "name")))
             for row, entries in zip(rows, found) for word in row["words"]]
    escaped = lambda parts: "de:" + "/".join(re.sub("[%/>#]", lambda sign: urllib.parse.quote(sign[0], safe=""), part) for part in parts)
    calls = [{"call": "links", "input": {"of": "items", "items": [escaped(items[0])], "seen": []}} for _, _, items in asked if items]
    answers = iter(host.call_shared(calls))
    return [(row, word, items, next(answers).get("ok", {"items": [None]})["items"][0] if items else {}) for row, word, items in asked]


def first_meaning(word: dict, item: dict | None) -> tuple[str, str]:
    """The verdict on the meaning that is shown first, and its text."""
    if item is None:
        return REFUSED, "–"
    senses = item.get("senses", [])
    judged, mixed = meaning.judge(senses[0] if senses else None, word["fr"], word.get("not", []))
    result = "to be read" if judged == meaning.UNKNOWN else "right with a wrong wording" if mixed else judged
    return result, ", ".join(senses[0]["definitions"]) if senses else "–"


@refusals_apart
def class_words(rows: list[dict], found: list) -> list[tuple]:
    out = []
    for row, word, items, item in shown(rows, found):
        out.append(("the word", verdict(items, lambda parts: is_word(word, parts)), row, word["text"], items))
        if items:
            result, text = first_meaning(word, item)
            out.append(("first meaning", result, row, word["text"], [text, "wanted: " + ", ".join(word["fr"])]))
    return out


def label_of_friends() -> str:
    """How the pack calls the line that names a false friend."""
    database = sqlite3.connect(f"file:{host.FRENCH}?mode=ro", uri=True)
    value = database.execute("SELECT value FROM resource_entries WHERE key='texts'").fetchone()[0]
    return json.loads(zlib.decompress(value) if value[:1] == b"x" else value)["fact.false-friend"]


def warnings(word: dict, items: list, item: dict | None, named: list[str]) -> list[tuple[str, str]]:
    """Friseur must not be confused with frisé; a warning about friser is there, but it is not that one."""
    def bare(text: str) -> str:
        return text.partition(" (")[0].casefold()
    unasked = REFUSED if item is None else NOTHING if not items else None
    if "not" not in word:
        return [("means the same", unasked or ("named as false" if named else RIGHT))]
    there = unasked or (RIGHT if named else "not named")
    right = any(bare(one) in map(bare, word["not"]) for one in named)
    return [("a warning is there", there), ("the right warning", RIGHT if right else "another word" if named else there)]


@refusals_apart
def friends(rows: list[dict], found: list) -> list[tuple]:
    label, out = label_of_friends(), []
    for row, word, items, item in shown(rows, found):
        out.append(("the word", verdict(items, lambda parts: is_word(word, parts)), row, word["text"], items))
        result, text = first_meaning(word, item)
        out.append(("first meaning", result, row, word["text"], [text, "wanted: " + ", ".join(word["fr"])]))
        named = [value for fact in (item or {}).get("facts", []) if fact["label"] == label for value in fact["values"]]
        wanted = ["wanted: " + ", ".join(word["not"])] if "not" in word else []
        out += [(group, result, row, word["text"], [*named, *wanted]) for group, result in warnings(word, items, item, named)]
    return out


KINDS = {"names": names, "expressions": expressions, "starts": starts, "compounds": compounds, "class": class_words,
         "friends": friends}


def main(kind: str, file: Path, each: bool) -> None:
    rows = [json.loads(line) for line in file.read_text(encoding="utf-8").splitlines() if line]
    found, errors = host.read([row["text"] for row in rows])
    scored = KINDS[kind](rows, found)
    print(f"{kind}: {len(rows)} sentences", *errors, sep="\n")
    for group in dict.fromkeys(line[0] for line in scored):
        results = Counter(line[1] for line in scored if line[0] == group)
        right = results[RIGHT] + results[BOTH] + results[POSSIBLE]
        print(f"{group:28}{right:>4} of {results.total():<4}", "; ".join(f"{name} {n}" for name, n in results.most_common()))
    for group, result, row, text, said in scored:
        if each or result not in (RIGHT, POSSIBLE):
            answer = [part if isinstance(part, str) else "/".join(part) for part in said]
            print(f"  {row['id']} [{result}] {row['text']} | {text}: {'; '.join(answer) or '–'}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("kind", choices=KINDS)
    parser.add_argument("file", type=Path)
    parser.add_argument("--each", action="store_true")
    given = parser.parse_args()
    main(given.kind, given.file, given.each)
