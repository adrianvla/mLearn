"""Writes a dictionary pack as `dictionary-packs/FORMAT.md` says, one item after the other."""
import json
import sqlite3
import zlib
from pathlib import Path

# What the format allows. More meanings of a word, or more words for one, stay in the source.
MEANINGS, TEXTS, NOTES = 24, 12, 4


def packed(value) -> bytes:
    plain = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()
    return zlib.compress(plain, 9) if len(plain) > 300 else plain


class DictionaryPack:
    def __init__(self, path: Path, metadata: dict):
        self.path, self.metadata, self.items = path, metadata, 0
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
                out.append({**meaning, "texts": [{"text": text} for text in texts], **({"notes": notes} if notes else {})})
        if out:
            self.db.execute("INSERT INTO resource_entries VALUES(?,?)", ("item/" + item, packed({"meanings": out[:MEANINGS]})))
            self.items += 1

    def close(self) -> None:
        metadata = {"schema": "org.mlearn.dictionary-pack", "schemaVersion": 2, **self.metadata, "items": self.items}
        self.db.execute("INSERT INTO resource_entries VALUES('metadata',?)", (json.dumps(metadata, ensure_ascii=False).encode(),))
        self.db.commit()
        self.db.execute("VACUUM")
        self.db.close()
        self.part.replace(self.path)
