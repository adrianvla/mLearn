"""Makes small packs and word lists for the tests."""
import copy
import json
import sqlite3
from pathlib import Path

TABLE = "CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID"
TISCH, SCHLOSS, OWN = "de:word/Tisch/noun/der", "de:word/Schloss/noun/das", "pack:org.example.de-fr/Znüni"
METADATA = {
    "schema": "org.mlearn.dictionary-pack", "schemaVersion": 2, "id": "org.example.de-fr", "version": "1.0",
    "name": "Allemand – français", "language": "de", "meaningLanguage": "fr", "meaningLanguageName": "français",
    "words": {"package": "org.mlearn.german", "release": "1"}, "license": "CC0-1.0", "attribution": "Example",
    "sources": [{"id": "me", "name": "Example", "license": "CC0-1.0", "attribution": "Example"}], "items": 3}
VALID = {
    "metadata": METADATA,
    "item/" + TISCH: {"meanings": [
        {"anchor": "k7q2mx", "texts": [{"text": "table", "article": "la"}], "source": "me"}]},
    "item/" + SCHLOSS: {
        "meanings": [
            {"name": "chateau", "texts": [{"text": "château", "article": "le"}], "source": "me", "was": ["palais"]},
            {"name": "serrure", "texts": [{"text": "serrure", "article": "la"}], "source": "me", "labels": ["rare"],
             "examples": [{"text": "Das Schloß klemmt.", "word": [[4, 11]], "means": "La serrure est bloquée."}]}],
        "falseFriends": [{"word": "chose", "means": "Sache"}]},
    "item/" + OWN: {
        "meanings": [{"name": "pause", "texts": [{"text": "dix-heures"}], "source": "me", "regions": ["CH"]}],
        "word": {"title": "Znüni", "facts": [{"label": "Pluriel", "value": "Znüni"}]}},
    "form/znüni": [OWN],
    "texts": {"kind.gender": "Genre"}}


def valid() -> dict:
    return copy.deepcopy(VALID)


def write(path: Path, entries: dict) -> Path:
    """Bytes and texts are stored as they are, everything else as JSON."""
    path.unlink(missing_ok=True)
    db = sqlite3.connect(path)
    db.execute(TABLE)
    for key, value in entries.items():
        if not isinstance(value, (bytes, str)):
            value = json.dumps(value, ensure_ascii=False).encode()
        db.execute("INSERT INTO resource_entries VALUES(?, ?)", (key, value))
    db.commit()
    db.close()
    return path
