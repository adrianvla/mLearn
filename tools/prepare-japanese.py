"""Pinned JMdict English / Sudachi resources; offline by default, no learner data.

The XML is iterated, not loaded as a tree. Candidate accumulation stays in SQLite;
the largest retained record is one entry. JMdict keeps ent_seq identities;
character facts have separate UCS resource keys, never word-derived knowledge.
"""
from pathlib import Path
from contextlib import closing
import gzip
import hashlib
import json
import os
import shutil
import sqlite3
import sys
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
import zlib
from japanese_alike import PER_MILLION, Word, alike
from japanese_characters import prepare_characters
from japanese_frequency import Entries, read_counts, verified
from dictionary_pack import DictionaryPack
from japanese_meanings import MeaningNames, take_out

ROOT = Path(__file__).resolve().parent.parent
PIN_PATH = ROOT / "language-plugins/japanese/data-pin.json"
PIN = json.loads(PIN_PATH.read_text())
PACKAGE = "org.mlearn.japanese"
# Another one only if the names of words or meanings change.
RELEASE = "1"
NAMES_PATH = ROOT / "language-plugins/japanese/names/meanings.tsv.xz"
ARCHIVE_PIN = json.loads((ROOT / "language-plugins/japanese/archive-pin.json").read_text())
ENRICHMENT_PIN_PATH = ROOT / "language-plugins/japanese/enrichment-pin.json"
ENRICHMENT_PIN = json.loads(ENRICHMENT_PIN_PATH.read_text())
CACHE = Path(os.environ.get("MLEARN_LANGUAGE_SOURCE_CACHE", ROOT / ".mlearn/package-sources"))
DESTINATION = Path(os.environ.get("MLEARN_JAPANESE_OUTPUT", ROOT / "target/japanese"))
MAX_VALUE = 65536
MAX_CANDIDATES = 128
# What JMdict counts as a common word, the mark (P) of its other formats.
COMMON = {"news1", "ichi1", "spec1", "spec2", "gai1"}
KANA_ONLY = "word usually written using kana alone"
# Special and phonetic readings such as 今日 also carry a label, and are common.
RARE = ("rarely used", "search-only", "out-dated", "irregular")


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def encoded(value) -> bytes:
    data = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()
    if len(data) > MAX_VALUE:
        raise RuntimeError("Lexical record exceeds the host's 64 KiB value contract")
    return data


# Unpacking a short record costs the package more than reading it, and packing the shortest saves
# nothing. Longer ones stay packed, because the host takes no file over 128 MiB. With this limit
# the dictionary has 4 MB to grow.
PLAIN = 304


def stored(value) -> bytes:
    data = encoded(value)
    if len(data) > PLAIN:
        data = zlib.compress(data, 9)
    if len(data) > MAX_VALUE:
        raise RuntimeError("Compressed lexical record exceeds the resource value limit")
    return data


def opened(data):
    # Packed data starts with 0x78, the letter x, and no JSON value does.
    return json.loads(zlib.decompress(data) if data[:1] == b"x" else data)


# Which classes of the text analyzer an entry can be, by its parts of speech in JMdict.
CLASSES = {
    "名詞": lambda p: "noun" in p or "numeric" in p or "counter" in p,
    "代名詞": lambda p: "pronoun" in p,
    "動詞": lambda p: "verb" in p and "auxiliary" not in p,
    # JMdict's taru and na categories also contain "adjective", but are not
    # Sudachi keiyoushi. Keep auxiliary adjectives without admitting them.
    "形容詞": lambda p: p.startswith("adjective (keiyoushi)") or p == "auxiliary adjective",
    "形状詞": lambda p: "na-adjective" in p or "adjectival nouns" in p,
    "副詞": lambda p: "adverb" in p,
    # Not every phrase with the word: 喪 is one of the "nouns which may take the genitive case particle 'no'".
    "助詞": lambda p: p == "particle",
    "助動詞": lambda p: "auxiliary" in p,
    # JMdict files some adnominals (同じ) as nouns acting prenominally.
    "連体詞": lambda p: "pre-noun adjectival" in p or "acting prenominally" in p,
    "接続詞": lambda p: "conjunction" in p,
    "感動詞": lambda p: "interjection" in p,
    "接頭辞": lambda p: "prefix" in p,
    "接尾辞": lambda p: "suffix" in p or "counter" in p,
}


