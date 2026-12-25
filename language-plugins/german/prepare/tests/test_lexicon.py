import json
import sqlite3
import sys
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from fold import MAX_VALUE  # noqa: E402
from lexicon import OUTPUT  # noqa: E402

LEXICON = OUTPUT / "lexicon.sqlite"
TEXTS = [str]
# The fields the reader takes (`src/lexicon.rs`). It refuses a whole entry when one has another type.
ENTRY = {
    "lemma": str, "class": str, "gender": TEXTS, "genderFrom": str, "plural": TEXTS, "pluralFrom": str, "ipa": TEXTS,
    "parts": [{"text": str, "id": str}],
    "senses": [{"glosses": TEXTS, "tags": TEXTS, "region": TEXTS, "source": str}],
    "prefix": str, "separable": bool, "base": str, "past": TEXTS, "participle": TEXTS, "present": TEXTS,
    "formsFrom": str, "auxiliary": TEXTS, "asks": [{"case": str, "preposition": str}], "region": TEXTS,
    "variantOf": str, "variant": str, "resembles": {"word": str, "means": str},
}


def fits(value, shape) -> bool:
    if isinstance(shape, list):
        return isinstance(value, list) and all(fits(item, shape[0]) for item in value)
    if isinstance(shape, dict):
        return isinstance(value, dict) and all(fits(value[key], kind) for key, kind in shape.items() if key in value)
    return isinstance(value, shape)


def fault(value) -> str | None:
    if not isinstance(value, bytes) or len(value) > MAX_VALUE:
        return "no bytes, or more than 64 KiB"
    try:
        entry = json.loads((zlib.decompress(value) if value[:1] == b"x" else value).decode("utf-8"))
    except (zlib.error, ValueError) as error:
        return repr(error)
    if not isinstance(entry, dict) or not entry.get("lemma") or not entry.get("class"):
        return "no lemma or class"
    wrong = [key for key, shape in ENTRY.items() if key in entry and not fits(entry[key], shape)]
    return f"wrong type: {', '.join(wrong)}" if wrong else None


class BuiltEntries(unittest.TestCase):
    @unittest.skipUnless(LEXICON.exists(), "lexicon.sqlite is not built")
    def test_every_entry_opens_with_the_types_the_reader_takes(self):
        db = sqlite3.connect(f"file:{LEXICON}?mode=ro", uri=True)
        self.addCleanup(db.close)
        rows = db.execute("SELECT key, value FROM resource_entries WHERE key >= 'entry/' AND key < 'entry0'")
        count, faults = 0, {}
        for key, value in rows:
            count += 1
            if found := fault(value):
                faults[key] = found
        self.assertGreater(count, 0)
        self.assertEqual(len(faults), 0, list(faults.items())[:10])


if __name__ == "__main__":
    unittest.main()
