"""Checks a dictionary pack against FORMAT.md.

python3 -I -B dictionary-packs/check.py <pack> [--words <lexicon.sqlite>] [--before <older version>] [--reviewed <list>]

Exit 0 and a summary for a valid pack; exit 1 and one sentence for each fault. The file is never trusted.
"""
from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
import unicodedata
import zlib
from collections import Counter
from itertools import zip_longest
from pathlib import Path

SCHEMA = "org.mlearn.dictionary-pack"
VERSION = 2
MAX_FILE = 64 * 1024 * 1024
MAX_WORDS_FILE = 128 * 1024 * 1024
MAX_ENTRIES = 1_000_000
MAX_KEY = 256
MAX_STORED = 64 * 1024
MAX_UNPACKED = 16 * 1024
MAX_WORDS_UNPACKED = 64 * 1024
MAX_FAULTS = 50
# Every meaning and each of its older names, times the word and each of its older names.
MAX_NAMES = 128
# Steps of the SQLite machine for the whole check. A pack of the largest size needs far fewer.
MAX_STEPS = 2_000_000_000
STEPS = 1_000_000

LABELS = {
    "colloquial", "slang", "vulgar", "derogatory", "humorous", "ironic", "euphemistic", "childish", "formal",
    "literary", "jargon", "dated", "archaic", "obsolete", "historical", "rare", "regional", "dialectal",
    "nonstandard", "figurative", "idiomatic", "transitive", "intransitive", "reflexive", "impersonal",
    "singular-only", "plural-only", "uncountable"}

PACK_ID = re.compile(r"[a-z0-9](?:[a-z0-9.-]{1,62})[a-z0-9]")
PACK_VERSION = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+-]{0,63}")
LANGUAGE = re.compile(r"[a-z]{2,3}(?:-[A-Za-z0-9]{2,8})*")
SOURCE_ID = re.compile(r"[a-z0-9-]{1,16}")
MEANING_NAME = re.compile(r"[a-z0-9-]{1,32}")
REGION = re.compile(r"[A-Z]{2}(?:-[A-Z0-9]{1,3})?")
TEXT_ID = re.compile(r"[a-z][a-z0-9-]*(?:\.[A-Za-z0-9-]+)+")
DATE = re.compile(r"\d{4}-\d{2}-\d{2}")
SHA256 = re.compile(r"[0-9a-f]{64}")
ITEM = re.compile(r"[a-z][a-z0-9-]*:[^\s/:](?:.*\S)?")
ESCAPE = re.compile(r"%(?!25|2F|3E|23)")


class Fault(Exception):
    """One sentence for the person who made the pack."""


def quote(value) -> str:
    """A name from the file, safe to print and short."""
    text = json.dumps(value, ensure_ascii=False) if not isinstance(value, bytes) else repr(value)
    text = "".join(c if c.isprintable() else "?" for c in text)
    return text if len(text) <= 100 else text[:99] + "…"


