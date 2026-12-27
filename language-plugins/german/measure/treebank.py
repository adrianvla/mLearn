"""Basic forms and verbs in two pieces, against sentences labelled by linguists.

Usage: python3 -I language-plugins/german/measure/treebank.py FILE.conllu [LIMIT]

The treebanks write the basic form of a verb in two pieces without its prefix (`fand ... statt` is
`finden`). Both are joined here first, so that `stattfinden` is the right answer for both pieces.
The same words are also looked up without any context: the most usual analysis of the form.

"Conventions accepted" is a second number. It also accepts what the treebanks themselves write in
different ways, and nothing else: capitals, `ß` for `ss`, `erst` for `erste`, and for an adjective that
is a participle either the verb or the adjective. The rules were fixed on the development parts.
"""
from collections import Counter
from dataclasses import dataclass
from pathlib import Path
import json
import sqlite3
import sys
import urllib.parse

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

# Left out, like numbers in digits: they have no basic form that a dictionary could give.
NOT_WORDS = {"PUNCT", "SYM", "X"}
NAMES = "PROPN"


@dataclass
class Word:
    form: str
    basic: set[str]
    kind: str
    place: tuple[int, int]
    head: str = ""


@dataclass
class Sentence:
    text: str
    words: dict[str, Word]
    pairs: list[tuple[str, str]]


def sentences(path: Path):
    rows, text = [], ""
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            line = line.rstrip("\n")
            if line.startswith("# text = "):
                text = line[9:]
            elif line and line[0] != "#":
                rows.append(line.split("\t"))
            elif not line and rows:
                yield sentence(text, rows)
                rows = []
    if rows:
        yield sentence(text, rows)


def sentence(text: str, rows: list[list[str]]) -> Sentence:
    words, at, inside = {}, 0, set()
    by_id = {row[0]: row for row in rows if row[0].isdigit()}
    for row in rows:
        if "." in row[0] or row[0] in inside:
            continue
        start = text.index(row[1], at)
        at = start + len(row[1])
        place = (len(text[:start].encode()), len(text[:at].encode()))
        if "-" in row[0]:
            # One written word that the treebank takes apart, such as `zum`. Its first word counts.
            first, last = (int(number) for number in row[0].split("-"))
            inside |= {str(number) for number in range(first, last + 1)}
            base = by_id[str(first)]
            words[row[0]] = Word(row[1], {base[2], row[1].lower()}, base[3], place)
        else:
            words[row[0]] = Word(row[1], {row[2]}, row[3], place, row[6])
    pairs = []
    for row in rows:
        if row[7].split(":")[-1] != "prt" or row[0] not in words or row[6] not in words:
            continue
        prefix, verb = words[row[0]], words[row[6]]
        joined = {row[1].lower() + basic for basic in verb.basic}
        prefix.basic = verb.basic = joined
        pairs.append((row[6], row[0]))
    return Sentence(text, words, pairs)


def is_name(entry: host.Found) -> bool:
    return bool(entry.names) and entry.names[0].startswith("de:name/")


def basic_form(found: list[host.Found], entry: host.Found, text: bytes) -> str | None:
    """The basic form it was given, also as a name. A compound in no dictionary ends in that of its last part."""
    if is_name(entry):
        return urllib.parse.unquote(entry.names[0].split("/")[1])
    words = entry.words()
    if words:
        return words[0][0]
    parts = [found[at] for at in entry.parts]
    if not parts or entry.names:
        return None
    last = max(parts, key=lambda part: part.places[-1])
    ending = last.words()
    if not ending:
        return None
    start, cut = entry.places[0][0], last.places[-1][0]
    before = text[start:cut].decode()
    return before + (ending[0][0] if before.endswith("-") else ending[0][0].lower())


def lookup(database: sqlite3.Connection, form: str) -> str | None:
    key = "form/" + form.lower().replace("ß", "ss")
    row = database.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()
    if not row:
        return None
    lines = [line.split("\t") for line in row[0].decode().splitlines()]
    # A capital may only mark the start of a sentence, but a small letter is never a noun.
    small = [fields for fields in lines if fields[1] == form] if form.islower() else []
    return (small or lines)[0][0].split("/", 1)[0]


def participle_of(database: sqlite3.Connection, form: str, verb: str) -> bool:
    key = "form/" + form.lower().replace("ß", "ss")
    row = database.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()
    lines = [line.split("\t") for line in row[0].decode().splitlines()] if row else []
    return any(
        fields[0].split("/")[:2] == [verb, "verb"] and {"pp", "ppr"} & set(fields[2].split())
        for fields in lines
    )


