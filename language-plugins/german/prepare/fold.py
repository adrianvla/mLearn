"""Spelling helpers and the value encoding the host and the package agree on."""
import json
import zlib

MAX_KEY = 256
MAX_VALUE = 64 * 1024

ARTICLES = {"der", "die", "das", "des", "dem", "den", "ein", "eine", "einer", "eines", "einem", "einen"}
PRONOUNS = {"ich", "du", "er", "sie", "es", "wir", "ihr", "Sie", "er/sie/es", "man"}
REFLEXIVES = {"mich", "dich", "sich", "uns", "euch", "mir", "dir"}


def fold(text: str) -> str:
    """Lower case with ß as ss. Umlauts stay."""
    return text.lower().replace("ß", "ss")


def escaped(name: str) -> str:
    """The name of a word as a part of the name of an item."""
    return name.replace("%", "%25").replace(">", "%3E").replace("#", "%23")


def without_apostrophes(text: str) -> str:
    return text.replace("'", "").replace("\u2019", "")


def encoded(value) -> bytes:
    data = json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True).encode()
    if len(data) > MAX_VALUE:
        raise ValueError("value exceeds 64 KiB")
    return data


def packed(value) -> bytes:
    """JSON, packed with zlib when that is shorter. Packed data starts with x, JSON never does."""
    data = encoded(value)
    small = zlib.compress(data, 9)
    return small if len(small) < len(data) else data


def opened(data: bytes):
    return json.loads(zlib.decompress(data) if data[:1] == b"x" else data)