def open_table(path: Path, limit: int, what: str) -> sqlite3.Connection:
    """The table `resource_entries` of a file, opened so that nothing in the file can run or write."""
    if not path.is_file():
        raise Fault(f"There is no {what} at {quote(str(path))}.")
    size = path.stat().st_size
    if size > limit:
        raise Fault(f"The {what} has {size} bytes, more than the {limit} allowed.")
    with path.open("rb") as file:
        head = file.read(100)
    if len(head) < 100 or not head.startswith(b"SQLite format 3\0"):
        raise Fault(f"The {what} is not an SQLite file.")
    if head[18:20] != b"\1\1":
        raise Fault(f"The {what} is in WAL mode, which cannot be opened read-only; run PRAGMA journal_mode=DELETE.")
    if head[56:60] != b"\0\0\0\1":
        raise Fault(f"The {what} does not keep its text in UTF-8.")
    db = sqlite3.connect(path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
    left = [MAX_STEPS // STEPS]

    def step() -> bool:
        left[0] -= 1
        return left[0] < 0

    db.set_progress_handler(step, STEPS)
    db.text_factory = bytes
    for pragma in ("trusted_schema=OFF", "query_only=ON", "cell_size_check=ON", "mmap_size=0"):
        db.execute("PRAGMA " + pragma)
    names = db.execute("SELECT type, name FROM sqlite_master WHERE name NOT LIKE 'sqlite_autoindex_%'").fetchmany(2)
    if names != [(b"table", b"resource_entries")]:
        raise Fault(f"The {what} must hold one table named resource_entries and nothing else.")
    columns = [(name, kind.upper(), key) for _, name, kind, _, _, key in
               db.execute("PRAGMA table_info(resource_entries)")]
    if columns != [(b"key", b"TEXT", 1), (b"value", b"BLOB", 0)]:
        raise Fault(f"The table of the {what} must have the columns key TEXT PRIMARY KEY and value BLOB.")
    order = db.execute("""SELECT x.coll FROM pragma_index_list('resource_entries') i
                          JOIN pragma_index_xinfo(i.name) x WHERE i.origin='pk' AND x.name='key'""").fetchone()
    if order is None or order[0].upper() != b"BINARY":
        raise Fault(f"The keys of the {what} must be compared as bytes (COLLATE BINARY, which is the default).")
    return db


def unpack(value: bytes, limit: int) -> bytes:
    """The plain value. Never unpacks more than the limit."""
    if len(value) > MAX_STORED:
        raise Fault(f"is stored in more than {MAX_STORED} bytes")
    if value[:1] == b"x":
        reader = zlib.decompressobj()
        try:
            plain = reader.decompress(value, limit + 1)
        except zlib.error:
            raise Fault("has damaged packed data") from None
        if len(plain) <= limit and (not reader.eof or reader.unused_data):
            raise Fault("has damaged packed data")
        value = plain
    if len(value) > limit:
        raise Fault(f"has more than {limit} bytes once it is unpacked")
    return value


def once(pairs: list) -> dict:
    found = dict(pairs)
    if len(found) != len(pairs):
        raise Fault("names a field twice")
    return found


def no_constant(name: str):
    raise ValueError(name)


def decode(value: bytes, limit: int = MAX_UNPACKED):
    plain = unpack(value, limit)
    try:
        text = plain.decode("utf-8")
        found = json.loads(text, object_pairs_hook=once, parse_constant=no_constant)
        json.dumps(found, ensure_ascii=False).encode("utf-8")
    except (ValueError, RecursionError):
        raise Fault("is not JSON in UTF-8") from None
    return found


def is_text(value, most: int) -> bool:
    """`most` counts bytes, as the reader does."""
    return (isinstance(value, str) and 0 < len(value.encode()) <= most and value == value.strip()
            and unicodedata.is_normalized("NFC", value)
            and not any(unicodedata.category(c) in ("Cc", "Cs", "Zl", "Zp") for c in value))


def shape(pattern: re.Pattern):
    return lambda value: isinstance(value, str) and pattern.fullmatch(value) is not None


def text(most: int):
    return lambda value: is_text(value, most)


def word(most: int):
    """A text that becomes part of a name, where the signs / % > # are written with three."""
    return lambda value: is_text(value, most) and len(value.encode()) + 2 * len(re.findall("[/%>#]", value)) <= most


def is_count(value) -> bool:
    return type(value) is int and value >= 0


def is_object(value) -> bool:
    return isinstance(value, dict)


def listing(check, most: int):
    """A list with at least one value and none twice."""
    def fits(value) -> bool:
        return (isinstance(value, list) and 0 < len(value) <= most and all(check(one) for one in value)
                and len({json.dumps(one, sort_keys=True) for one in value}) == len(value))
    return fits


def is_item(name) -> bool:
    return (is_text(name, MAX_KEY - len("item/"))
            and ITEM.fullmatch(name) is not None and not re.search("[>#]", name) and not ESCAPE.search(name))


def is_leading(value) -> bool:
    def is_word(one) -> bool:
        return is_text(one, 32) and one == one.lower() and not re.search(r"[\s’]", one)
    return isinstance(value, list) and 0 < len(value) <= 32 and all(map(is_word, value)) and len(set(value)) == len(value)


# What each object may hold: the check of each field, and what the field must be, in words.
Fields = dict

METADATA: Fields = {
    "schema": (lambda v: v == SCHEMA, f"{quote(SCHEMA)}"),
    "schemaVersion": (lambda v: type(v) is int and v == VERSION, f"the whole number {VERSION}"),
    "id": (shape(PACK_ID), "3 to 64 small letters, digits, dots and hyphens"),
    "version": (shape(PACK_VERSION), "1 to 64 letters, digits and . _ + -"),
    "name": (text(800), "a text of at most 800 bytes"),
    "language": (shape(LANGUAGE), "a language tag such as de"),
    "meaningLanguage": (shape(LANGUAGE), "a language tag such as fr"),
    "meaningLanguageName": (text(240), "a text of at most 240 bytes"),
    "leadingWords": (is_leading, "a list of 1 to 32 different words in small letters, each without blanks and of at most 32 bytes, with ' as the apostrophe"),
    "words": (is_object, "an object with package and release"),
    "license": (text(800), "a text of at most 800 bytes"),
    "attribution": (text(2000), "a text of at most 2000 bytes"),
    "sources": (lambda v: isinstance(v, list) and 0 < len(v) <= 16 and all(map(is_object, v)), "a list of 1 to 16 objects"),
    "items": (is_count, "a whole number"),
}
WORDS: Fields = {
    "package": (text(128), "the id of a language package"),
    "release": (text(128), "the release of its word names"),
}
SOURCE: Fields = {
    "id": (shape(SOURCE_ID), "1 to 16 small letters, digits and hyphens"),
    "name": (text(800), "a text of at most 800 bytes"),
    "license": (text(800), "a text of at most 800 bytes"),
    "attribution": (text(2000), "a text of at most 2000 bytes"),
    "url": (lambda v: is_text(v, 500) and v.startswith(("https://", "http://")), "a web address"),
    "retrieved": (shape(DATE), "a date such as 2026-12-27"),
    "sha256": (shape(SHA256), "64 small hexadecimal digits"),
}
RECORD: Fields = {
    "meanings": (lambda v: isinstance(v, list) and 0 < len(v) <= 24 and all(map(is_object, v)), "a list of 1 to 24 objects"),
    "falseFriends": (lambda v: isinstance(v, list) and 0 < len(v) <= 8 and all(map(is_object, v)), "a list of 1 to 8 objects"),
    "was": (listing(is_item, 16), "a list of 1 to 16 different item names"),
    "word": (is_object, "an object with title"),
}
MEANING: Fields = {
    "anchor": (shape(MEANING_NAME), "1 to 32 small letters, digits and hyphens"),
    "name": (shape(MEANING_NAME), "1 to 32 small letters, digits and hyphens"),
    "texts": (lambda v: isinstance(v, list) and 0 < len(v) <= 12 and all(map(is_object, v)), "a list of 1 to 12 objects"),
    "source": (shape(SOURCE_ID), "the id of a source"),
    "labels": (listing(lambda v: isinstance(v, str) and v in LABELS, 8), "a list of different labels from FORMAT.md"),
    "regions": (listing(shape(REGION), 8), "a list of different regions such as CH"),
    "asks": (listing(text(400), 8), "a list of 1 to 8 different codes"),
    "examples": (lambda v: isinstance(v, list) and 0 < len(v) <= 4 and all(map(is_object, v)), "a list of 1 to 4 objects"),
    "notes": (listing(text(1200), 4), "a list of 1 to 4 different texts of at most 1200 bytes"),
    "was": (listing(shape(MEANING_NAME), 16), "a list of 1 to 16 different older names of this pack"),
    "splitFrom": (listing(shape(MEANING_NAME), 16), "a list of 1 to 16 different older names of this pack"),
}
WRITTEN: Fields = {
    "text": (text(800), "a text of 1 to 800 bytes"),
    "article": (text(64), "a text of at most 64 bytes"),
    "gender": (text(64), "a text of at most 64 bytes"),
}
EXAMPLE: Fields = {
    "text": (text(800), "a text of 1 to 800 bytes"),
    "word": (lambda v: isinstance(v, list) and 0 < len(v) <= 8, "a list of 1 to 8 places"),
    "means": (text(800), "a text of at most 800 bytes"),
    "by": (text(240), "a text of at most 240 bytes"),
}
FALSE_FRIEND: Fields = {
    "word": (word(100), "a text of at most 100 bytes, where / % > # count as three"),
    "means": (text(800), "a text of at most 800 bytes"),
}
OWN_WORD: Fields = {
    "title": (word(400), "a text of at most 400 bytes, where / % > # count as three"),
    "facts": (lambda v: isinstance(v, list) and 0 < len(v) <= 8 and all(map(is_object, v)), "a list of 1 to 8 objects"),
}
FACT: Fields = {
    "label": (text(240), "a text of at most 240 bytes"),
    "value": (text(800), "a text of at most 800 bytes"),
}
CALLED = {"license": "licence", "texts": "text", "sources": "source", "meanings": "meaning"}


def fields(found: dict, allowed: Fields, needed: tuple, where: str) -> list[str]:
    """The faults of one object: fields that are missing, unknown or of the wrong shape."""
    faults = [f"{where} has no {CALLED.get(name, name)} (field {quote(name)})." for name in needed if name not in found]
    for name, value in found.items():
        if name not in allowed:
            faults.append(f"{where} has the unknown field {quote(name)}.")
        elif not allowed[name][0](value):
            empty = value in ("", [])
            said = f"{where} has an empty {CALLED.get(name, name)} (field {quote(name)})" if empty else (
                f"{where} has {quote(value)} as {quote(name)}")
            loose = isinstance(value, str) and not unicodedata.is_normalized("NFC", value)
            must = "composed (Unicode NFC), not a letter and its accent as two signs" if loose else allowed[name][1]
            faults.append(f"{said}; it must be {must}.")
    return faults


def of_kind(found: dict, name: str, kind: type) -> list:
    """The usable values of a list, so that one bad value does not hide the faults of the others."""
    value = found.get(name)
    return [one for one in value if isinstance(one, kind)] if isinstance(value, list) else []


def objects(found: dict, name: str) -> list[dict]:
    return of_kind(found, name, dict)


def strings(found: dict, name: str) -> list[str]:
    return of_kind(found, name, str)


def name_of(meaning: dict) -> str | None:
    """What the pack calls a meaning. Without a name of its own that is the text of its anchor."""
    name = meaning.get("name", meaning.get("anchor"))
    return name if isinstance(name, str) else None


def are_places(places, sentence: str) -> bool:
    """Whether each [from, to) is a stretch of the sentence in bytes of UTF-8, one after the other."""
    plain, end = sentence.encode(), 0
    for place in places if isinstance(places, list) else [None]:
        if not (isinstance(place, list) and len(place) == 2 and all(map(is_count, place)) and end <= place[0] < place[1] <= len(plain)):
            return False
        end = place[1]
        # A letter of more than one byte is never cut: its later bytes all begin with the bits 10.
        if any(at < len(plain) and plain[at] & 0xC0 == 0x80 for at in place):
            return False
    return True


class Pack:
    def __init__(self, db: sqlite3.Connection, reviewed: frozenset[tuple[str, str]] = frozenset()):
        self.db = db
        self.reviewed = reviewed
        self.faults: list[str] = []
        self.hidden = 0
        self.metadata: dict = {}
        self.sources: set[str] = set()
        self.counts: Counter = Counter()
        self.anchors: dict[str, list[str]] = {}
        self.own: set[str] = set()
        self.found_by_form: set[str] = set()
        # An older name of an own word, and the words that claim it; and what the keys older/ say.
        self.renamed: dict[str, list[str]] = {}
        self.leads: dict[str, list[str]] = {}

    def fault(self, *sentences: str) -> None:
        for sentence in sentences:
            if len(self.faults) < MAX_FAULTS:
                self.faults.append(sentence)
            else:
                self.hidden += 1

    def check(self) -> None:
        self.check_metadata()
        self.check_entries()
        for name in sorted(self.own - self.found_by_form):
            self.fault(f"The pack's own word {quote(name)} has no key form/, so no text can find it.")
        for name in sorted(self.found_by_form - self.own):
            self.fault(f"A key form/ names {quote(name)}, which is not one of the pack's own words.")
        self.check_renamed()
        said = self.metadata.get("items")
        if is_count(said) and said != self.counts["items"]:
            self.fault(f"The metadata promises {said} items, but the pack has {self.counts['items']}.")

    def check_renamed(self) -> None:
        """An older name of an own word counts fully for ever, so it must be gone and lead to one word."""
        for old, words in sorted(self.renamed.items()):
            if not old.startswith(f"pack:{self.metadata.get('id')}/"):
                self.fault(f"{quote(words[0])} gives {quote(old)} as an older name, which is no own word of this pack.")
            elif old in self.own:
                self.fault(f"{quote(words[0])} gives {quote(old)} as an older name, but that is still a word of the pack.")
            elif len(words) > 1:
                self.fault(f"{quote(old)} is the older name of {len(words)} words, such as {quote(words[0])}; it can lead to only one.")
            elif self.leads.get(old) != words:
                self.fault(f"{quote(words[0])} gives {quote(old)} as an older name, so the key {quote('older/' + old)} must "
                           "have a list with this word alone.")
        for old in sorted(self.leads.keys() - self.renamed.keys()):
            self.fault(f"The key {quote('older/' + old)} is there, but no word gives that name in \"was\".")

    def check_metadata(self) -> None:
        row = self.db.execute("SELECT typeof(value), substr(value, 1, ?) FROM resource_entries WHERE key='metadata'",
                              (MAX_STORED + 1,)).fetchone()
        if row is None:
            raise Fault("The pack has no metadata.")
        kind, value = row
        if kind != b"blob" or value[:1] != b"{":
            raise Fault("The metadata must be a BLOB with plain JSON, never packed.")
        try:
            found = decode(value)
        except Fault as fault:
            raise Fault(f"The metadata {fault}.") from None
        if found.get("schema") != SCHEMA:
            raise Fault(f"This is not a dictionary pack: its schema must be {quote(SCHEMA)}.")
        version = found.get("schemaVersion")
        if type(version) is int and version > VERSION:
            raise Fault(f"The pack uses version {version} of the format, and this program knows only {VERSION}.")
        self.metadata = found
        self.fault(*fields(found, METADATA, tuple(name for name in METADATA if name != "leadingWords"), "The metadata"))
        if is_object(found.get("words")):
            self.fault(*fields(found["words"], WORDS, tuple(WORDS), "The field \"words\" of the metadata"))
        if found.get("language") is not None and found.get("language") == found.get("meaningLanguage"):
            self.fault("The metadata names one language for the words and for their meanings; a pack needs two.")
        for at, source in enumerate(objects(found, "sources"), 1):
            self.fault(*fields(source, SOURCE, ("id", "name", "license", "attribution"), f"Source {at}"))
            name = source.get("id")
            if isinstance(name, str):
                if name in self.sources:
                    self.fault(f"Two sources have the id {quote(name)}.")
                self.sources.add(name)

    def check_entries(self) -> None:
        query = """SELECT typeof(key), length(CAST(key AS BLOB)), substr(CAST(key AS BLOB), 1, ?),
                   typeof(value), substr(value, 1, ?) FROM resource_entries"""
        for at, (key_kind, length, key, kind, value) in enumerate(self.db.execute(query, (MAX_KEY, MAX_STORED + 1))):
            if at == MAX_ENTRIES:
                raise Fault(f"The pack has more than {MAX_ENTRIES} entries.")
            self.counts["items"] += bytes(key).startswith(b"item/") if key_kind == b"text" else 0
            if key_kind != b"text" or not 0 < length <= MAX_KEY:
                self.fault(f"The key {quote(key)} must be a text of 1 to {MAX_KEY} bytes.")
                continue
            try:
                name = key.decode("utf-8")
            except UnicodeDecodeError:
                self.fault(f"The key {quote(key)} is not UTF-8.")
                continue
            if name == "metadata":
                continue
            if kind != b"blob":
                self.fault(f"The value of {quote(name)} is stored as {kind.decode()}, but must be a BLOB.")
                continue
            self.entry(name, value)

    def entry(self, key: str, value: bytes) -> None:
        kind, _, name = key.partition("/")
        checks = {"item": self.item, "form": self.form, "older": self.older}
        if key != "texts" and (kind not in checks or not name):
            self.fault(f"The key {quote(key)} is not one that a pack can have.")
            return
        try:
            found = decode(value)
        except Fault as fault:
            self.fault(f"The value of {quote(key)} {fault}.")
            return
        if key == "texts":
            self.texts(found)
        else:
            checks[kind](name, found)

    def texts(self, found) -> None:
        if not is_object(found) or not found:
            self.fault("The value of \"texts\" must be an object with at least one text.")
            return
        for name, value in found.items():
            if not TEXT_ID.fullmatch(name):
                self.fault(f"The text {quote(name)} must have a name such as rule.dative.use.")
            if not is_text(value, 1200):
                self.fault(f"The text {quote(name)} must have 1 to 1200 bytes.")
        self.counts["texts"] = len(found)

    def form(self, form: str, found) -> None:
        where = f"The key {quote('form/' + form)}"
        if not is_text(form, MAX_KEY) or form != form.lower():
            self.fault(f"{where} must be in small letters, composed (NFC) and without blanks around it.")
        if not listing(is_item, 16)(found):
            self.fault(f"{where} must have a list of 1 to 16 different item names.")
            return
        self.found_by_form.update(found)

    def older(self, name: str, found) -> None:
        if not is_item(name) or not listing(is_item, 1)(found):
            self.fault(f"The key {quote('older/' + name)} must be the older name of an own word, with a list of one item name.")
            return
        self.leads[name] = found

    def item(self, name: str, found) -> None:
        where = quote(name)
        if not is_item(name):
            self.fault(f"{where} is not the name of an item; a name looks like de:word/Tisch/noun/der.")
            return
        if not is_object(found):
            self.fault(f"The value of {where} must be an object.")
            return
        self.fault(*fields(found, RECORD, ("meanings",), where))
        own = name.startswith("pack:")
        if own:
            self.own_word(name, found, where)
        elif "word" in found or "was" in found:
            self.fault(f"{where} is a word of the language package, so only that package can describe or rename it "
                       "(fields \"word\" and \"was\").")
        for friend in objects(found, "falseFriends"):
            self.counts["falseFriends"] += 1
            self.fault(*fields(friend, FALSE_FRIEND, tuple(FALSE_FRIEND), f"A false friend of {where}"))
        self.meanings(name, objects(found, "meanings"), where)
        meanings = objects(found, "meanings")
        older = sum(len(strings(one, "was")) + len(strings(one, "splitFrom")) for one in meanings)
        names = (1 + len(strings(found, "was"))) * (len(meanings) + older)
        if names > MAX_NAMES:
            self.fault(f"{where} has too many older names: its {len(meanings)} meanings with their {older} older names, times the "
                       f"word with its older names, are {names} names; {MAX_NAMES} are allowed.")

    def own_word(self, name: str, found: dict, where: str) -> None:
        self.own.add(name)
        if not name.startswith(f"pack:{self.metadata.get('id')}/"):
            self.fault(f"{where} is a word of another pack; an own word is named pack:<id of this pack>/<word>.")
        elif name.count("/") > 1:
            self.fault(f"{where} has the sign / in its word, where it must be written %2F.")
        word = found.get("word")
        if word is None:
            self.fault(f"{where} is the pack's own word and has no description (field \"word\").")
        elif is_object(word):
            self.fault(*fields(word, OWN_WORD, ("title",), f"The field \"word\" of {where}"))
            for fact in objects(word, "facts"):
                self.fault(*fields(fact, FACT, tuple(FACT), f"A fact of {where}"))
        for old in strings(found, "was"):
            if old == name:
                self.fault(f"{where} gives its own name as an older one.")
            else:
                self.renamed.setdefault(old, []).append(name)

    def meanings(self, item: str, meanings: list[dict], item_text: str) -> None:
        names, anchors, older, split = Counter(), Counter(), Counter(), set()
        for at, meaning in enumerate(meanings, 1):
            where = f"Meaning {at} of {item_text}"
            self.counts["meanings"] += 1
            self.fault(*fields(meaning, MEANING, ("texts", "source"), where))
            if "anchor" not in meaning and "name" not in meaning:
                self.fault(f"{where} must have a name or an anchor.")
            if isinstance(anchor := meaning.get("anchor"), str):
                anchors[anchor] += 1
                self.counts["anchored"] += 1
                self.anchors.setdefault(item, []).append(anchor)
            if name := name_of(meaning):
                names[name] += 1
            written = objects(meaning, "texts")
            for one in written:
                self.fault(*fields(one, WRITTEN, ("text",), f"A text of meaning {at} of {item_text}"))
                if ";" in outside(str(one.get("text"))) and (item, one["text"]) not in self.reviewed:
                    self.fault(f"{where} has the text {quote(one['text'])} with a semicolon. Write two texts, or an explanation as a note; "
                               "if it is one text, put it on the list of --reviewed.")
            for one in objects(meaning, "examples"):
                example = f"An example of meaning {at} of {item_text}"
                self.fault(*fields(one, EXAMPLE, ("text", "word"), example))
                if isinstance(one.get("text"), str) and isinstance(one.get("word"), list) and not are_places(one["word"], one["text"]):
                    self.fault(f"{example} must say where the word stands in it as [[from, to], ...], in bytes of UTF-8.")
            shown = [json.dumps(one, sort_keys=True) for one in written]
            if len(set(shown)) != len(shown):
                self.fault(f"{where} has the same text twice.")
            source = meaning.get("source")
            if isinstance(source, str) and source not in self.sources:
                self.fault(f"{where} names the source {quote(source)}, which the metadata does not have.")
            was = strings(meaning, "was")
            if name in was:
                self.fault(f"{where} gives its own name {quote(name)} as an older one.")
            older.update(one for one in was if one != name)
            split.update(strings(meaning, "splitFrom"))
        for name, count in names.items():
            if count > 1:
                self.fault(f"{item_text} has {count} meanings with the name {quote(name)}.")
        for anchor, count in anchors.items():
            if count > 1 and names[anchor] < 2:
                self.fault(f"{item_text} has {count} meanings with the anchor {quote(anchor)}.")
        for name, count in older.items():
            if name in split:
                self.fault(f"{item_text} has the older name {quote(name)} in \"was\" and in \"splitFrom\"; if a meaning was "
                           "divided, its parts name it only in \"splitFrom\".")
            elif count > 1 or name in names:
                self.fault(f"{item_text} gives the older name {quote(name)} to more than one meaning; if a meaning was "
                           "divided, its parts name it in \"splitFrom\".")


class Words:
    """The names a language package gives, read from its own file."""

    def __init__(self, path: Path):
        self.db = open_table(path, MAX_WORDS_FILE, "word list")
        found = self.value("metadata")
        if not is_object(found):
            raise Fault("The word list has no metadata.")
        said = found.get("itemKeys")
        self.has_anchors = is_object(said)
        if not is_object(said) or not all(isinstance(v, str) for v in said.values()):
            raise Fault("The word list does not say where its items are (field \"itemKeys\").")
        self.places: dict[str, str] = said
        # Where each meaning has a name of its own, for a word list without a field "anchors".
        self.named: dict[str, str] = lists if is_object(lists := found.get("anchorsIn")) else {}
        self.release = found.get("release")
        self.package = found.get("package")

    def value(self, key: str):
        row = self.db.execute("SELECT substr(value, 1, ?) FROM resource_entries WHERE key=?",
                              (MAX_STORED + 1, key)).fetchone()
        if row is None or not isinstance(row[0], bytes):
            return None
        try:
            return decode(row[0], MAX_WORDS_UNPACKED)
        except Fault as fault:
            raise Fault(f"The value of {quote(key)} in the word list {fault}.") from None

    def anchors(self, item: str, entry) -> list[str]:
        if not is_object(entry):
            return []
        field = next((field for prefix, field in self.named.items() if item.startswith(prefix)), None)
        if field is None:
            return strings(entry, "anchors")
        return [one["name"] for one in objects(entry, field) if isinstance(one.get("name"), str)]

    def place(self, item: str) -> str | None:
        prefix = next((prefix for prefix in self.places if item.startswith(prefix)), None)
        if prefix is None:
            return None
        rest = item[len(prefix):]
        for sign, code in (("/", "%2F"), (">", "%3E"), ("#", "%23"), ("%", "%25")):
            rest = rest.replace(code, sign)
        return self.places[prefix] + rest


def compare(pack: Pack, words: Words) -> list[str]:
    """What the pack and the word list have in common. A word that only the pack has is no fault."""
    made_for = pack.metadata["words"]["package"]
    if words.package is not None and made_for != words.package:
        pack.fault(f"The pack was made for the words of {quote(made_for)}, and this is the word list of {quote(words.package)}.")
        return []
    counts = Counter()
    missing = []
    for (key,) in pack.db.execute("SELECT key FROM resource_entries WHERE key >= 'item/' AND key < 'item0'"):
        item = key.decode("utf-8")[len("item/"):]
        if item.startswith("pack:"):
            continue
        place = words.place(item)
        if place is None:
            counts["kinds"] += 1
            continue
        entry = words.value(place)
        if entry is None:
            older = words.value("older/" + item)
            counts["older" if older else "missing"] += 1
            if not older and len(missing) < 5:
                missing.append(quote(item))
            continue
        counts["known"] += 1
        known = words.anchors(item, entry)
        for anchor in pack.anchors.get(item, []) if words.has_anchors else []:
            if anchor not in known:
                pack.fault(f"{quote(item)} has no anchor {quote(anchor)} in the word list.")
    lines = [f"Words that the word list has: {counts['known']}, and under an older name: {counts['older']}.",
             f"Words that it does not have, and that nobody will see: {counts['missing']}"
             + (f", such as {', '.join(missing)}." if missing else ".")]
    if counts["kinds"]:
        lines.append(f"Items of a kind that the word list cannot tell about: {counts['kinds']}.")
    if not words.has_anchors and pack.anchors:
        lines.append("The word list has no anchors, so the anchors of the pack were not checked.")
    release = pack.metadata["words"]["release"]
    if words.release is None:
        lines.append("The word list does not name its release.")
    elif release != words.release:
        lines.append(f"The pack was made for the release {quote(release)} of the words, and this is {quote(words.release)}.")
    return lines


def named(db: sqlite3.Connection) -> dict[str, dict[str, dict]]:
    """The meanings of every item by their name."""
    items = {}
    for key, value in db.execute("SELECT key, value FROM resource_entries WHERE key >= 'item/' AND key < 'item0'"):
        meanings = objects(decode(value), "meanings")
        items[key.decode("utf-8")[len("item/"):]] = {name_of(one): one for one in meanings}
    return items


def words_of(meaning: dict) -> set[str]:
    return {one["text"] for one in objects(meaning, "texts")}


def same_content(one: sqlite3.Connection, other: sqlite3.Connection) -> bool:
    """Whether two packs say the same, however their values are packed."""
    rows = [db.execute("SELECT key, value FROM resource_entries ORDER BY key") for db in (one, other)]
    return all(a is not None and b is not None and a[0] == b[0] and (a[1] == b[1] or decode(a[1]) == decode(b[1]))
               for a, b in zip_longest(*rows))


def compare_versions(pack: Pack, before: sqlite3.Connection) -> list[str]:
    """Whether the names still mean what they meant in the version before this one."""
    old = decode(before.execute("SELECT value FROM resource_entries WHERE key='metadata'").fetchone()[0])
    if old.get("id") != pack.metadata["id"]:
        pack.fault(f"The version before is another pack: {quote(old.get('id'))}, not {quote(pack.metadata['id'])}.")
        return []
    if old.get("version") == pack.metadata["version"] and not same_content(pack.db, before):
        pack.fault(f"The version before is also {quote(old['version'])}, but has other content; every file that is passed on needs a "
                   "version of its own.")
    counts, unlike, moved = Counter(), [], []
    now = named(pack.db)
    for item, olds in named(before).items():
        if item not in now:
            counts["items"] += 1
            continue
        news, where = now[item], quote(item)
        said = {name: words_of(one) for name, one in olds.items()}
        place = {one["anchor"]: name for name, one in olds.items() if "anchor" in one}
        claimed = {older for one in news.values() for older in [*strings(one, "was"), *strings(one, "splitFrom")]}
        for name, meaning in news.items():
            claims = [one for one in (name, *strings(meaning, "was")) if one in olds]
            anchor = meaning.get("anchor")
            for claim in claims:
                if olds[claim].get("anchor") != anchor:
                    moved.append(f"  {where} {quote(claim)}: {olds[claim].get('anchor', 'none')} -> {anchor or 'none'}")
            if not claims and anchor in place:
                moved.append(f"  {where} {anchor}: {quote(place[anchor])} -> {quote(name)}")
            words = words_of(meaning)
            others = [one for one in olds if one not in claims and words & said[one]]
            for claim in claims:
                if words & said[claim]:
                    continue
                if others:
                    pack.fault(f"{where}: the name {quote(claim)} now has the text of {quote(others[0])}; a name never moves "
                               "to another meaning.")
                elif len(unlike) < 5:
                    unlike.append(f"{where} {quote(claim)}")
                counts["unlike"] += not others
            if len(claims) > 1:
                pack.fault(f"{where}: {quote(name)} joins {len(claims)} meanings under \"was\"; a joined meaning names them "
                           "in \"splitFrom\".")
            for older in (one for one in strings(meaning, "was") if one in olds):
                half = next((one for one, new in news.items() if one != name and one not in olds and words_of(new) & said[older]
                             and older not in strings(new, "splitFrom")), None)
                if half:
                    pack.fault(f"{where}: {quote(name)} has the older name {quote(older)} in \"was\", and the new {quote(half)} has its text "
                               "too; if the meaning was divided, both parts name it in \"splitFrom\".")
            for older in set(strings(olds.get(name, {}), "was")) - set(strings(meaning, "was")):
                pack.fault(f"{where}: {quote(name)} no longer has its older name {quote(older)}.")
        for name, meaning in olds.items():
            for older in strings(meaning, "was"):
                if older in news and name != older:
                    pack.fault(f"{where}: {quote(older)} is an older name of {quote(name)} and cannot be given again.")
            if name in news or name in claimed:
                continue
            heir = next((one for one, new in news.items() if one not in olds and words_of(new) & said[name]), None)
            if heir:
                pack.fault(f"{where}: {quote(name)} is gone, and the new {quote(heir)} has its text; it needs "
                           f"{quote(name)} in \"was\" or \"splitFrom\".")
            else:
                counts["gone"] += 1
    lines = [f"Since the version before: {counts['items']} items and {counts['gone']} meanings are gone."]
    if counts["unlike"]:
        lines.append(f"Names whose texts are all new, to be read by a person: {counts['unlike']}, such as {', '.join(unlike)}.")
    if moved:
        lines += [f"Anchors that moved, each to be read by a person: {len(moved)}.", *moved]
    return lines


def summary(pack: Pack) -> list[str]:
    said, counts = pack.metadata, pack.counts
    return [f"Valid: {said['id']} {said['version']}, {said['language']} to {said['meaningLanguage']}, {said['license']}.",
            f"Items: {counts['items']}, of which own words: {len(pack.own)}. Meanings: {counts['meanings']}, of which "
            f"with an anchor: {counts['anchored']}. False friends: {counts['falseFriends']}. Texts: {counts['texts']}."]


def outside(text: str) -> str:
    """A text without what stands in brackets: a remark may name several things and is still one remark."""
    while (without := re.sub(r"\([^()]*\)|\[[^\[\]]*\]", "", text)) != text:
        text = without
    return text


def texts_of(reviewed: Path | None) -> frozenset[tuple[str, str]]:
    """Texts that somebody has read and that are one text although they have a semicolon: an item, a tab and the text on each line."""
    lines = reviewed.read_text(encoding="utf-8").splitlines() if reviewed else []
    return frozenset((item, said) for item, tab, said in (line.partition("\t") for line in lines) if tab)


def run(path: Path, words: Path | None, before: Path | None = None, reviewed: Path | None = None) -> tuple[list[str], bool]:
    """The lines to print, and whether the pack is valid."""
    pack = None
    try:
        pack = Pack(open_table(path, MAX_FILE, "pack"), texts_of(reviewed))
        broken = pack.db.execute("PRAGMA integrity_check(1)").fetchone()
        if broken != (b"ok",):
            raise Fault("The pack is damaged: SQLite cannot read all of it.")
        pack.check()
        lines = compare(pack, Words(words)) if words and not pack.faults else []
        if before and not pack.faults:
            lines += compare_versions(pack, open_table(before, MAX_FILE, "version before"))
    except Fault as fault:
        return [*(pack.faults if pack else []), str(fault)], False
    except (sqlite3.Error, UnicodeDecodeError):
        # The second one comes when SQLite repeats a broken name from the file in its message.
        return [*(pack.faults if pack else []), "The file is damaged, or takes too long to read."], False
    if pack.faults:
        return [*pack.faults, *([f"There are {pack.hidden} more faults."] if pack.hidden else [])], False
    if words is None:
        lines.insert(0, "The names of the words were not compared. With --words <word file> you see which ones nobody will find.")
    return summary(pack) + lines, True


def main() -> int:
    parser = argparse.ArgumentParser(description="Checks a dictionary pack against FORMAT.md.")
    parser.add_argument("pack", type=Path)
    parser.add_argument("--words", type=Path, help="the lexicon.sqlite of the language package")
    parser.add_argument("--before", type=Path, help="the version of this pack that learners have now")
    parser.add_argument("--reviewed", type=Path, help="texts with a semicolon that are one text all the same: an item, a tab and the text on each line")
    asked = parser.parse_args()
    lines, valid = run(asked.pack, asked.words, asked.before, asked.reviewed)
    print("\n".join(lines))
    return 0 if valid else 1


if __name__ == "__main__":
    sys.exit(main())
