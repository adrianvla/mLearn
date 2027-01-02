"""Prepares the dictionary packs for Japanese that are not made from JMdict: French, from the French Wiktionary. Offline by default, no learner
data. `tools/prepare-japanese.py` has to have built the words.

`acquire` fetches the sources named in `packs-pin.json`, and `acquire --newest` the state that is published today (see `extracts.py`). `pack`
makes the packs and takes the `state.json` of the latter as MLEARN_JAPANESE_PACKS_PIN. `counts` then compares what came out with
`packs-counts.json`, and `counts --pin` writes that file. A release is never built from the newest state: its names have to be in
language-plugins/japanese/names."""
from pathlib import Path
import json
import os
import re
import sqlite3
import sys
import zlib

ROOT = Path(__file__).resolve().parent.parent
PACKAGE = ROOT / "language-plugins/japanese"
sys.path[:0] = [str(ROOT / "tools"), str(PACKAGE / "prepare")]

from dictionary_pack import DictionaryPack, outside_counts, version  # noqa: E402
from extracts import Sources  # noqa: E402
from french import Entries, French, reading_key  # noqa: E402
from japanese_meanings import MeaningNames  # noqa: E402

PIN_PATH = Path(os.environ.get("MLEARN_JAPANESE_PACKS_PIN", PACKAGE / "packs-pin.json"))
CACHE = Path(os.environ.get("MLEARN_JAPANESE_PACKS_SOURCES", ROOT / ".mlearn/japanese-pack-sources"))
OUTPUT = Path(os.environ.get("MLEARN_JAPANESE_OUTPUT", ROOT / "target/japanese"))
NAMES, COUNTS, PACK = PACKAGE / "names/ja-fr.tsv.xz", PACKAGE / "packs-counts.json", OUTPUT / "packs/ja-fr.sqlite"
SOURCE = "frwiktionary-japanese.jsonl.gz"


def opened(data: bytes):
    return json.loads(zlib.decompress(data) if data[:1] == b"x" else data)


def words() -> sqlite3.Connection:
    return sqlite3.connect(f"file:{OUTPUT / 'lexicon-v1.sqlite'}?mode=ro&immutable=1", uri=True)


def metadata(db, pin: dict) -> dict:
    words = opened(db.execute("SELECT value FROM resource_entries WHERE key='metadata'").fetchone()[0])
    attribution = "French Wiktionary contributors, https://fr.wiktionary.org; Wiktextract (kaikki.org, Tatu Ylonen)"
    said = {"license": "CC-BY-SA-4.0 OR GFDL-1.3-or-later", "attribution": attribution, "url": pin["url"], "sha256": pin["sha256"],
            **({"retrieved": pin["retrieved"]} if "retrieved" in pin else {})}
    return {"id": "org.mlearn.ja-fr", "version": version("1.0", [pin]), "name": "Japonais – français", "language": "ja", "meaningLanguage": "fr",
            "meaningLanguageName": "français", "words": {"package": words["package"], "release": words["release"]}, "license": "CC-BY-SA-4.0",
            "attribution": "Wiktionary contributors; extracted by Wiktextract (kaikki.org, Tatu Ylonen); selected by mLearn",
            "sources": [{"id": "fr-wiktionary", "name": "French Wiktionary, its Japanese words", **said},
                        {"id": "fr-turned", "name": "French Wiktionary, Japanese translations of its own words, turned round", **said}]}


def read_pages() -> dict[tuple[str, str], str | None]:
    """Pages that somebody compared with the English: the spelling, the first text, and the entry or - for none."""
    rows = [line.split("\t") for line in (ROOT / "dictionary-packs/japanese/fr-pages.tsv").read_text(encoding="utf-8").splitlines()]
    return {(spelling, text): None if item == "-" else item for spelling, text, item in rows}


def untold(db, texts: dict[str, str]) -> list[str]:
    """The notes on use in the dictionary that a pack does not say in its language. JMdict may add one."""
    phrases = {phrase for (value,) in db.execute("SELECT value FROM resource_entries WHERE key >= 'entry/' AND key < 'entry0'")
               for sense in opened(value)["senses"] for phrase in sense.get("usage", ())}
    return sorted(phrase for phrase in phrases if "usage." + re.sub(r"[^a-z0-9]+", "-", phrase.lower()).strip("-") not in texts)