def by_convention(database: sqlite3.Connection, answer: str, word: Word) -> bool:
    def plain(text: str) -> str:
        return text.lower().replace("ß", "ss")

    for basic in word.basic:
        if plain(answer) == plain(basic):
            return True
        if word.kind == "ADJ" and (
            answer == basic.lower() + "e"
            or participle_of(database, answer, basic)
            or participle_of(database, basic, answer)
        ):
            return True
    return False


def main(path: Path, limit: int | None) -> None:
    every = list(sentences(path))[:limit]
    found, errors = host.read([one.text for one in every])
    database = sqlite3.connect(f"file:{host.LEXICON}?mode=ro", uri=True)
    right, simple, total, any_case = Counter(), Counter(), Counter(), 0
    accepted, simple_accepted = Counter(), Counter()
    mistakes, silent = Counter(), Counter()
    pairs_there = pairs_right = joined_there = joined_right = 0
    missed, wrong = [], []
    for one, entries in zip(every, found):
        entries = entries or []
        text = one.text.encode()
        words = [entry for entry in entries if entry.words() or entry.parts or is_name(entry)]
        inside = {at for entry in entries if not entry.names for at in entry.parts}
        whole = [e for at, e in enumerate(entries) if e in words and at not in inside]
        for word in one.words.values():
            if word.kind in NOT_WORDS or not any(letter.isalpha() for letter in word.form):
                continue
            total[word.kind] += 1
            entry = next((e for e in whole if word.place in e.places), None)
            answer = basic_form(entries, entry, text) if entry else None
            right[word.kind] += answer in word.basic
            any_case += (answer or "").lower() in {basic.lower() for basic in word.basic}
            looked_up = lookup(database, word.form)
            simple[word.kind] += looked_up in word.basic
            accepted[word.kind] += bool(answer) and by_convention(database, answer, word)
            simple_accepted[word.kind] += bool(looked_up) and by_convention(database, looked_up, word)
            if answer is None:
                silent[word.form, word.kind] += 1
            elif answer not in word.basic:
                mistakes[word.form, answer, "|".join(sorted(word.basic)), word.kind] += 1
        labelled = {
            tuple(sorted((one.words[verb].place, one.words[prefix].place))): one.words[verb].basic
            for verb, prefix in one.pairs
        }
        verbs = [e for e in words if len(e.places) == 2 and e.words() and e.words()[0][1] == "verb"]
        given = {tuple(e.places): e.words()[0][0] for e in verbs}
        for verb, prefix in one.pairs:
            places = tuple(sorted((one.words[verb].place, one.words[prefix].place)))
            pairs_there += 1
            if given.get(places) in one.words[verb].basic:
                pairs_right += 1
            else:
                missed.append((one.text, sorted(one.words[verb].basic)[0], given.get(places)))
        for places, basic in given.items():
            joined_there += 1
            if basic in labelled.get(places, ()):
                joined_right += 1
            else:
                wrong.append((one.text, basic))
    words, named = total.total(), total[NAMES]

    def share(part: int, whole: int) -> str:
        return f"{part / whole:.2%} ({part} of {whole})" if whole else "none"

    report = {
        "file": path.name,
        "sentences": len(every),
        "refused": errors,
        "basic form": share(right.total(), words),
        "basic form, capitals ignored": share(any_case, words),
        "basic form without names": share(right.total() - right[NAMES], words - named),
        "plain lookup": share(simple.total(), words),
        "plain lookup without names": share(simple.total() - simple[NAMES], words - named),
        "conventions accepted, without names": share(accepted.total() - accepted[NAMES], words - named),
        "plain lookup, conventions accepted, without names": share(
            simple_accepted.total() - simple_accepted[NAMES], words - named
        ),
        "by kind": {kind: [share(right[kind], n), share(simple[kind], n)] for kind, n in total.most_common()},
        "two pieces, found and right": share(pairs_right, pairs_there),
        "two pieces, joined ones that are right": share(joined_right, joined_there),
        "most frequent mistakes": [[*key, n] for key, n in mistakes.most_common(80)],
        "most frequent unknown": [[*key, n] for key, n in silent.most_common(60)],
        "two pieces, missed": missed[:40],
        "two pieces, joined wrongly": wrong[:40],
    }
    out = host.OUTPUT / f"measured-{path.stem}.json"
    out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps({k: v for k, v in report.items() if not k.startswith("most")
                      and not isinstance(v, list)}, ensure_ascii=False, indent=1))
    print(f"details in {out}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else None)