def classes(senses: list[list[str]]) -> list[str]:
    pos = [p for sense in senses for p in sense]
    found = [name for name, matches in CLASSES.items() if any(matches(p) for p in pos)]
    # One meaning that is both is a particle that joins, such as て in 食べて.
    if any({"particle", "conjunction"} <= set(sense) for sense in senses):
        found.append("接続助詞")
    return found


def hiragana(text: str) -> str:
    return "".join(chr(ord(c) - 0x60) if "\u30a1" <= c <= "\u30f6" else c for c in text)


def reading_key(written: str, reading: str) -> str:
    reading = hiragana(reading)
    # Length-prefix the original UTF-8 form: no join ambiguity, hash collisions
    # or 64-byte hexadecimal overhead on each of 124,000 supplemental records.
    key = f"linguistic/{len(written.encode())}:{written}{reading}"
    if len(key.encode()) > 256:
        raise RuntimeError("Linguistic lookup key exceeds the host resource bound")
    return key


def enrichment_source():
    pin = ENRICHMENT_PIN["artifact"]
    path = ROOT / "language-plugins/japanese/assets" / pin["path"]
    if path.stat().st_size != pin["byteLength"] or digest(path) != pin["sha256"]:
        raise RuntimeError("Frozen Japanese enrichment source pin mismatch")
    with gzip.open(path, "rb") as stream:
        data = stream.read(16 * 1024 * 1024 + 1)
    if len(data) > 16 * 1024 * 1024:
        raise RuntimeError("Japanese enrichment source exceeds its expansion bound")
    value = json.loads(data)
    expected = {key: ENRICHMENT_PIN[key] for key in ("referenceRevision", "pitch", "levels")}
    if value["schemaVersion"] != 1 or value["sources"] != expected:
        raise RuntimeError("Incompatible Japanese enrichment source")
    return value


def prepare_enrichment(db, source) -> None:
    for written, reading, pitches in source["pitch"]:
        key = reading_key(written, reading)
        previous = db.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()
        value = opened(previous[0]) if previous else {"accent": [], "jlpt": []}
        # Kana normalization can join source rows. Merge every distinct variant;
        # replacing a stored row must never overwrite a pronunciation alternative.
        converted = []
        for pitch in pitches:
            if set(pitch) != {"position", "tags"}:
                raise RuntimeError("Unsupported imported pitch fields; update the explicit conversion")
            converted.append({"drop": pitch["position"], "pos": pitch["tags"]})
        variants = {json.dumps(accent, sort_keys=True): accent for accent in value["accent"] + converted}
        value["accent"] = [variants[identity] for identity in sorted(variants)]
        db.execute("INSERT OR REPLACE INTO resource_entries VALUES (?,?)", (key, stored(value)))
    for written, reading, level in source["levels"]:
        key = reading_key(written, reading)
        previous = db.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()
        value = opened(previous[0]) if previous else {"accent": [], "jlpt": []}
        value["jlpt"] = sorted(set(value["jlpt"] + [level]))
        db.execute("INSERT OR REPLACE INTO resource_entries VALUES (?,?)", (key, stored(value)))


