"""A made-up learner changes packs and dictionaries. What is lost, and what is suddenly known?

python3 -I -B language-plugins/german/measure/learner.py --old OLD_BUILD --work FOLDER
    [--verdicts FILE] [--matches FILE] [--wrong]

Every answer comes from the real host. The state is kept as the runtime keeps it: under the name of a link and
its end, the newest answer counts, names in `sameAs` are one link for ever, names in `splitFrom` do nothing.
MLEARN_GERMAN_OUTPUT names the new build. FOLDER gets the changed packs and `read.tsv`, all pairs of texts that
no rule can judge; --verdicts takes that table back with `right`, `wider` or `wrong` in the last column.
--wrong gives one meaning the older name of another one, to see that this is noticed.
"""
from __future__ import annotations

import argparse
import csv
import importlib.util
import json
import lzma
import random
import re
import shutil
import sqlite3
import subprocess
import sys
import urllib.parse
import zlib
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
SEED = 20261227
FREQUENT, ANY, EXPRESSIONS = 1300, 900, 150
AT_ONCE = 8
# What is asked of a word: kind of the link, end, how often the learner has an answer about it.
ASKED = [("written", "sense", 0.85), ("reading", "sound", 0.5), ("gender", "gender", 0.6), ("plural", "plural", 0.6),
         ("heard", "sense", 0.3)]
ANOTHER_MEANING, KNOWN = 0.5, 0.85
MEANT = {"written", "heard"}
SMALL = set("a an the of to or and in for with on at by as be is le la les l un une des de du d à et ou en se s sth sb "
            "something someone somebody qui que".split())


