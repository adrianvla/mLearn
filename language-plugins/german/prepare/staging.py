"""Both extracts streamed into a temporary SQLite file, so that no extract is ever held in memory."""
import gzip
import hashlib
import json
import sqlite3

import dewiktionary
import enwiktionary

SCHEMA = """
CREATE TABLE rec(src TEXT, seq INTEGER, lemma TEXT, cls TEXT, data TEXT, PRIMARY KEY(src, seq));
CREATE TABLE sform(src TEXT, seq INTEGER, spelling TEXT, code TEXT, odd INTEGER);
CREATE TABLE formof(spelling TEXT, lemma TEXT, cls TEXT, code TEXT, src TEXT, odd INTEGER);
CREATE TABLE alt(spelling TEXT, target TEXT, kind TEXT, regions TEXT, src TEXT);
CREATE TABLE contraction(word TEXT, parts TEXT, src TEXT);
CREATE TABLE expr(name TEXT, glosses TEXT, listed INTEGER);
CREATE TABLE phrase(name TEXT, meant TEXT);
CREATE TABLE proper(name TEXT);
CREATE TABLE lead(name TEXT, target TEXT);
CREATE TABLE name(name TEXT, kind TEXT, article TEXT, translations INTEGER, forms TEXT);
"""
MAX_LINE = 64 * 1024 * 1024


def open_store(path) -> sqlite3.Connection:
    db = sqlite3.connect(path)
    db.execute("PRAGMA journal_mode=OFF")
    db.execute("PRAGMA synchronous=OFF")
    db.execute("PRAGMA cache_size=-65536")
    db.executescript(SCHEMA)
    return db


def store(db: sqlite3.Connection, src: str, seq: int, records: list[tuple]) -> None:
    for record in records:
        kind = record[0]
        if kind == "entry":
            entry = record[1]
            forms, odd = entry.pop("forms"), set(entry.pop("odd", ()))
            db.execute("INSERT INTO rec VALUES(?,?,?,?,?)",
                       (src, seq, entry["lemma"], entry["class"], json.dumps(entry, ensure_ascii=False, sort_keys=True)))
            db.executemany("INSERT INTO sform VALUES(?,?,?,?,?)", [(src, seq, w, c, (w, c) in odd) for w, c in dict.fromkeys(forms)])
        elif kind in ("formof", "oldform"):
            db.execute("INSERT INTO formof VALUES(?,?,?,?,?,?)", (*record[1:], src, kind == "oldform"))
        elif kind == "alt":
            db.execute("INSERT INTO alt VALUES(?,?,?,?,?)", (record[1], record[2], record[3], json.dumps(record[4]), src))
        elif kind == "contraction":
            db.execute("INSERT INTO contraction VALUES(?,?,?)", (record[1], json.dumps(record[2], ensure_ascii=False), src))
        elif kind == "expression":
            db.execute("INSERT INTO expr VALUES(?,?,?)", (record[1]["name"], json.dumps(record[1]["glosses"], ensure_ascii=False),
                                                         record[1].get("listed", False)))
        elif kind == "proper":
            db.execute("INSERT INTO proper VALUES(?)", (record[1],))
        elif kind == "name":
            db.execute("INSERT INTO name VALUES(?,?,?,?,?)", (*record[1:5], json.dumps(record[5], ensure_ascii=False)))
        elif kind == "lead":
            db.execute("INSERT INTO lead VALUES(?,?)", record[1:])
        elif kind == "phrase":
            db.execute("INSERT INTO phrase VALUES(?,?)", (record[1], json.dumps(record[2], ensure_ascii=False)))


def load(db: sqlite3.Connection, path, src: str, parse, progress=print) -> dict:
    """Returns the identity of the extract as `acquire` pins it: its lines and their sha256."""
    rows = 0
    digest = hashlib.sha256()
    with gzip.open(path, "rb") as stream:
        while line := stream.readline(MAX_LINE + 1):
            if len(line) > MAX_LINE:
                raise ValueError(f"{path}: a line is longer than {MAX_LINE} bytes")
            digest.update(line)
            rows += 1
            store(db, src, rows, parse(json.loads(line)))
            if rows % 200_000 == 0:
                db.commit()
                progress(f"{src}: {rows} rows")
    db.commit()
    return {"lines": rows, "sha256": digest.hexdigest()}


def index(db: sqlite3.Connection) -> None:
    db.executescript("""
        CREATE INDEX rec_lemma ON rec(lemma, cls);
        CREATE INDEX sform_owner ON sform(src, seq);
        CREATE INDEX formof_target ON formof(lemma, cls);
    """)


def stage(db: sqlite3.Connection, german, english, progress=print) -> dict:
    counts = {"de": load(db, german, "de", dewiktionary.parse, progress),
              "en": load(db, english, "en", enwiktionary.parse, progress)}
    index(db)
    return counts