def prepare_alike(db) -> None:
    """Only words that are met often enough, or that a course teaches, are compared."""
    words, often = {}, {}
    for key, value in db.execute("SELECT key,value FROM resource_entries WHERE key LIKE 'entry/%'"):
        record = opened(value)
        times = record.get("perMillion", 0)
        taught = times >= PER_MILLION or any(
            (found := db.execute("SELECT value FROM resource_entries WHERE key=?",
                                 (reading_key(pair["written"], pair["reading"]),)).fetchone()) and opened(found[0])["jlpt"]
            for pair in record["variants"] if pair["written"] not in record.get("rare", []))
        if taught:
            sequence = key.removeprefix("entry/")
            words[sequence], often[sequence] = Word(record), times
    parts = {}
    for (value,) in db.execute("SELECT value FROM resource_entries WHERE key LIKE 'character/%'"):
        record = opened(value)
        parts[record["literal"]] = set(record["components"] or [])
    db.executemany("INSERT INTO resource_entries VALUES(?,?)",
                   [("alike/" + sequence, stored(found)) for sequence, found in alike(words, often, parts).items()])


def pack_metadata(language: str, name: str, own_name: str) -> dict:
    def source(one: str, called: str) -> dict:
        pin = PIN[one]
        return {"id": one.removesuffix("2"), "name": called, "license": pin["license"], "attribution": f"{called}, {pin['copyright']}. {pin['licenseUrl']}",
                "url": pin["url"], "sha256": pin["sha256"]}
    sources = [source("jmdict", "JMdict"), source("kanjidic2", "KANJIDIC2")]
    return {"id": f"org.mlearn.ja-{language}", "version": f"1.0+{PIN['jmdict']['timestamp'][:10].replace('-', '')}", "name": name,
            "language": "ja", "meaningLanguage": language, "meaningLanguageName": own_name, "words": {"package": PACKAGE, "release": RELEASE},
            "license": "CC-BY-SA-4.0", "attribution": " ".join(one["attribution"] for one in sources) + " Put into this form by mLearn.",
            "sources": sources}