def fresh_host():
    spec = importlib.util.spec_from_file_location("host_of_a_build", HERE / "host.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def opened(value: bytes):
    return json.loads(zlib.decompress(value) if value[:1] == b"x" else value)


def stored(value) -> bytes:
    plain = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()
    return zlib.compress(plain, 9) if len(plain) > 300 else plain


def keys(file: Path, start: str) -> list[str]:
    with sqlite3.connect(f"file:{file}?mode=ro", uri=True) as db:
        end = start[:-1] + chr(ord(start[-1]) + 1)
        return [key for (key,) in db.execute("SELECT key FROM resource_entries WHERE key>=? AND key<? ORDER BY key", (start, end))]


def look_up(build, items: list[str], chosen: dict[str, Path]) -> dict[str, dict | None]:
    """Every item with its links; `None` where the package has no such item."""
    found, left = {}, [items[at : at + AT_ONCE] for at in range(0, len(items), AT_ONCE)]
    while left:
        calls = [{"call": "links", "input": {"of": "items", "items": some, "seen": []}} for some in left]
        rest = []
        for some, answer in zip(left, build.call_shared(calls, chosen)):
            answered = answer["ok"]["items"] if "ok" in answer else []
            found.update((item["item"], item) for item in answered)
            if not answered:
                found[some[0]] = None
            if some[max(1, len(answered)) :]:
                rest.append(some[max(1, len(answered)) :])
        left = rest
    return found


class Shown:
    """One link as the learner sees it."""

    def __init__(self, item: str, link: dict, sense: dict | None):
        self.item, self.name, self.kind, self.ends = item, link["link"], link["kind"], link["ends"]
        self.older, self.sense = link.get("sameAs", []), sense
        self.split = link.get("splitFrom", [])

    def text(self, end: str) -> str:
        if self.kind in MEANT and self.sense:
            notes = [note for note in self.sense.get("notes", [])]
            return "; ".join(self.sense["definitions"]) + (f" [{'; '.join(notes)}]" if notes else "")
        return "; ".join(one["v"] for one in self.ends[end]["shown"])


def shown_links(item: dict) -> list[Shown]:
    meant = [link for link in item["links"] if link["kind"] == "written"]
    senses = item.get("senses", [])
    by_dot = {link["ends"]["sense"]["dot"]: sense for link, sense in zip(meant, senses)} if len(meant) == len(senses) else {}
    return [Shown(item["item"], link, by_dot.get(link["ends"].get("sense", {}).get("dot"))) for link in item["links"]]


class Learner:
    """The history, and the names that are one link for ever."""

    def __init__(self):
        self.first: dict[str, str] = {}
        self.names: dict[str, list[str]] = {}
        self.answers: dict[str, list[tuple[int, bool, str, str]]] = defaultdict(list)
        self.clock = 0

    def group(self, name: str) -> str:
        return self.first.get(name, name)

    def join(self, one: str, other: str) -> None:
        one, other = self.group(one), self.group(other)
        if one != other:
            every = self.names.pop(one, [one]) + self.names.pop(other, [other])
            self.names[min(one, other)] = every
            self.first.update(dict.fromkeys(every, min(one, other)))

    def look(self, items: dict[str, dict | None]) -> None:
        """What `learn_names` does before a state is read."""
        for item in filter(None, items.values()):
            for link in item["links"]:
                for old in link.get("sameAs", []):
                    for end in link["ends"]:
                        self.join(f"{old}>{end}", f"{link['link']}>{end}")

    def answer(self, name: str, known: bool, text: str, item: str) -> None:
        self.clock += 1
        self.answers[name].append((self.clock, known, text, item))

    def evidence(self, name: str) -> tuple[int, bool, str, str] | None:
        """The newest answer under any name of the link."""
        every = self.names.get(self.group(name), [name])
        return max((one for each in every for one in self.answers.get(each, [])), default=None)

    def copy(self) -> Learner:
        new = Learner()
        new.first, new.names, new.clock = dict(self.first), {k: list(v) for k, v in self.names.items()}, self.clock
        new.answers.update({k: list(v) for k, v in self.answers.items()})
        return new


def learn(learner: Learner, items: dict[str, dict | None], rng: random.Random) -> Counter:
    """The learner says what they know, about what is on the screen now."""
    said = Counter()
    for name in sorted(items):
        if items[name] is None:
            continue
        links = shown_links(items[name])
        chosen = []
        for kind, end, share in ASKED:
            some = [link for link in links if link.kind == kind and end in link.ends]
            if some and rng.random() < share:
                chosen.append((some[0], end))
            if kind == "written" and len(some) > 1 and rng.random() < ANOTHER_MEANING:
                chosen.append((rng.choice(some[1:]), end))
        for link, end in chosen:
            known = rng.random() < KNOWN
            learner.answer(f"{link.name}>{end}", known, link.text(end), name)
            said[link.kind, known] += 1
        said["words"] += bool(chosen)
    return said


def words_of(text: str) -> set[str]:
    return {word for word in re.findall(r"[^\W\d_]+", text.casefold()) if word not in SMALL}


def bare(text: str) -> str:
    return " ".join(re.findall(r"\w+", text.casefold()))


class Judge:
    """Reads the two texts of a match. What it cannot settle by a rule goes to a person."""

    def __init__(self, verdicts: Path | None, work: Path):
        self.given, self.to_read, self.work = {}, {}, work
        if verdicts:
            with verdicts.open(encoding="utf-8", newline="") as file:
                rows = csv.reader(file, delimiter="\t", quoting=csv.QUOTE_NONE)
                self.given = {tuple(row[:4]): row[4] for row in rows if len(row) == 5 and row[4]}

    def of(self, link: Shown, end: str, before: str, others: list[str], one_language: bool) -> str:
        now = link.text(end)
        if bare(before) == bare(now):
            return "same text"
        if link.kind not in MEANT:
            return "WRONG: another fact"
        key = (link.item, link.kind, before, now)
        key = tuple(re.sub(r"\s+", " ", part) for part in key)
        if one_language:
            old = words_of(before)
            fits = lambda text: len(old & words_of(text)) / max(1, len(old))  # noqa: E731
            best = max(map(fits, others), default=0)
            if any(bare(before) == bare(text) for text in others) or (best > fits(now) and key not in self.given):
                return "WRONG: another meaning fits better"
            if fits(now) == 1 and words_of(now) <= old:
                return "the same words"
        if key in self.given:
            return {"right": "read: right", "wider": "READ: wider", "wrong": "WRONG: read"}[self.given[key]]
        self.to_read[key] = None
        return "not read yet"

    def save(self) -> None:
        with (self.work / "read.tsv").open("w", encoding="utf-8", newline="") as file:
            for key in self.to_read:
                file.write("\t".join([*key, ""]) + "\n")


def step(title: str, learner: Learner, items: dict[str, dict | None], judge: Judge, one_language: bool,
         update: bool = False, show: int = 6) -> Counter:
    """Changes what is on the screen, and counts what became of everything the learner has an answer about."""
    before = {name: learner.evidence(name) for name in list(learner.answers)}
    learner.look(items)
    links = [link for item in items.values() if item for link in shown_links(item)]
    screen = defaultdict(list)
    for link in links:
        for end in link.ends:
            screen[learner.group(f"{link.name}>{end}")].append((link, end))
    split = {f"{old}>{end}" for link in links for old in link.split for end in link.ends}
    texts = defaultdict(list)
    for link in links:
        for end in link.ends:
            texts[link.item, link.kind, end].append((link.name, link.text(end)))
    counts, faults = Counter(), []
    for name, old in before.items():
        now, seen = learner.evidence(name), screen.get(learner.group(name))
        state = "known" if old[1] else "unknown"
        if now[1] != old[1]:
            counts[f"{state} before and gone"] += 1
            faults.append(f"{state} -> {'known' if now[1] else 'unknown'}: {name} | {old[2]} | the newer answer was about: {now[2]}")
        elif items.get(old[3]) is None:
            counts[f"{state} before and gone"] += 1
            faults.append(f"the word is not found any more: {old[3]} | {old[2]}")
        elif seen:
            counts[f"{state}, still {state} and shown"] += 1
        else:
            counts[f"{state}, kept but not shown"] += 1
            kind, end = name.split(":", 1)[1].split("/", 1)[0], name.rsplit(">", 1)[1]
            again = [text for _, text in texts[old[3], kind, end] if bare(text) == bare(old[2])]
            if again:
                counts[f"  of these, the same text stands there untracked ({state})"] += 1
                if update and old[1]:
                    faults.append(f"same text, untracked: {name} | {old[2]}")
            elif update and name in split:
                counts[f"  of these, the meaning was divided or joined ({state})"] += 1
    for group, places in screen.items():
        now = learner.evidence(group)
        for link, end in places:
            if now is None:
                counts["links shown and untracked"] += (link.kind, end) in {(k, e) for k, e, _ in ASKED}
                continue
            if not now[1]:
                continue
            others = [text for name, text in texts[link.item, link.kind, end] if name != link.name]
            verdict = judge.of(link, end, now[2], others, one_language)
            counts[f"known now, {verdict}"] += 1
            if verdict.startswith("WRONG"):
                counts["KNOWN NOW WITHOUT EVER BEING SHOWN"] += 1
                faults.append(f"{verdict}: {link.name} | shown then: {now[2]} | shown now: {link.text(end)}")
        meanings = {link.name for link, end in places}
        if now and now[1] and len(meanings) > 1:
            counts["one answer now stands for several links"] += 1
    print(f"\n## {title}")
    for name in ("known before and gone", "KNOWN NOW WITHOUT EVER BEING SHOWN"):
        counts[name] += 0
    for name in sorted(counts, key=lambda name: (name.startswith("known now,"), name)):
        print(f"  {counts[name]:6} {name}")
    for fault in sorted(faults)[:show]:
        print(f"     ! {fault}")
    if len(faults) > show:
        print(f"     ! and {len(faults) - show} more")
    return counts


def lists(title: str, learner: Learner, build, chosen: dict[str, Path], names: list[str]) -> None:
    """A list asks for pages. The state is read as right after an update, before any word was opened."""
    every = keys(build.LEXICON, "entry/")
    place = {key: at for at, key in enumerate(every)}
    asked = [name for name in names if name.startswith("de:word/") and place.get("entry/" + plain(name), 0) > 0]
    calls = [{"call": "links", "input": {"of": "page", "after": every[place["entry/" + plain(name)] - 1], "limit": 1}} for name in asked]
    before, counts = learner.copy(), Counter()
    opened_items = look_up(build, asked, chosen)
    learner = learner.copy()
    learner.look(opened_items)
    for name, answer in zip(asked, build.call_shared(calls, chosen)):
        item = answer["ok"]["items"][0]
        assert plain(item["item"]) == plain(name), (item["item"], name)
        for main in set(item["main"].values()):
            after = learner.evidence(main)
            if after and after[1]:
                counts["known in the list" if before.evidence(main) else "untracked in the list until the word is opened"] += 1
        before.look({name: item})
    print(f"\n## {title}\n" + "\n".join(f"  {number:6} {what}" for what, number in sorted(counts.items())))


def plain(name: str) -> str:
    return urllib.parse.unquote(name.removeprefix("de:word/"))


def change_pack(source: Path, target: Path, version: str, change) -> list[str]:
    """A copy of the pack in which `change(item, record)` changed some items. Gives their names."""
    shutil.copyfile(source, target)
    with sqlite3.connect(target) as db:
        changed = []
        rows = db.execute("SELECT key, value FROM resource_entries WHERE key LIKE 'item/%' ORDER BY key").fetchall()
        for key, value in rows:
            record = opened(value)
            if change(key[5:], record):
                changed.append(key[5:])
                db.execute("UPDATE resource_entries SET value=? WHERE key=?", (stored(record), key))
        metadata = json.loads(db.execute("SELECT value FROM resource_entries WHERE key='metadata'").fetchone()[0])
        metadata["version"] = version
        db.execute("UPDATE resource_entries SET value=? WHERE key='metadata'", (json.dumps(metadata, ensure_ascii=False).encode(),))
    db.close()
    return changed


def own(record: dict) -> list[dict]:
    return [one for one in record["meanings"] if "name" in one]


def older(*meanings: dict, field: str = "was") -> list[str]:
    """The names of these meanings, then the older ones that the real pack already gives them in this field."""
    names = [one["name"] for one in meanings] + [name for one in meanings for name in one.get(field, [])]
    return list(dict.fromkeys(names))[:16]


def parted(*meanings: dict) -> list[str]:
    """Every name that a divided or joined meaning comes from. None of them may stay in `was`."""
    return list(dict.fromkeys([*older(*meanings), *older(*meanings, field="splitFrom")]))[:16]


def second_version(wanted: set[str], anchors: dict[str, list[str]], rng: random.Random):
    """The next version by the rules: renamed, given an anchor, divided, joined, moved and removed."""
    done, moving = Counter(), []

    def change(item: str, record: dict) -> bool:
        meanings, mine = record["meanings"], own(record)
        if item not in wanted:
            return False
        free = [a for a in anchors.get(item, []) if all(a != one.get("anchor") for one in meanings)]
        can = ["moved in the order"] * (len(meanings) > 1) + ["anchor taken back"] * any("anchor" in one for one in meanings)
        if mine:
            can += ["renamed", "divided", "removed" if len(meanings) > 1 else "renamed", "moved to another word"]
            can += ["given an anchor"] * bool(free) + ["joined"] * 2 * (len(mine) > 1)
        what = rng.choice(can) if can else None
        if what is None:
            return False
        one = rng.choice(mine) if mine else None
        if what == "renamed":
            one["was"], one["name"] = older(one), "v2-" + one["name"][:29]
        elif what == "given an anchor":
            one["was"], one["anchor"] = older(one), free[0]
            del one["name"]
        elif what == "divided":
            one["splitFrom"] = parted(one)
            one.pop("was", None)
            half = {**one, "name": "v2-b-" + one["name"][:27], "notes": ["second half"]}
            one["name"], one["notes"] = "v2-a-" + one["name"][:27], ["first half"]
            meanings.insert(meanings.index(one) + 1, half)
            del meanings[24:]
        elif what == "joined":
            first, second = rng.sample(mine, 2)
            first["splitFrom"] = parted(first, second)
            first.pop("was", None)
            first["name"] = "v2-j-" + first["name"][:27]
            first["texts"] = [*first["texts"], *(text for text in second["texts"] if text not in first["texts"])][:12]
            meanings.remove(second)
        elif what == "moved in the order":
            meanings.reverse()
        elif what == "anchor taken back":
            some = next(m for m in meanings if "anchor" in m)
            some["name"] = "v2-was-anchor-" + some.pop("anchor")
        elif what == "removed":
            meanings.remove(one)
        elif what == "moved to another word" and len(meanings) > 1:
            meanings.remove(one)
            # Older names belong to the word that gave them.
            moving.append({field: value for field, value in one.items() if field not in ("was", "splitFrom")})
        else:
            return False
        if moving and what == "removed":
            guest = moving.pop()
            meanings.append({**guest, "name": "v2-m-" + guest["name"][:27]})
            done["taken over from another word"] += 1
        done[what] += 1
        return True

    return change, done


def breaking(wanted: set[str], anchors: dict[str, list[str]], limit: int = 60):
    """One fault in each version. The name of the fault, and the change that makes it in some words."""
    def few(change):
        left = [limit]

        def once(item: str, record: dict) -> bool:
            if item in wanted and left[0] and change(item, record):
                left[0] -= 1
                return True
            return False
        return once

    def two(record, most=24):
        mine = own(record)
        return mine[:2] if len(mine) > 1 and len(record["meanings"]) <= most else None

    def was_twice(item, record):
        if not (pair := two(record)):
            return False
        old = pair[0]["name"]
        pair[0].update(name="v2-one", was=older(pair[0]))
        pair[1].update(name="v2-two", was=[old, *older(pair[1])][:16])
        return True

    def was_and_split(item, record):
        if not (pair := two(record)):
            return False
        old = pair[0]["name"]
        pair[0].update(name="v2-one", was=older(pair[0]))
        pair[1].update(name="v2-two", splitFrom=[old, *pair[1].get("splitFrom", [])][:16])
        return True

    def was_of_today(item, record):
        if not (pair := two(record)):
            return False
        pair[0]["was"] = [pair[1]["name"], *pair[0].get("was", [])][:16]
        return True

    def joined_with_was(item, record):
        if not (pair := two(record)):
            return False
        first, second = pair
        first.update(was=older(first, second), name="v2-joined", texts=[*first["texts"], *(t for t in second["texts"] if t not in first["texts"])][:12])
        record["meanings"].remove(second)
        return True

    def divided_with_was(item, record):
        if not (mine := own(record)) or len(record["meanings"]) > 23:
            return False
        one = mine[0]
        rest = {field: value for field, value in one.items() if field != "was"}
        record["meanings"].append({**rest, "name": "v2-rest", "notes": ["the other half"]})
        one.update(was=older(one), name="v2-half", notes=["one half"])
        return True

    def renamed_in_silence(item, record):
        if not (mine := own(record)):
            return False
        mine[0]["name"] = "v2-" + mine[0]["name"][:29]
        return True

    def name_used_again(item, record):
        if not (pair := two(record)):
            return False
        old = pair[0]["name"]
        record["meanings"].remove(pair[0])
        pair[1]["name"] = old
        return True

    def names_changed_round(item, record):
        if not (pair := two(record)):
            return False
        pair[0]["name"], pair[1]["name"] = pair[1]["name"], pair[0]["name"]
        return True

    def wrong_was(item, record):
        if not (pair := two(record)):
            return False
        first, second = older(pair[0]), older(pair[1])
        pair[0].update(name="v2-one", was=second)
        pair[1].update(name="v2-two", was=first)
        return True

    def anchors_changed_round(item, record):
        mine = [one for one in record["meanings"] if "anchor" in one]
        if len(mine) < 2:
            return False
        mine[0]["anchor"], mine[1]["anchor"] = mine[1]["anchor"], mine[0]["anchor"]
        return True

    def unknown_anchor(item, record):
        mine = [one for one in record["meanings"] if "anchor" in one]
        if not mine:
            return False
        mine[0]["anchor"] = "zzzzz9"
        return True

    return [(name.replace("_", " "), few(change)) for name, change in (
        ("was_twice", was_twice), ("was_and_split", was_and_split), ("was_of_today", was_of_today),
        ("unknown_anchor", unknown_anchor), ("joined_with_was", joined_with_was), ("divided_with_was", divided_with_was),
        ("renamed_in_silence", renamed_in_silence), ("name_used_again", name_used_again),
        ("names_changed_round", names_changed_round), ("wrong_was", wrong_was),
        ("anchors_changed_round", anchors_changed_round))]


def old_name_again(item: str, record: dict) -> bool:
    """The second version renamed a meaning. The third forgets this and gives the old name to a new meaning."""
    one = next((one for one in own(record) if one.get("was")), None)
    if one is None or len(record["meanings"]) > 23:
        return False
    old = one.pop("was")[0]
    record["meanings"].append({"name": old, "texts": [{"text": "zzz sens nouveau"}], "source": one["source"]})
    return True


def give_wrong_name(item: str, record: dict) -> bool:
    """Two meanings of *Schloss* change their older names: who knew the castle now knows the lock."""
    if item != "de:word/Schloss/noun/das":
        return False
    castle, lock = [one for one in record["meanings"] if one.get("was")][:2]
    castle["was"], lock["was"] = lock["was"], castle["was"]
    return True


def write_matches(file: Path, new, rng: random.Random, number: int = 300) -> None:
    """Meanings that two packs call by the same anchor, any word alike, and what the host shows for them."""
    names = {}
    for pack in (new.FRENCH, new.ENGLISH):
        with sqlite3.connect(f"file:{pack}?mode=ro", uri=True) as db:
            rows = db.execute("SELECT key, value FROM resource_entries WHERE key LIKE 'item/%'")
            names[pack] = {(key[5:], one["anchor"]) for key, value in rows for one in opened(value)["meanings"] if "anchor" in one}
    every = sorted(names[new.FRENCH] & names[new.ENGLISH])
    some = sorted(rng.sample(every, number))
    items = sorted({item for item, _ in some})
    french, english = (look_up(new, items, new.packs(pack)) for pack in (new.FRENCH, new.ENGLISH))
    told = {}
    with lzma.open(new.OUTPUT / "names/words.tsv.xz", "rt", encoding="utf-8") as lines:
        for line in lines:
            kind, name, _, *rest = line.rstrip("\n").split("\t") + ["", ""]
            if kind == "item" and f"de:word/{name}" in french:
                told[f"de:word/{name}"] = dict(zip(rest[0::3], rest[2::3]))

    def text(items: dict, item: str, anchor: str) -> str:
        links = [link for link in shown_links(items[item]) if link.kind == "written" and link.name.endswith("/~" + anchor)]
        return re.sub(r"\s+", " ", links[0].text("sense")) if links else "(NOT SHOWN)"

    with file.open("w", encoding="utf-8", newline="") as out:
        out.write("item\tanchor\tGerman definition\tFrench\tEnglish\n")
        for item, anchor in some:
            definition = told.get(item, {}).get(anchor, "(no definition in names/words.tsv.xz)")
            out.write("\t".join([item, anchor, definition, text(french, item, anchor), text(english, item, anchor)]) + "\n")
    print(f"\n## Matches of French and English\n  {len(every):6} in both packs, {len({i for i, _ in every})} words\n  {len(some):6} drawn with seed {SEED}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--old", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--verdicts", type=Path)
    parser.add_argument("--matches", type=Path)
    parser.add_argument("--wrong", action="store_true")
    asked = parser.parse_args()
    asked.work.mkdir(parents=True, exist_ok=True)
    new, old = fresh_host(), fresh_host()
    old.RELEASE_HOST, old.MODULE, old.LEXICON = asked.old / "calls", asked.old / "german.wasm", asked.old / "lexicon.sqlite"
    judge = Judge(asked.verdicts, asked.work)
    rng = random.Random(SEED)

    entries = [key.removeprefix("entry/") for key in keys(old.LEXICON, "entry/")]
    top = [line.split("\t")[1].removeprefix("de:word/") for line in (new.OUTPUT / "top-words.tsv").read_text(encoding="utf-8").splitlines()]
    renamed = [plain(key.removeprefix("older/")) for key in keys(new.LEXICON, "older/")]
    known = set(entries)
    ids = sorted({*rng.sample([one for one in top if one in known], FREQUENT), *rng.sample(entries, ANY), *renamed,
                  "Schloss/noun/das", "Tisch/noun/der"} & known)
    escape = lambda one: one.replace("%", "%25").replace(">", "%3E").replace("#", "%23")  # noqa: E731
    with sqlite3.connect(f"file:{old.LEXICON}?mode=ro", uri=True) as db:
        rows = db.execute("SELECT value FROM resource_entries WHERE key >= 'expression/' AND key < 'expression0'")
        expressions = sorted({one["name"] for (value,) in rows for one in opened(value)})
    names = [f"de:word/{escape(one)}" for one in ids]
    names += [f"de:expression/{escape(one)}" for one in sorted(rng.sample(expressions, min(EXPRESSIONS, len(expressions))))]

    at_first = look_up(old, names, {})
    english_file = new.ENGLISH
    if asked.wrong:
        english_file = asked.work / "wrong-en.sqlite"
        change_pack(new.ENGLISH, english_file, "wrong", give_wrong_name)
    view = {"en": look_up(new, names, new.packs(english_file)), "fr": look_up(new, names, new.packs(new.FRENCH)),
            "ru": look_up(new, names, new.packs(new.RUSSIAN)), "none": look_up(new, names, new.packs())}

    one = Learner()
    said = learn(one, at_first, random.Random(SEED + 1))
    if asked.wrong:
        castle = next(link for link in shown_links(at_first["de:word/Schloss/noun/das"]) if link.kind == "written" and "castle" in link.text("sense"))
        one.answer(f"{castle.name}>sense", True, castle.text("sense"), "de:word/Schloss/noun/das")
    print(f"# Learner A learned with the old build: {said.pop('words')} words of {len(names)}, "
          f"{sum(n for n in said.values())} answers, {sum(n for (_, k), n in said.items() if k)} known")
    print("  " + ", ".join(f"{kind} {'known' if k else 'unknown'} {n}" for (kind, k), n in sorted(said.items())))
    lost = [name for name, item in at_first.items() if item is None]
    print(f"  not found in the old build: {len(lost)} {lost[:10]}")
    step("A0. Old build -> new build with French, never with English", one.copy(), view["fr"], judge, False)
    lists("A list right after the update", one, new, new.packs(english_file), names[:400])
    step("A1. Old build -> new build with English", one, view["en"], judge, True, update=True)
    if asked.wrong:
        judge.save()
        return
    a = one.copy()
    step("A2. then French", a, view["fr"], judge, False)
    step("A3. then no pack", a, view["none"], judge, False)
    step("A4. then English again", a, view["en"], judge, True)

    two = Learner()
    said = learn(two, view["fr"], random.Random(SEED + 2))
    print(f"\n# Learner B learned with French: {said.pop('words')} words, {sum(said.values())} answers, "
          f"{sum(n for (_, k), n in said.items() if k)} known")
    start = {name: two.evidence(name)[:2] for name in list(two.answers)}
    for title, pack in (("B1. French -> English", "en"), ("B2. English -> French", "fr"), ("B3. French -> no pack", "none"),
                        ("B4. no pack -> French", "fr"), ("B5. French -> Russian", "ru"), ("B6. Russian -> French", "fr")):
        step(title, two, view[pack], judge, pack == "fr")
    same = sum(two.evidence(name)[:2] == before for name, before in start.items())
    print(f"\n  after B1 to B6: {same} of {len(start)} answers of learner B are as at the start")
    both = one.copy()
    learn(both, view["fr"], random.Random(SEED + 3))
    for title, pack in (("AB1. A also learned French -> English", "en"), ("AB2. -> Russian", "ru"), ("AB3. -> French", "fr")):
        step(title, both, view[pack], judge, False)

    anchors = {}
    with sqlite3.connect(f"file:{new.LEXICON}?mode=ro", uri=True) as db:
        for name in names:
            row = db.execute("SELECT value FROM resource_entries WHERE key=?", ("entry/" + plain(name),)).fetchone()
            anchors[name] = opened(row[0]).get("anchors", []) if row else []
    check = HERE.parents[2] / "dictionary-packs/check.py"

    def checker(pack: Path, before: Path = new.FRENCH) -> str:
        done = subprocess.run([sys.executable, "-I", "-B", str(check), str(pack), "--words", str(new.LEXICON), "--before", str(before)],
                              capture_output=True, text=True)
        lines = done.stdout.splitlines()
        return f"checker: exit {done.returncode}, {len(lines)} lines, first: {lines[0][:170]}"

    three = Learner()
    learn(three, view["fr"], random.Random(SEED + 2))
    change, done = second_version(set(names), anchors, random.Random(SEED + 4))
    file = asked.work / "fr-v2.sqlite"
    change_pack(new.FRENCH, file, "v2", change)
    broken = []
    for title, change in breaking(set(names), anchors):
        target = asked.work / f"broken-{title.replace(' ', '-')}.sqlite"
        broken.append((title, target, change_pack(new.FRENCH, target, "broken", change)))
    with ThreadPoolExecutor(new.HOSTS) as pool:
        second_said, *broken_said = pool.map(checker, [file, *(target for _, target, _ in broken)])
    print(f"\n# The second version of the French pack\n  {dict(sorted(done.items()))}\n  {second_said}")
    after = look_up(new, names, new.packs(file))
    c = three.copy()
    step("C1. French -> second version, by the rules", c, after, judge, True, update=True)
    step("C2. second version -> English", c, view["en"], judge, False)
    step("C3. English -> first version again", c, view["fr"], judge, True)

    c = three.copy()
    third = asked.work / "fr-v3.sqlite"
    used_again = change_pack(file, third, "v3", old_name_again)
    step("C4. French -> second version", c, after, judge, True, show=0)
    step(f"C5. -> a third version that gives {len(used_again)} old names to new meanings", c,
         look_up(new, names, new.packs(third)), judge, True, update=True)
    print(f"  {checker(third, file)}")

    print("\n# Versions that break one rule each")
    table = []
    for (title, file, changed), said in zip(broken, broken_said):
        number = len(changed)
        now = {**view["fr"], **look_up(new, changed, new.packs(file))}
        found = step(f"D. {title} ({number} words)", three.copy(), now, judge, True, update=True, show=2)
        print(f"  {said}")
        table.append((title, number, "found" if "exit 1" in said else "NOT found", found["known before and gone"],
                      found["KNOWN NOW WITHOUT EVER BEING SHOWN"], found["  of these, the same text stands there untracked (known)"]))
        file.unlink()
    print("\n  fault | words | checker | known and gone | known, never shown | same text untracked")
    for row in table:
        print("  " + " | ".join(map(str, row)))
    if asked.matches:
        write_matches(asked.matches, new, random.Random(SEED))
    judge.save()
    print(f"\n{len(judge.to_read)} pairs of texts are not read yet: {asked.work / 'read.tsv'}")


if __name__ == "__main__":
    main()
