"""Writes a dictionary pack as `dictionary-packs/FORMAT.md` says, one item after the other."""
import json
import sqlite3
import zlib
from pathlib import Path

# What the format allows. More meanings of a word, or more words for one, stay in the source.
MEANINGS, TEXTS, NOTES = 24, 12, 4


LEADING_WORDS = Path(__file__).resolve().parent.parent / "dictionary-packs/leading-words.json"


def version(builder: str, pins: list[dict]) -> str:
    """1.0+20261218: the builder, and the day on which the newest of its sources was published."""
    days = [pin["modified"] for pin in pins if pin.get("modified")]
    return f"{builder}+{max(days).replace('-', '')}" if days else builder


def outside_counts(found: dict, pinned: dict, least: float = 0.95, most: float = 1.25) -> list[str]:
    """One sentence for each number that a grown source does not explain."""
    return [f"{part}: {name} is {now} and was {before}." for part, numbers in found.items() for name, now in numbers.items()
            if not least * (before := pinned.get(part, {}).get(name, 0)) <= now <= most * before]


def packed(value) -> bytes:
    plain = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()
    return zlib.compress(plain, 9) if len(plain) > 300 else plain


class DictionaryPack:
    def __init__(self, path: Path, metadata: dict, texts: dict[str, str] | None = None):
        self.path, self.metadata, self.texts, self.items = path, metadata, texts, 0
        self.part = path.with_suffix(".part")
        self.part.parent.mkdir(parents=True, exist_ok=True)
        self.part.unlink(missing_ok=True)
        self.db = sqlite3.connect(self.part)
        self.db.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID")

    def add(self, item: str, meanings: list[dict]) -> None:
        """Each meaning with `texts` and perhaps `notes` as plain strings. One without texts is left out."""
        out = []
        for meaning in meanings:
            texts = list(dict.fromkeys(meaning.pop("texts")))[:TEXTS]
            notes = list(dict.fromkeys(meaning.pop("notes", [])))[:NOTES]
            if texts:
                out.append({**{field: value for field, value in meaning.items() if value}, "texts": [{"text": text} for text in texts],
                            **({"notes": notes} if notes else {})})
        if out:
            self.db.execute("INSERT INTO resource_entries VALUES(?,?)", ("item/" + item, packed({"meanings": out[:MEANINGS]})))
            self.items += 1

    def close(self) -> None:
        if self.texts:
            self.db.execute("INSERT INTO resource_entries VALUES('texts',?)", (packed(self.texts),))
        words = json.loads(LEADING_WORDS.read_text(encoding="utf-8")).get(self.metadata["meaningLanguage"])
        if words:
            self.metadata["leadingWords"] = words
        metadata = {"schema": "org.mlearn.dictionary-pack", "schemaVersion": 2, **self.metadata, "items": self.items}
        self.db.execute("INSERT INTO resource_entries VALUES('metadata',?)", (json.dumps(metadata, ensure_ascii=False).encode(),))
        self.db.commit()
        self.db.execute("VACUUM")
        self.db.close()
        self.part.replace(self.path)