def prepare_index(
    source: Path,
    destination: Path,
    enrichment=None,
    *,
    names: MeaningNames,
    english: Path,
    character_archives: tuple[Path, Path],
    newspaper: tuple[list[str], list[str]],
) -> None:
    supplemented = {
        reading_key(written, reading)
        for source_rows in ((enrichment or {}).get("pitch", []), (enrichment or {}).get("levels", []))
        for written, reading, _ in source_rows
    }
    temporary = destination.with_suffix(".part")
    temporary.unlink(missing_ok=True)
    with closing(sqlite3.connect(temporary)) as db:
        # 4 KiB pages put the complete character/word resource above the existing
        # 128 MiB artifact limit. Measured 64 KiB pages preserve every key/BLOB
        # while fitting that contract; the host still bounds its cache in KiB.
        db.execute("PRAGMA page_size=65536")
        db.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY,value BLOB NOT NULL) WITHOUT ROWID")
        characters = prepare_characters(
            db,
            dictionary=character_archives[0], dictionary_pin=PIN["kanjidic2"],
            components=character_archives[1], components_pin=PIN["kradfile"],
            encode=stored, names=names,
        )
        db.execute("CREATE TABLE candidates(form TEXT NOT NULL, target TEXT NOT NULL, value BLOB NOT NULL)")
        entries = 0
        known = Entries()
        # A pinned, bounded gzip member; ElementTree handles only its internal DTD
        # entities and never resolves external resources. The source hash is checked
        # before parsing, so arbitrary XML is not a preparation input.
        with (gzip.open(source, "rb") if source.suffix == ".gz" else source.open("rb")) as xml:
            context = ET.iterparse(xml, events=("start", "end"))
            _, root = next(context)
            for event, entry in context:
                if event != "end" or entry.tag != "entry":
                    continue
                seq = entry.findtext("ent_seq")
                if not seq or not seq.isdecimal():
                    raise RuntimeError("JMdict entry has no stable ent_seq")
                target = "jmdict:" + seq
                forms = [k.findtext("keb") for k in entry.findall("k_ele")]
                readings = []
                for r in entry.findall("r_ele"):
                    reading = r.findtext("reb")
                    restricted = [v.text for v in r.findall("re_restr")]
                    readings.append((reading, restricted, r.find("re_nokanji") is not None))
                # Rare, outdated, irregular and search-only forms are found, but never taught first.
                rare = [e.findtext(tag) for path, tag, mark in (
                    ("k_ele", "keb", "ke_inf"), ("r_ele", "reb", "re_inf"))
                    for e in entry.findall(path)
                    if any(reason in i.text for i in e.findall(mark) for reason in RARE)]
                senses = []
                inherited_pos = []
                for sense in entry.findall("sense"):
                    pos = [p.text for p in sense.findall("pos")]
                    if pos:
                        inherited_pos = pos
                    glosses = [g.text for g in sense.findall("gloss") if g.get("{http://www.w3.org/XML/1998/namespace}lang", "eng") == "eng"]
                    if not glosses:
                        continue
                    usage = [m.text for m in sense.findall("misc")]
                    record = {
                        "pos": inherited_pos,
                        "forms": [v.text for v in sense.findall("stagk")],
                        "readings": [v.text for v in sense.findall("stagr")],
                        "glosses": glosses,
                        "kana": KANA_ONLY in usage,
                        "usage": [text for text in usage if text != KANA_ONLY],
                        "notes": [n.text for n in sense.findall("s_inf")],
                        "origin": [[s.get("{http://www.w3.org/XML/1998/namespace}lang", "eng"), s.text or ""]
                                   for s in sense.findall("lsource")],
                    }
                    # What JMdict does not say is left out, so the resource stays inside its limit.
                    senses.append({key: value for key, value in record.items()
                                   if value or key in ("pos", "glosses")})
                if not senses:
                    entry.clear()
                    root.clear()
                    continue
                given = names.name(target, [(tuple(sense["pos"]), tuple(sense["glosses"])) for sense in senses])
                for sense, name in zip(senses, given):
                    sense["name"] = name
                headword = forms[0] if forms else readings[0][0]
                record = {
                    "targetId": target,
                    "headword": headword,
                    "senses": senses,
                }
                if rare:
                    record["rare"] = rare
                if any(mark.text in COMMON for path in ("k_ele/ke_pri", "r_ele/re_pri") for mark in entry.findall(path)):
                    record["common"] = True
                known.add(seq, entry, senses, rare)
                limits = [sense.get("forms", []) + sense.get("readings", []) for sense in senses]
                full_definition = "\n".join(
                    ("[" + ", ".join(only) + "] " if only else "") + "; ".join(sense["glosses"])
                    for sense, only in zip(senses, limits)
                )
                if len(full_definition.encode()) > 32768:
                    raise RuntimeError("JMdict definition exceeds Inspector contract")
                # Each match retains form/reading/sense restrictions. A reading-only
                # lookup must not expose senses requiring a different written form.
                matches = {}
                for reading, restricted, no_kanji in readings:
                    written = [] if no_kanji else (restricted or forms)
                    for form in [reading] + written:
                        applicable = [
                            sense for sense in senses
                            if ("readings" not in sense or reading in sense["readings"])
                            and ("forms" not in sense or form in sense["forms"])
                        ]
                        if not applicable:
                            continue
                        value = {"id": target, "reading": reading,
                                 "classes": classes([s["pos"] for s in applicable])}
                        matches[(form, reading)] = value
                spelled = {}
                for form, reading in matches:
                    spelled.setdefault(hiragana(reading), set()).add(form)
                for (form, reading), value in matches.items():
                    # A text can use a spelling without a pitch or level of its own. Opening the
                    # whole entry of every word it could be does not fit in one call.
                    others = sorted(other for other in spelled[hiragana(reading)] - {form}
                                    if reading_key(other, reading) in supplemented)
                    if others and reading_key(form, reading) not in supplemented:
                        value["others"] = others
                    if len(("form/" + form).encode()) > 256:
                        raise RuntimeError("JMdict lookup key exceeds ABI limit")
                    db.execute("INSERT INTO candidates VALUES(?,?,?)", (form, target, encoded(value)))
                # Keep valid written-form/reading pairs, not a joined display string
                # used as an enrichment join key. Restrictions remain authoritative.
                record["variants"] = [{"written": form, "reading": reading} for form, reading in sorted(matches)]
                db.execute("INSERT INTO resource_entries VALUES (?,?)", ("entry/" + seq, stored(record)))
                entries += 1
                entry.clear()
                root.clear()
        for seq, times in known.per_million(*read_counts(*newspaper)).items():
            key = ("entry/" + seq,)
            record = opened(db.execute("SELECT value FROM resource_entries WHERE key=?", key).fetchone()[0])
            db.execute("UPDATE resource_entries SET value=? WHERE key=?", (stored(record | {"perMillion": times}), *key))
        db.execute("CREATE INDEX candidate_form ON candidates(form,target)")
        current = None
        values = []
        form_count = 0
        for form, value in db.execute("SELECT form,value FROM candidates ORDER BY form,target,value"):
            if current is not None and form != current:
                if len(values) > MAX_CANDIDATES:
                    raise RuntimeError(f"Ambiguity exceeds declared bound for {current}")
                db.execute("INSERT INTO resource_entries VALUES(?,?)", ("form/" + current, stored(values)))
                form_count += 1
                values = []
            current = form
            values.append(json.loads(value))
        if current is not None:
            if len(values) > MAX_CANDIDATES:
                raise RuntimeError(f"Ambiguity exceeds declared bound for {current}")
            db.execute("INSERT INTO resource_entries VALUES(?,?)", ("form/" + current, stored(values)))
            form_count += 1
        db.execute("DROP TABLE candidates")
        if enrichment is not None:
            prepare_enrichment(db, enrichment)
        prepare_alike(db)
        pack = DictionaryPack(english, pack_metadata("en", "Japanese – English", "English"))
        take_out(db, pack, opened, stored)
        pack.close()
        db.execute("INSERT INTO resource_entries VALUES(?,?)", ("metadata", encoded({
            "schema": "org.mlearn.japanese.lexicon", "schemaVersion": 6, "valueCodec": "json-or-zlib-v1",
            # For those who make a pack: whose words these are, and where the names of their meanings stand.
            "package": PACKAGE, "release": RELEASE,
            "itemKeys": {"jmdict:": "entry/", "kanjidic:": "character/"}, "anchorsIn": {"jmdict:": "senses", "kanjidic:": "groups"},
            "linguisticSchema": {"id": "org.mlearn.japanese.linguistic", "version": 1},
            "provenance": {
                "jmdict": PIN["jmdict"], "importArtifact": ENRICHMENT_PIN["artifact"],
                "kanjidic2": PIN["kanjidic2"], "kradfile": PIN["kradfile"], "newspaper": PIN["newspaper"],
                "sources": {key: ENRICHMENT_PIN[key] for key in ("referenceRevision", "pitch", "levels")},
            },
            "entries": entries, "forms": form_count,
            "characterSchema": {
                "id": "org.mlearn.japanese.characters", "version": 1,
                "characters": characters.characters,
                "componentCharacters": characters.component_records,
                "componentSourceRecords": characters.component_source_records,
            },
        })))
        db.commit()
        db.execute("VACUUM")
    temporary.replace(destination)
    print(f"JMdict: entries={entries} forms={form_count} bytes={destination.stat().st_size}")


