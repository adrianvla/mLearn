"""What a build of the words and the packs came to, and whether that is far from the state the numbers in counts.json are of. A hash only
says that a source has changed; these say whether something was lost on the way."""
import json
import sqlite3
import zlib
from pathlib import Path

from lexicon import OUTPUT, ROOT, log

PATH = ROOT / "language-plugins/german/counts.json"
# So much less or more than before is a source that grew. Anything else is looked at by a person.
LEAST, MOST = 0.95, 1.25
# Of the most frequent words hardly one may lose its meaning.
FREQUENT, LOST = 3000, 15


def opened(value: bytes):
    return json.loads(zlib.decompress(value) if value[:1] == b"x" else value)


def rows(path: Path, prefix: str):
    db = sqlite3.connect(f"file:{path}?mode=ro&immutable=1", uri=True)
    try:
        for key, value in db.execute("SELECT key, value FROM resource_entries WHERE key >= ? AND key < ?", (prefix, prefix[:-1] + "0")):
            yield key[len(prefix):], opened(value)
    finally:
        db.close()


def counted(output: Path) -> dict:
    entries = [entry for _, entry in rows(output / "lexicon.sqlite", "entry/")]
    found = {"words": {"entries": len(entries), "anchors": sum(len(entry.get("anchors", ())) for entry in entries)}}
    frequent = [line.split("\t")[1] for line in (output / "top-words.tsv").read_text(encoding="utf-8").splitlines()[:FREQUENT]]
    for path in sorted((output / "packs").glob("de-*.sqlite")):
        items = dict(rows(path, "item/"))
        meanings = [meaning for item in items.values() for meaning in item["meanings"]]
        found[path.stem] = {"items": len(items), "meanings": len(meanings), "anchored": sum("anchor" in one for one in meanings),
                            "texts": sum(len(one["texts"]) for one in meanings), "frequent": sum(word in items for word in frequent)}
    return found


def outside(found: dict, pinned: dict) -> list[str]:
    """One sentence for each number that a grown source does not explain."""
    faults = [f"{part} is missing." for part in pinned if part not in found]
    for part, numbers in found.items():
        for name, now in numbers.items():
            before = pinned.get(part, {}).get(name)
            if before is None:
                faults.append(f"Nobody has pinned {name} of {part}.")
            elif name == "frequent" and now < before - LOST:
                faults.append(f"{part}: of the {FREQUENT} most frequent words {now} have a meaning, and {before} had one.")
            elif name != "frequent" and not LEAST * before <= now <= MOST * before:
                faults.append(f"{part}: {name} is {now} and was {before}.")
    return faults


def main(arguments: list[str]) -> None:
    found = counted(OUTPUT)
    if arguments == ["--pin"]:
        PATH.write_text(json.dumps(found, indent=2) + "\n", encoding="utf-8")
        log(f"{PATH.name} written")
        return
    if faults := outside(found, json.loads(PATH.read_text(encoding="utf-8"))):
        raise SystemExit("\n".join(faults))
    log("every count is near the pinned one")