def pack() -> None:
    pin = next(source for source in json.loads(PIN_PATH.read_text())["sources"] if source["file"] == SOURCE)
    db = words()
    french = French(Entries(db, opened), read_pages()).read(CACHE / SOURCE)
    if stale := french.read_pages.keys() - french.used:
        print(f"Rows of fr-pages.tsv that fit no page any more: {sorted(stale)}")
    names = MeaningNames(NAMES)
    texts = json.loads((ROOT / "dictionary-packs/japanese/fr-texts.json").read_text(encoding="utf-8"))
    if missing := untold(db, texts):
        raise SystemExit(f"fr-texts.json has no French for these notes of JMdict: {', '.join(missing)}")
    out = DictionaryPack(PACK, metadata(db, pin), texts)
    for item in sorted(french.pages.keys() | french.turned.keys()):
        meanings = french.meanings(item)
        given = names.name(item, [((), tuple(meaning["texts"])) for meaning in meanings])
        out.add(item, [{"name": name, **meaning} for name, meaning in zip(given, meanings)])
    out.close()
    db.close()
    if not names.write(OUTPUT / "names" / NAMES.name):
        print(f"NOT FOR A RELEASE: meanings got names that language-plugins/japanese/names does not hold. Copy the list from {OUTPUT / 'names'} there.")
    print(f"{PACK.name}: {PACK.stat().st_size} bytes, {out.items} items, {dict(french.counts)}")


def counted() -> dict:
    """What the pack has, and for how many of the words that are met most, and of those of each level of a course."""
    with sqlite3.connect(f"file:{PACK}?mode=ro&immutable=1", uri=True) as db:
        items = {key[len("item/"):]: opened(value)["meanings"] for key, value in db.execute(
            "SELECT key, value FROM resource_entries WHERE key >= 'item/' AND key < 'item0'")}
    db, often, levels = words(), [], {}
    taught = {key: opened(value)["jlpt"] for key, value in db.execute("SELECT key, value FROM resource_entries WHERE key >= 'linguistic/' AND key < 'linguistic0'")}
    for key, value in db.execute("SELECT key, value FROM resource_entries WHERE key >= 'entry/' AND key < 'entry0'"):
        entry = opened(value)
        often.append((-entry.get("perMillion", 0), entry["targetId"]))
        for one in entry["variants"]:
            for level in taught.get(reading_key(one["written"], one["reading"]), ()) if one["written"] not in entry.get("rare", ()) else ():
                levels.setdefault(level, set()).add(entry["targetId"])
    frequent = [item for _, item in sorted(often)]
    meanings = [meaning for one in items.values() for meaning in one]
    return {"ja-fr": {"items": len(items), "meanings": len(meanings), "examples": sum(len(one.get("examples", ())) for one in meanings)},
            "frequent": {str(most): sum(item in items for item in frequent[:most]) for most in (500, 1000, 2000, 5000)},
            "levels": {f"N{level}": sum(item in items for item in found) for level, found in sorted(levels.items(), reverse=True)}}


def counts(arguments: list[str]) -> None:
    found = counted()
    if arguments == ["--pin"]:
        COUNTS.write_text(json.dumps(found, indent=2) + "\n", encoding="utf-8")
    elif faults := outside_counts(found, json.loads(COUNTS.read_text(encoding="utf-8"))):
        raise SystemExit("\n".join(faults))
    print(json.dumps(found))


def main(arguments: list[str]) -> None:
    match arguments:
        case ["acquire", *rest]:
            Sources(PIN_PATH, CACHE, "ja").command(rest)
        case ["pack"]:
            pack()
        case ["counts", *rest]:
            counts(rest)
        case _:
            raise SystemExit("usage: prepare-japanese-packs.py acquire [--pin | --newest] | pack | counts [--pin]")


if __name__ == "__main__":
    main(sys.argv[1:])