def main() -> None:
    CACHE.mkdir(parents=True, exist_ok=True)
    DESTINATION.mkdir(parents=True, exist_ok=True)
    pin = PIN["jmdict"]
    archive = CACHE / f"JMdict_e-{pin['sha256']}.gz"
    canonical = CACHE / f"JMdict_e-{ARCHIVE_PIN['expandedSha256']}.xml"
    if not archive.exists() and canonical.exists():
        archive = canonical
    supplied = os.environ.get("MLEARN_JMDICT_SOURCE")
    if not archive.exists():
        temporary = archive.with_suffix(".part")
        if supplied:
            shutil.copyfile(supplied, temporary)
        elif "--download" in sys.argv:
            with urllib.request.urlopen(pin["url"], timeout=60) as response, temporary.open("wb") as output:
                total = 0
                while chunk := response.read(65536):
                    total += len(chunk)
                    if total > pin["byteLength"]:
                        raise RuntimeError("Remote snapshot changed; update and review the explicit pin")
                    output.write(chunk)
        else:
            raise RuntimeError("Pinned JMdict source missing. Run npm run prepare:language-data or supply MLEARN_JMDICT_SOURCE; normal builds remain offline.")
        if digest(temporary) != pin["sha256"]:
            temporary.unlink()
            raise RuntimeError("JMdict pin mismatch; never silently use the moving latest snapshot")
        temporary.replace(archive)
    expected_size = pin["byteLength"] if archive.suffix == ".gz" else ARCHIVE_PIN["expandedByteLength"]
    expected_digest = pin["sha256"] if archive.suffix == ".gz" else ARCHIVE_PIN["expandedSha256"]
    if archive.stat().st_size != expected_size or digest(archive) != expected_digest:
        raise RuntimeError("Cached JMdict pin mismatch")
    lexical = DESTINATION / "lexicon-v1.sqlite"
    enrichment = enrichment_source()
    recipe = hashlib.sha256(
        Path(__file__).read_bytes() + Path(__file__).with_name("dictionary_pack.py").read_bytes() + Path(__file__).with_name("japanese_characters.py").read_bytes()
        + Path(__file__).with_name("japanese_frequency.py").read_bytes()
        + Path(__file__).with_name("japanese_meanings.py").read_bytes() + (NAMES_PATH.read_bytes() if NAMES_PATH.exists() else b"")
        + Path(__file__).with_name("japanese_alike.py").read_bytes() + Path(__file__).with_name("alike.py").read_bytes()
        + PIN_PATH.read_bytes() + ENRICHMENT_PIN_PATH.read_bytes()
    ).hexdigest()
    receipt = DESTINATION / "lexicon.recipe.json"
    saved = json.loads(receipt.read_text()) if receipt.exists() else {}
    english = DESTINATION / "packs/ja-en.sqlite"
    made = lambda: {path.name: digest(path) for path in (lexical, english) if path.exists()}
    if saved != {"recipe": recipe, "made": made()} or len(saved["made"]) != 2:
        assets = ROOT / "language-plugins/japanese/assets"
        names = MeaningNames(NAMES_PATH)
        prepare_index(archive, lexical, enrichment, names=names, english=english, character_archives=(
            assets / PIN["kanjidic2"]["artifactPath"], assets / PIN["kradfile"]["artifactPath"],
        ), newspaper=tuple(verified(CACHE / PIN["newspaper"][part]["file"], PIN["newspaper"][part]) for part in ("words", "types")))
        if not names.write(DESTINATION / "names" / NAMES_PATH.name):
            print("NOT FOR A RELEASE: meanings got names that language-plugins/japanese/names does not hold. Copy the list from "
                  f"{DESTINATION / 'names'} there to keep them.")
        receipt.write_text(json.dumps({"recipe": recipe, "made": made()}))
    sudachi = PIN["sudachi"]
    dictionary = DESTINATION / "system.dic"
    if not dictionary.exists() or digest(dictionary) != sudachi["sha256"]:
        wheel = CACHE / sudachi["wheel"]
        if digest(wheel) != sudachi["wheelSha256"]:
            raise RuntimeError("Sudachi wheel pin mismatch")
        temporary = dictionary.with_suffix(".part")
        with zipfile.ZipFile(wheel) as zipped, zipped.open(sudachi["member"]) as source, temporary.open("wb") as output:
            if zipped.getinfo(sudachi["member"]).file_size != sudachi["byteLength"]:
                raise RuntimeError("Sudachi dictionary length mismatch")
            shutil.copyfileobj(source, output, 65536)
        if digest(temporary) != sudachi["sha256"]:
            raise RuntimeError("Sudachi dictionary digest mismatch")
        temporary.replace(dictionary)
    print(f"Japanese resources READY {lexical} {dictionary}")


if __name__ == "__main__":
    main()
