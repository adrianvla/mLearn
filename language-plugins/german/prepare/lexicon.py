"""The build command: the pinned sources and the last list of names to the word file lexicon.sqlite, its report, the next
list of names, and rows.sqlite, which holds everything the dictionary packs are made from (`pack.py`).

Python randomises the order of sets in every run, so every order that reaches the file comes from a sort
or an ORDER BY."""
import hashlib
import json
import os
import sqlite3
import time
from collections import Counter, defaultdict
from pathlib import Path

import derive
import expressions
import merge
import proper
import report
import smallwords
import staging
import verbs
import weights
from fold import MAX_KEY, MAX_VALUE, encoded, escaped, fold, packed, without_apostrophes
from names import Names

ROOT = Path(__file__).resolve().parents[3]
PIN_PATH = Path(os.environ.get("MLEARN_GERMAN_PIN", ROOT / "language-plugins/german/data-pin.json"))
SOURCES = Path(os.environ.get("MLEARN_GERMAN_SOURCES", ROOT / ".mlearn/german-sources"))
OUTPUT = Path(os.environ.get("MLEARN_GERMAN_OUTPUT", ROOT / ".mlearn/german-output"))
NAMES = Path(os.environ.get("MLEARN_GERMAN_NAMES", ROOT / "language-plugins/german/names")) / "words.tsv.xz"
PACKAGE = "org.mlearn.german"
MAX_FILE = 120_000_000
GERMAN, ENGLISH = "dewiktionary-german.jsonl.gz", "enwiktionary-german.jsonl.gz"
SUBTITLES, TREEBANK = "subtitle-frequency.txt", "gsd-train.conllu"  # gsd-dev measures, so it must not teach
USED = (GERMAN, ENGLISH, SUBTITLES, TREEBANK)
CODE_ORDER = {code: i for i, code in enumerate(
    "ns gs ds as np gp dp ap inf izu pp ppr imp-s imp-p".split()
    + [f"{t}{m}{p}{n}{plus}" for t in "pt" for m in "ik" for n in "sp" for p in "123" for plus in ("", "+")])}
BASE_CODE = {"noun": "ns", "verb": "inf", "adjective": "pos-"}
INTERNAL = merge.INTERNAL + ("pluralOnly", "baseLemma", "seq")
REGION_OF_KIND = {"swiss": ["CH", "LI"]}
CLOSED_IDS = {entry["id"] for entry in smallwords.ENTRIES}
CLOSED_TABLES = {"pronoun", "determiner", "article"}
RELATED_CLASSES = {"adjective": ("determiner", "pronoun", "numeral", "adverb"),
                   "pronoun": ("determiner", "adjective"), "determiner": ("pronoun", "adjective", "article"),
                   "numeral": ("adjective", "determiner"), "adverb": ("adjective",)}


def log(message: str) -> None:
    print(f"{time.strftime('%H:%M:%S')} {message}", flush=True)


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check_sources(pin: dict) -> list[dict]:
    """Every used file is there and is the pinned one. A whole file is checked here; an extract of German
    lines is checked by its kept lines while it is staged (`check_extract`)."""
    out = []
    by_file = {source["file"]: source for source in pin["sources"]}
    for name in USED:
        source, path = by_file[name], SOURCES / name
        if not path.exists():
            raise SystemExit(f"{name} is missing; run: python3 -I tools/prepare-german.py acquire")
        if source["keep"] == "german-lines":
            expected = source.get("kept", {})
            if not expected.get("sha256"):
                raise SystemExit(f"{name} has no pinned identity; run: python3 -I tools/prepare-german.py acquire --pin")
            digest = expected["sha256"]
        else:
            digest = sha256(path)
            if source.get("sha256") != digest:
                raise SystemExit(f"{name} is not the pinned file: {digest} instead of {source.get('sha256')}")
        out.append({"file": name, "sha256": digest, "kept": source.get("kept"), "pinned": True,
                    "license": source["license"], "attribution": source["attribution"]})
    return out


def check_extract(sources: list[dict], name: str, found: dict) -> None:
    expected = next(s["kept"] for s in sources if s["file"] == name)
    if found != {"lines": expected["lines"], "sha256": expected["sha256"]}:
        raise SystemExit(f"{name} is not the pinned extract: {found} instead of {expected}")


def dumps(value) -> str:
    return json.dumps(value, ensure_ascii=False, sort_keys=True)


PRONOUN_CASES = {"nom": 0, "gen": 1, "dat": 2, "acc": 3}
GENDERS = {"m": 0, "f": 1, "n": 2}


def code_key(code: str):
    if code in CODE_ORDER:
        return (0, CODE_ORDER[code], code)
    head, _, tail = code.partition("-")
    if tail in PRONOUN_CASES:
        return (1, head, PRONOUN_CASES[tail], code)
    if head in GENDERS and len(tail) == 2:
        return (2, GENDERS[head], "ngda".find(tail[0]), code)
    return (3, code)


def class_of(name: str) -> str:
    return name.split("/")[1]


def lemma_of(name: str) -> str:
    return name.split("/")[0]


def own_codes(codes: str, spelling: str, prefix: str, has_base: bool) -> str:
    """The codes a one-word form of a separable verb may have: gehen alone is never ausgehen, `joins/` leads
    there, and a finite form written together only stands at the end of a clause. Where the verb without its
    prefix is no word (strengt of anstrengen), nothing else leads there: its codes end in `-`."""
    out = []
    together = spelling.lower().startswith(prefix.lower())
    for code in codes.split():
        finite = code[:2] in ("pi", "pk", "ti", "tk")
        if finite and not code.endswith("+") and together:
            code += "+"
        if code.startswith("imp-") or finite and not code.endswith("+"):
            if has_base or together:
                continue
            code += "-"
        if code not in out:
            out.append(code)
    return " ".join(out)


# German Wiktionary translates a word this often only when it is well known in German.
MANY_TRANSLATIONS = 20
# How often a second form of a verb must be used beside the first one.
MIN_SECOND_FORM, MIN_BESIDE_REGULAR = 0.03, {"ti3s": 0.2, "pp": 0.1}


class Build:
    def __init__(self, work: Path, names: Names | None = None):
        self.names = names or Names()
        self.db = staging.open_store(work)
        self.stats = merge.Stats()
        self.counts = Counter()

    def query(self, sql, parameters=()):
        cursor = self.db.cursor()
        cursor.execute(sql, parameters)
        while batch := cursor.fetchmany(5000):
            yield from batch

    def entries(self) -> None:
        self.db.executescript("""
            CREATE TABLE entry(name TEXT PRIMARY KEY, lemma TEXT, cls TEXT, data TEXT) WITHOUT ROWID;
            CREATE TABLE owner(src TEXT, seq INTEGER, name TEXT, PRIMARY KEY(src, seq)) WITHOUT ROWID;
        """)
        for name, entry in merge.build(self.db, smallwords.owned(), self.stats, self.names):
            if len(("entry/" + name).encode()) > MAX_KEY or "/" in entry["lemma"] or "\t" in entry["lemma"]:
                self.counts["entriesWithUnusableName"] += 1
                continue
            seqs = entry.pop("seqs")
            self.db.execute("INSERT INTO entry VALUES(?,?,?,?)", (name, entry["lemma"], entry["class"], dumps(entry)))
            self.db.executemany("INSERT OR IGNORE INTO owner VALUES(?,?,?)", [(s, q, name) for s, q in seqs])
        self.small_lines = []
        for small in smallwords.all_entries():
            entry = {k: v for k, v in small.items() if k not in ("id", "forms", "gsd", "gsdLemma")}
            entry["meant"] = smallwords.meant(small, self.stats.replaced)
            self.names.define(small["id"], entry["meant"])
            self.db.execute("INSERT OR REPLACE INTO entry VALUES(?,?,?,?)",
                            (small["id"], small["lemma"], small["class"], dumps(entry)))
            self.small_lines += [(small["id"], spelling, code) for spelling, code in small["forms"]]
        self.small_number = {e["id"]: e["gsd"] for e in smallwords.all_entries() if "gsd" in e}
        self.small_lemma = {e["id"]: e["gsdLemma"] for e in smallwords.all_entries() if "gsdLemma" in e}
        self.db.commit()
        log(f"entries: {self.db.execute('SELECT count(*) FROM entry').fetchone()[0]}")

    def lines(self) -> None:
        db = self.db
        db.execute("CREATE TABLE line(key TEXT, name TEXT, spelling TEXT, code TEXT)")
        insert = "INSERT INTO line VALUES(?,?,?,?)"
        with_forms = set()
        self.tables, self.loose = defaultdict(lambda: defaultdict(list)), set()
        for name, spelling, code, src, odd in self.query("""SELECT o.name, s.spelling, s.code, s.src, s.odd FROM sform s
                                                             JOIN owner o ON o.src=s.src AND o.seq=s.seq ORDER BY o.name, s.rowid"""):
            if code in verbs.WATCHED and not odd and class_of(name) == "verb":
                self.tables[(name, code)][src].append(spelling)
            if class_of(name) in CLOSED_TABLES and fold(spelling)[:1] != fold(lemma_of(name))[:1]:
                self.counts["tableFormsOfOtherWords"] += 1
                continue
            db.execute(insert, (fold(spelling), name, spelling, code))
            with_forms.add(name)
        self.counts["namesWithTables"] = len(with_forms)
        db.execute("""CREATE TABLE verb_spelling AS SELECT o.name AS name, s.spelling AS spelling, min(s.odd) AS odd
                      FROM sform s JOIN owner o ON o.src=s.src AND o.seq=s.seq WHERE o.name LIKE '%/verb%' GROUP BY 1, 2""")
        db.execute("CREATE INDEX verb_spelling_name ON verb_spelling(name, spelling)")
        self.odd_forms = set(self.query("SELECT name, spelling FROM verb_spelling WHERE odd ORDER BY name, spelling"))
        by_lemma_class = defaultdict(list)
        for name, lemma, cls in self.query("SELECT name, lemma, cls FROM entry ORDER BY name"):
            by_lemma_class[(lemma, cls)].append(name)
        self.by_lemma_class = by_lemma_class
        for spelling, lemma, cls, code, odd in self.query("SELECT spelling, lemma, cls, code, odd FROM formof ORDER BY rowid"):
            for name in self.form_of_targets(lemma, cls, with_forms):
                if cls == "verb" and name in with_forms and not self.in_table(name, spelling):
                    if self.is_of_another_verb(name, spelling):
                        self.counts["formsOfOtherVerbsDropped"] += 1
                        continue
                    self.loose.add((name, spelling))
                    if odd:
                        self.odd_forms.add((name, spelling))
                db.execute(insert, (fold(spelling), name, spelling, code))
                self.counts["formOfUsed"] += 1
        db.execute("DELETE FROM line WHERE name='selber/pronoun' AND spelling!='selber'")
        for name, spelling, code in self.small_lines + smallwords.HAND_FORMS:
            db.execute(insert, (fold(spelling), name, spelling, code))
        self.counts["formOfRowsWithoutTarget"] = self.counts.pop("formOfNone", 0)
        db.execute("CREATE INDEX line_name ON line(name, spelling)")
        db.execute("CREATE INDEX line_key ON line(key, spelling)")
        spelled = set(self.query("SELECT DISTINCT name, spelling FROM line"))
        for name, lemma, cls, data in self.query("SELECT name, lemma, cls, data FROM entry ORDER BY name"):
            if (name, lemma) not in spelled:
                code = "np" if json.loads(data).get("pluralOnly") else BASE_CODE.get(cls, "-")
                db.execute(insert, (fold(lemma), name, lemma, code))
        self.contractions()
        self.variants()
        self.first_pieces()
        self.forms_of_the_separable_twin()
        self.lead_variants()
        self.spoken_first_person()
        db.commit()

    def in_table(self, name: str, spelling: str) -> bool:
        return bool(self.db.execute("SELECT 1 FROM verb_spelling WHERE name=? AND spelling=?", (name, spelling)).fetchone())

    def is_of_another_verb(self, name: str, spelling: str) -> bool:
        """A form page names folgen for entfolgst: a prefix before a form of the same verb makes another verb."""
        return any(spelling.startswith(prefix) and not lemma_of(name).startswith(prefix) and self.in_table(name, spelling[len(prefix):])
                   for prefix in verbs.INSEPARABLE if prefix != "ge")

    def form_of_targets(self, lemma: str, cls: str, with_forms: set) -> list[str]:
        """The entries a form-of row belongs to. Entries without a table take it; an entry with a table takes
        it only when it is the one word of that spelling and class, so that a form such as colloquial seh is
        added without giving Bänke to the Bank of Banken. A class that has no entry falls back to a related one
        (viele is filed under the adjective viel, which is an adverb and a pronoun here)."""
        names = self.by_lemma_class.get((lemma, cls), [])
        if not names:
            names = [n for related in RELATED_CLASSES.get(cls, ()) for n in self.by_lemma_class.get((lemma, related), [])]
        if not names:
            self.counts["formOfNone"] += 1
            return []
        if CLOSED_IDS.intersection(names):
            return []
        bare = [n for n in names if n not in with_forms]
        return bare or (names if len(names) == 1 else [])

    def contractions(self) -> None:
        """Contractions of English Wiktionary that the closed list does not have: gibt's, ham, ..."""
        existing = {n for (n,) in self.query("SELECT name FROM entry WHERE cls='contraction'")}
        merged = defaultdict(list)
        for word, parts, src in self.query("SELECT word, parts, src FROM contraction ORDER BY rowid"):
            for alternative in json.loads(parts):
                if alternative not in merged[word]:
                    merged[word].append(alternative)
        for word in sorted(merged):
            name = f"{word}/contraction"
            if name in existing or "/" in word:
                continue
            entry = {"lemma": word, "class": "contraction", "contractsText": merged[word]}
            self.db.execute("INSERT INTO entry VALUES(?,?,?,?)", (name, word, "contraction", dumps(entry)))
            self.db.execute("INSERT INTO line VALUES(?,?,?,?)", (fold(word), name, word, "-"))
            self.counts["contractionsFromData"] += 1

    def variants(self) -> None:
        """Old, Swiss and spoken spellings. A variant of a word is an entry of its own with variantOf; a
        variant of a form (mußte) is one more spelling on the lines of that form."""
        db = self.db
        names_by_lemma = defaultdict(list)
        entry_names = set()
        for name, lemma in self.query("SELECT name, lemma FROM entry ORDER BY name"):
            names_by_lemma[lemma].append(name)
            entry_names.add(name)
        rows = [(s, t, k, json.loads(r), None) for s, t, k, r in self.query(
            "SELECT spelling, target, kind, regions FROM alt ORDER BY src != 'de', spelling, target, kind, rowid")]
        rows += [(s, t, kind, [], c) for s, t, c, kind in smallwords.HAND_VARIANTS]
        closed = {spelling for entry in smallwords.ENTRIES for spelling, _ in entry["forms"]}
        same_word = {s for s, t, *_ in rows if s != t and fold(s) == fold(t)}
        done = set()
        explained = {(lemma, cls) for lemma, cls, data in self.query("SELECT lemma, cls, data FROM entry") if json.loads(data).get("senses")}
        for spelling, target, kind, regions, wanted_class in rows:
            if spelling.lower() == target.lower() or (spelling, target) in done or "/" in spelling:
                continue
            if spelling in closed or spelling in same_word and fold(spelling) != fold(target):
                self.counts["variantsOfAnotherWord"] += 1
                continue
            done.add((spelling, target))
            targets = [n for n in names_by_lemma.get(target, []) if wanted_class in (None, class_of(n))]
            if not targets and wanted_class:
                targets = names_by_lemma.get(target, [])[:1]
            if targets:
                for target_name in targets:
                    variant_name = "/".join([spelling] + target_name.split("/")[1:])
                    if variant_name in entry_names:
                        self.mark_existing(variant_name, target_name, kind, regions)
                        continue
                    if (spelling, class_of(target_name)) in explained:
                        self.counts["variantsWithAnotherMeaning"] += 1
                        continue
                    target_data = json.loads(db.execute("SELECT data FROM entry WHERE name=?", (target_name,)).fetchone()[0])
                    entry = {"lemma": spelling, "class": class_of(target_name), "variantOf": target_name,
                             "variant": kind, "region": regions or REGION_OF_KIND.get(kind, [])}
                    if target_data.get("gender"):
                        entry["gender"] = target_data["gender"]
                    db.execute("INSERT INTO entry VALUES(?,?,?,?)", (variant_name, spelling, entry["class"], dumps(entry)))
                    entry_names.add(variant_name)
                    codes = [c for (c,) in db.execute("SELECT DISTINCT code FROM line WHERE name=? AND spelling=? ORDER BY code",
                                                      (target_name, target))] or [BASE_CODE.get(entry["class"], "-")]
                    db.executemany("INSERT INTO line VALUES(?,?,?,?)", [(fold(spelling), variant_name, spelling, c) for c in codes])
                    self.counts[f"variantEntries-{kind}"] += 1
            else:
                found = list(db.execute("SELECT DISTINCT name, code FROM line WHERE key=? AND spelling=? ORDER BY name, code",
                                        (fold(target), target)))
                db.executemany("INSERT INTO line VALUES(?,?,?,?)", [(fold(spelling), n, spelling, c) for n, c in found])
                self.loose.update((n, spelling) for n, _ in found if class_of(n) == "verb" and not self.in_table(n, spelling))
                self.counts["variantForms" if found else "variantsWithoutTarget"] += 1

    def mark_existing(self, name: str, target: str, kind: str, regions: list[str]) -> None:
        data, usual = (json.loads(self.db.execute("SELECT data FROM entry WHERE name=?", (n,)).fetchone()[0]) for n in (name, target))
        if data.get("variantOf"):
            self.counts["variantAlreadyMarked"] += 1
            return
        if data.get("senses") and not merge.means_the_same(data, usual):
            self.counts["variantsWithAnotherMeaning"] += 1
            return
        data.update(variantOf=target, variant=kind)
        if regions or kind in REGION_OF_KIND:
            data["region"] = regions or REGION_OF_KIND[kind]
        self.db.execute("UPDATE entry SET data=? WHERE name=?", (dumps(data), name))
        self.counts[f"variantMarked-{kind}"] += 1

    def first_pieces(self) -> None:
        """The separable verbs whose base is no verb of the dictionary, and forms the tables leave out: strengt from
        anstrengt where only the joined form is given, and ahmt for ahmen, which has no table of its own, from
        nachahmen. A base without any table (samen) is regular, an old spelling (telephonieren) only when its usual
        word is. A verb that also stands without a prefix (machinieren) is separable only by a mistake of the source,
        unless its participle says otherwise (upgeloadet)."""
        entries = [(name, json.loads(data)) for name, data in self.query("SELECT name, data FROM entry WHERE cls='verb' ORDER BY name")]
        lemmas = {entry["lemma"] for _, entry in entries}
        own_forms = {name for (name,) in self.query("SELECT DISTINCT name FROM line WHERE substr(code, 1, 2) IN ('pi', 'pk', 'ti', 'tk')")}
        self.own_finite = own_forms
        bare = {entry["lemma"]: (name, entry.get("variantOf")) for name, entry in entries if name not in own_forms}
        plain = {entry["lemma"] for _, entry in entries if not entry.get("prefix") and not entry.get("variantOf")}
        self.without_base, added = set(), []
        for name, entry in entries:
            if not entry.get("separable") or not entry.get("prefix"):
                continue
            prefix = entry["prefix"].lower()
            rest = entry["lemma"][len(prefix):]
            own = list(self.query("SELECT DISTINCT spelling, code FROM line WHERE name=? ORDER BY spelling, code", (name,)))
            if entry["lemma"] in plain and not any(c == "pp" and s.startswith(prefix + "ge") for s, c in own):
                continue
            if not entry.get("baseLemma") and rest in lemmas and entry["lemma"].startswith(entry["prefix"]):
                entry["baseLemma"] = rest
                self.db.execute("UPDATE entry SET data=? WHERE name=?", (dumps(entry), name))
            if rest not in lemmas:
                self.without_base.add(name)
            elif rest not in bare:
                continue
            apart, joined = [], []
            for spelling, code in own:
                if spelling.lower().startswith(prefix):
                    if code[:2] in ("pi", "pk", "ti", "tk"):
                        joined.append((spelling[len(prefix):], code.rstrip("+")))
                else:
                    apart.append((spelling, code))
            given = {code for _, code in apart}
            missing = [(spelling, code) for spelling, code in joined if code not in given]
            if name in self.without_base:
                added += [(fold(spelling), name, spelling, code) for spelling, code in missing]
            else:
                base, usual = bare[rest]
                forms = apart + missing
                if self.is_regular(usual) if usual else not forms:
                    given = {code for _, code in forms}
                    forms = forms + [(spelling, code) for spelling, code in verbs.weak_forms(rest) if code not in given]
                added += [(fold(spelling), base, spelling, code) for spelling, code in forms]
        self.db.executemany("INSERT INTO line VALUES(?,?,?,?)", added)
        self.counts["firstPiecesAdded"] = len(added)
        prefixes = {name: entry["prefix"].lower() for name, entry in entries if name in self.without_base}
        self.alone = {(name, spelling) for name, prefix in prefixes.items()
                      for (spelling,) in self.query("SELECT DISTINCT spelling FROM line WHERE name=?", (name,))
                      if not spelling.lower().startswith(prefix)}

    def forms_of_the_separable_twin(self) -> None:
        """Both verbs of one spelling share a page of forms. umgestellt (um + gestellt) and umzustellen are only um·stellen;
        the inseparable verb has umstellt. übergessen stays with überessen, because über·essen has übergegessen. A form
        that the separable verb does not have is never dropped."""
        for name, data in list(self.query("SELECT name, data FROM entry WHERE name LIKE '%/verb/insep' ORDER BY name")):
            entry = json.loads(data)
            twin = set(self.query("SELECT DISTINCT spelling, code FROM line WHERE name=?", (name.removesuffix("insep") + "sep",)))
            if not twin or not entry.get("baseLemma"):
                continue
            prefix, base = entry["prefix"], entry["baseLemma"]
            wrong = {(prefix + "zu" + base, "izu")}
            for base_name in self.by_lemma_class.get((base, "verb"), []):
                wrong |= {(prefix + spelling, code) for spelling, code in self.query(
                    "SELECT DISTINCT spelling, code FROM line WHERE name=? AND code LIKE 'pp%'", (base_name,)) if spelling.startswith("ge")}
            for spelling, code in sorted(wrong & twin):
                self.counts["formsOfTheSeparableTwinDropped"] += self.db.execute(
                    "DELETE FROM line WHERE name=? AND spelling=? AND code=?", (name, spelling, code)).rowcount

    def lead_variants(self) -> None:
        """The forms of a variant spelling get the id of the usual word (reisst is reißen), so that no word is named
        twice. A variant that is explained with meanings of its own (nützen beside nutzen) stays a word, and so does a
        verb with its own table that other verbs are built on (kucken in wegkucken), unless it only differs in ß."""
        entries = [(name, json.loads(data)) for name, data in self.query("SELECT name, data FROM entry ORDER BY name")]
        inside = {entry["baseLemma"] for _, entry in entries if entry.get("baseLemma") and not entry.get("variantOf")}
        of = {}
        for name, entry in entries:
            usual = entry.get("variantOf")
            if not usual or entry.get("senses") and entry["variant"] == "other":
                continue
            if name in self.own_finite and entry["lemma"] in inside and fold(entry["lemma"]) != fold(lemma_of(usual)):
                continue
            of[name] = (usual, entry["variant"])
        self.lead, self.led, self.old_spellings = {}, {}, set()
        for name, (target, kind) in of.items():
            passed = {name}
            while target in of and target not in passed:
                passed.add(target)
                target = of[target][0]
            if target in passed:
                continue
            self.lead[name] = target
            own = {spelling for (spelling,) in self.query("SELECT DISTINCT spelling FROM line WHERE name=?", (target,))}
            for (spelling,) in list(self.query("SELECT DISTINCT spelling FROM line WHERE name=?", (name,))):
                if spelling not in own:
                    self.led[(target, spelling)] = lemma_of(name)
                    if kind == "old":
                        self.old_spellings.add((target, spelling))
                if (name, spelling) in self.alone:
                    self.alone.add((target, spelling))
                if (name, spelling) in self.odd_forms:
                    self.odd_forms.add((target, spelling))
        self.db.executemany("UPDATE line SET name=? WHERE name=?", [(target, name) for name, target in self.lead.items()])
        self.counts["variantsLedToTheUsualWord"] = len(self.lead)

    def is_regular(self, name: str) -> bool:
        past = {spelling for (spelling,) in self.query("SELECT spelling FROM line WHERE name=? AND code='ti3s'", (name,))}
        return past >= set(verbs.weak(lemma_of(name))["ti3s"])

    def spoken_first_person(self) -> None:
        """ich hab, ich geh, ich mach: where the imperative already is the -e-less form, it is also ich's form."""
        firsts = defaultdict(set)
        for name, spelling in self.query("SELECT name, spelling FROM line WHERE code='pi1s' ORDER BY name"):
            firsts[name].add(spelling)
        added = []
        for name, spelling in self.query("SELECT DISTINCT name, spelling FROM line WHERE code='imp-s' ORDER BY name, spelling"):
            if spelling + "e" in firsts.get(name, ()) and spelling not in firsts[name]:
                added.append((fold(spelling), name, spelling, "pi1s"))
        self.db.executemany("INSERT INTO line VALUES(?,?,?,?)", added)
        self.counts["spokenFirstPerson"] = len(added)

    def aggregate(self) -> None:
        db = self.db
        db.execute("CREATE TABLE fline(key TEXT, low TEXT, low2 TEXT, name TEXT, spelling TEXT, codes TEXT)")
        self.verb_forms = defaultdict(lambda: defaultdict(list))
        current, codes = None, []

        def flush():
            key, name, spelling = current
            low = spelling.lower()
            low2 = without_apostrophes(low)
            db.execute("INSERT INTO fline VALUES(?,?,?,?,?,?)", (key, low, low2 if low2 != low else None, name, spelling,
                                                                  " ".join(sorted(set(codes), key=code_key))))
        for key, name, spelling, code in self.query("SELECT DISTINCT key, name, spelling, code FROM line ORDER BY key, name, spelling, code"):
            if (key, name, spelling) != current:
                if current:
                    flush()
                current, codes = (key, name, spelling), []
            codes.append(code)
            if code in verbs.WATCHED and class_of(name) == "verb" and (name, spelling) not in self.led and spelling not in self.verb_forms[name][code]:
                self.verb_forms[name][code].append(spelling)
        if current:
            flush()
        db.execute("CREATE INDEX fline_low ON fline(low)")
        db.commit()

    def weigh(self) -> None:
        db = self.db
        db.execute("CREATE TABLE sub(low TEXT PRIMARY KEY, count INTEGER) WITHOUT ROWID")
        db.executemany("INSERT INTO sub VALUES(?,?) ON CONFLICT(low) DO UPDATE SET count=count+excluded.count",
                       weights.subtitle_counts(SOURCES / SUBTITLES))
        treebank = weights.treebank_counts([SOURCES / TREEBANK])
        spelled, words = weights.by_spelling(treebank), weights.by_word(treebank)
        self.in_treebank = {(lemma, cls) for (spelling, lemma, cls, number), count in treebank.items()
                            if count and not number and not spelling.startswith("=")}
        prior, self.prefixes, faded = {}, {}, set()
        same_spelling = defaultdict(list)
        for name, data in self.query("SELECT name, data FROM entry ORDER BY name"):
            entry = json.loads(data)
            if entry.get("faded") or entry.get("variant") == "old":
                faded.add(name)
            prior[name] = weights.NOT_LIVING if name in faded else 1.0
            if name not in self.lead:
                same_spelling[(entry["lemma"], entry["class"])].append((name, entry))
            if entry["class"] == "verb" and entry.get("prefix"):
                self.prefixes[name] = (entry["prefix"], bool(entry.get("separable")))
        for name in self.only_forms():
            prior[name] = weights.ONLY_A_FORM
        genders = weights.gender_counts(SOURCES / TREEBANK)
        usage = {}
        for entries in same_spelling.values():
            if len(entries) > 1:
                found = weights.usage(entries, genders, self.subtitle_count)
                for name in found.keys() & set(smallwords.USUAL):
                    found[name] = 20 * sum(found.values())
                usage.update(found)

        def is_faded(name: str, spelling: str) -> bool:
            return name in faded or (name, spelling) in self.old_spellings
        db.execute("CREATE TABLE wline(key TEXT, name TEXT, spelling TEXT, codes TEXT, weight INTEGER, apart INTEGER)")
        self.entry_weight = Counter()
        group, current = [], None

        def flush():
            count = group[0][5]
            shown = {}
            for _, _, name, spelling, codes, _ in group:
                prefix, separable = self.prefixes.get(name, ("", False))
                if separable:
                    codes = own_codes(codes, spelling, prefix, (name, spelling) not in self.alone)
                shown[(name, spelling)] = (codes, (name, spelling) in self.alone)
            living = [line for line, (codes, apart) in shown.items() if not is_faded(*line) and codes and not apart]
            if living:
                kept = [row for row in group if not is_faded(row[2], row[3]) or row[3] in (lemma_of(row[2]), self.led.get((row[2], row[3])))
                        or shown[(row[2], row[3])][1]]
                self.counts["formsOfFadedWordsDropped"] += len(group) - len(kept)
                group[:] = kept
            parts = [{"low": low, "spelling": spelling, "lemma": self.small_lemma.get(name, lemma_of(name)), "cls": class_of(name),
                      "prior": (weights.NOT_LIVING if (name, spelling) in self.old_spellings or (name, spelling) in self.odd_forms
                                else prior.get(name, 1.0))
                      * self.line_prior(name, spelling, codes), "usage": usage.get(name, 0),
                      "variant": self.led.get((name, spelling)),
                      "number": self.small_number.get(name, "")}
                     for low, _, name, spelling, codes, _ in group]
            for (low, key, name, spelling, codes, _), share in zip(group, weights.shares(parts, treebank, spelled, words)):
                weight = round(count * share)
                self.entry_weight[name] += weight
                codes, apart = shown[(name, spelling)]
                if codes:
                    db.execute("INSERT INTO wline VALUES(?,?,?,?,?,?)", (key, name, spelling, codes, weight, apart))
        for row in self.query("""SELECT f.low, f.key, f.name, f.spelling, f.codes, COALESCE(s.count, s2.count, 0)
                                 FROM fline f LEFT JOIN sub s ON s.low=f.low LEFT JOIN sub s2 ON s2.low=f.low2
                                 ORDER BY f.low, f.name, f.spelling"""):
            if row[0] != current:
                if group:
                    flush()
                group, current = [], row[0]
            group.append(row)
        if group:
            flush()
        db.execute("CREATE INDEX wline_key ON wline(key, weight)")
        db.execute("CREATE INDEX wline_name ON wline(name)")
        # A form that is also another word: that word keeps its weight and stands first.
        db.execute("""UPDATE wline SET weight=min(weight, 1, (SELECT min(o.weight) FROM wline o WHERE o.key=wline.key AND NOT o.apart))
                      WHERE apart AND EXISTS (SELECT 1 FROM wline o WHERE o.key=wline.key AND NOT o.apart)""")
        self.keep_words_that_left()
        db.commit()

    def only_forms(self) -> list[str]:
        """Nouns without a gender or another mark that only English Wiktionary has as words of their own (Träume, "dreams"), where the German
        one knows them as a form of another. They keep their names and leave the form to the word it belongs to."""
        forms = {spelling for (spelling,) in self.query(
            "SELECT DISTINCT spelling FROM formof WHERE cls='noun' AND src='de' AND lemma!=spelling")}
        german = {name for (name,) in self.query("SELECT DISTINCT name FROM owner WHERE src='de'")}
        found = self.query("SELECT name, lemma, data FROM entry WHERE cls='noun' ORDER BY name")
        names = [name for name, lemma, data in found
                 if lemma in forms and name not in german and name == f"{lemma}/noun" and not json.loads(data).get("gender")]
        self.counts["nounsThatAreOnlyForms"] = len(names)
        return names

    def keep_words_that_left(self) -> None:
        """A word that no source has now is still found, with what its name says about it."""
        present = {name for (name,) in self.query("SELECT name FROM entry")}
        for name in self.names.settle(present):
            lemma, cls, *marks = name.split("/")
            entry = {"lemma": lemma, "class": cls, "gender": [m for m in marks[:1] if m in ("der", "die", "das")]}
            self.db.execute("INSERT INTO entry VALUES(?,?,?,?)", (name, lemma, cls, dumps(entry)))
            self.db.execute("INSERT INTO wline VALUES(?,?,?,?,0,0)", (fold(lemma), name, lemma, BASE_CODE.get(cls, "-")))
            self.counts["wordsThatLeftTheSource"] += 1

    def name_lines(self) -> dict[str, list[str]]:
        """The lines of the names of people and places, by the key they stand under."""
        use = proper.seen(SOURCES / TREEBANK)

        def word_of(spelling: str) -> dict | None:
            found = list(self.query("SELECT name, weight FROM wline WHERE key=? AND spelling=?", (fold(spelling), spelling)))
            nouns = [name for name, _ in found if class_of(name) == "noun"]
            entries = [json.loads(self.db.execute("SELECT data FROM entry WHERE name=?", (name,)).fetchone()[0]) for name in nouns]
            forms = {form for name in nouns for (form,) in self.query("SELECT spelling FROM wline WHERE name=?", (name,))}
            return {"counted": any(entry["lemma"] == spelling and entry.get("plural") for entry in entries),
                    "translations": max((entry.get("translations", 0) for entry in entries), default=0),
                    "after": sum(use[form]["word", "after"] for form in forms if form in use),
                    "weight": max(weight for _, weight in found)} if found else None
        rows = ((*row, json.loads(forms)) for *row, forms in self.query("SELECT * FROM name ORDER BY rowid"))
        return proper.lines(rows, use, word_of)

    def subtitle_count(self, word: str) -> int:
        row = self.db.execute("SELECT count FROM sub WHERE low=?", (word.lower(),)).fetchone()
        return row[0] if row else 0

    def line_prior(self, name: str, spelling: str, codes: str) -> float:
        """Before the treebank speaks: the finite part of a separable verb (gehen in wir gehen aus) needs its
        particle and is far less likely than the verb itself, and an imperative or ich's form alone is rarer than
        a word (Gift before giften). Between two nouns the basic form comes first (Keks before the genitive of Kek);
        an interjection keeps its place beside the noun (Entschuldigung)."""
        facts = self.prefixes.get(name)
        if facts and facts[1] and not spelling.lower().startswith(facts[0]):
            return 0.1
        if all(code.startswith("imp-") or code in ("pi1s", "pk1s", "pk3s") for code in codes.split()):
            return 0.3
        if class_of(name) in ("noun", "interjection") and spelling == lemma_of(name):
            return 1.1
        return 1.0

    def best(self, text: str):
        """(id, lemma, codes) of the most usual analysis of a written word."""
        rows = list(self.db.execute("SELECT name, spelling, codes FROM wline WHERE key=? AND NOT apart ORDER BY weight DESC, name, spelling",
                                    (fold(text),)))
        exact = [r for r in rows if r[1] == text] or [r for r in rows if r[1].lower() == text.lower()]
        if not exact:
            return None
        name, _, codes = exact[0]
        return name, lemma_of(name), codes

    def facts(self) -> None:
        self.noun_facts, self.verb_facts = {}, {}
        self.by_lower = defaultdict(list)
        nouns = []
        for name, data in self.query("SELECT name, data FROM entry ORDER BY name"):
            entry = json.loads(data)
            self.by_lower[entry["lemma"].lower()].append(name)
            if entry["class"] == "noun":
                plural = merge.usual_plurals(entry)
                self.noun_facts[name] = {"gender": entry.get("gender", []), "plural": plural}
                if len(entry.get("gender", [])) == 1 and not entry.get("variantOf"):
                    nouns.append((entry["lemma"], entry["gender"][0], (plural or [None])[0]))
            if entry["class"] == "verb":
                self.verb_facts[name] = {k: entry.get(k) for k in ("prefix", "baseLemma", "separable", "lemma", "heading")}
        self.endings = derive.ending_table(nouns)

    def resolve(self, lemma: str, prefer: tuple[str, ...]) -> str | None:
        names = self.by_lower.get(lemma.lower(), []) + self.by_lower.get(lemma.lower() + "-", []) + self.by_lower.get("-" + lemma.lower(), [])
        if not names:
            return None
        rank = {cls: i for i, cls in enumerate(prefer)}
        names = [self.lead.get(name, name) for name in names]
        return min(names, key=lambda n: (rank.get(class_of(n), len(rank)), -self.entry_weight.get(n, 0), n))

    def base_of(self, name: str) -> str | None:
        facts = self.verb_facts.get(name, {})
        if not facts.get("baseLemma"):
            return None
        lemma = facts["baseLemma"]
        candidates = self.by_lemma_class.get((lemma, "verb")) or [
            n for n in self.by_lower[lemma.lower()] if lemma_of(n) == lemma and class_of(n) == "verb"]
        candidates = [self.lead.get(n, n) for n in candidates]
        return min(candidates, key=lambda n: (-self.entry_weight.get(n, 0), n)) if candidates else None

    def regular(self, name: str) -> dict:
        facts = self.verb_facts[name]
        if facts.get("baseLemma") and self.base_of(name):
            return verbs.from_base(facts["prefix"], bool(facts["separable"]), verbs.weak(facts["baseLemma"]))
        return verbs.without_base(facts["lemma"], facts["prefix"], bool(facts["separable"]))

    def irregular(self, name: str) -> bool:
        forms = self.usual_forms(name)
        return bool(forms) and not verbs.same(forms, self.regular(name))

    def usual_forms(self, name: str) -> dict[str, list[str]]:
        """The forms of a verb that are taught, the most usual first."""
        if name not in self.verb_forms:
            return {}
        regular, out = self.regular(name), {}
        for code, lines in self.verb_forms[name].items():
            if found := self.taught(name, code, lines, regular[code]):
                out[code] = found
        return out

    def taught(self, name: str, code: str, lines: list[str], regular: list[str]) -> list[str]:
        """From the tables of the sources, without the forms they mark as old, regional or colloquial. Where both sources
        have the form, only what both give: German Wiktionary lists beut and ward without a mark. A second form stays
        only if it is really used (hing and hängte), and beside a usual regular form only if it is used a lot (gehangen
        beside gehängt). A form page or an old spelling never decides beside a table, and of a page that two verbs share
        only the forms in the heading of this one count (erschrak, not erschreckte)."""
        given = self.tables.get((name, code), {})
        german, english = ([f for f in dict.fromkeys(given.get(src, [])) if f in lines] for src in ("de", "en"))
        heading = (self.verb_facts[name].get("heading") or {}).get(code, [])
        german = [f for f in german if f in heading] or german
        found = [f for f in german if f in english] or german or english
        if code == "pp":
            # getimed is the English spelling of getimt.
            found = [f for f in found if not f.endswith("ed") or f[:-2] + "t" not in found]
        if not found:
            found = [f for f in lines if (name, f) not in self.loose and (name, f) not in self.odd_forms]
        if code == "pi2s":
            # The count of wünscht is that of er wünscht and says nothing about du.
            third = {f for forms in self.tables.get((name, "pi3s"), {}).values() for f in forms}
            found = [f for f in found if f not in third] or found
        counts = {f: self.subtitle_count(f) for f in found}
        found.sort(key=lambda f: (-counts[f], f not in regular))
        if not found:
            return []
        least = MIN_SECOND_FORM if found[0] not in regular else MIN_BESIDE_REGULAR.get(code, 2)
        return found[:1] + [f for f in found[1:2] if counts[f] >= max(1, least * counts[found[0]])]

    def parts(self, entry: dict) -> list[dict] | None:
        for candidates in entry.get("partCandidates", []):
            cleaned = derive.clean_links(entry["lemma"], candidates)
            # "Arbeit und Blatt sowie dem Fugenelement -s" names the linking letter last.
            for attempt in (candidates, cleaned, [part for part in cleaned if not part.startswith("-")]):
                aligned = derive.align(entry["lemma"], attempt)
                if aligned:
                    out = []
                    for part in aligned:
                        if part.get("link"):
                            out.append({"text": part["text"], "link": True})
                            continue
                        prefer = ("noun", "verb", "adjective") if part["lemma"][:1].isupper() else ("verb", "adjective", "noun", "prefix", "suffix")
                        if part["kind"] != "word":
                            prefer = (part["kind"],) + prefer
                        name = self.resolve(part["lemma"], prefer)
                        out.append({"text": part["text"], **({"id": name} if name else {})})
                    return out
        return None

    def finish(self, entry: dict, name: str) -> dict:
        cls = entry["class"]
        entry.pop("parts", None)
        if cls == "noun":
            entry["plural"] = merge.usual_plurals(entry)
        if cls in ("noun", "adjective", "verb", "adverb") and not entry.get("variantOf"):
            if not (cls == "verb" and entry.get("baseLemma")) and (entry.get("compound") or cls == "noun"):
                parts = self.parts(entry)
                if parts:
                    entry["parts"] = parts
                    self.counts["withParts"] += 1
                    for part in [part for part in parts if not part.get("link")][:-1] if cls == "noun" else ():
                        if class_of(part.get("id", "/")) not in ("", "prefix", "suffix"):
                            self.first_parts[part["text"].lower()][part["id"]] += 1
        if cls == "noun" and not entry.get("variantOf"):
            words = [p for p in entry.get("parts", []) if not p.get("link")]
            last = words[-1] if len(words) >= 2 and words[-1].get("id") and class_of(words[-1]["id"]) == "noun" else None
            derive.noun_reasons(entry, last, self.noun_facts.get(last["id"]) if last else None, self.endings)
            for field in ("genderFrom", "pluralFrom"):
                if field in entry:
                    self.counts[field + ("Part" if "/" in entry[field] else "Ending")] += 1
        if cls == "verb":
            base = self.base_of(name)
            derive.verb_reasons(entry, self.usual_forms(name), base, self.usual_forms(base) if base else None,
                                self.irregular(base) if base else False)
            if base:
                self.joins[lemma_of(base)].add((entry["prefix"], self.lead.get(name, name)))
            for field in ("formsFrom", "past", "participle", "present"):
                if field in entry:
                    self.counts["verb-" + field] += 1
            if entry.get("prefix") is None:
                entry.pop("separable", None)
        if "contractsText" in entry:
            entry["contracts"] = [[self.contract_part(text) for text in alternative] for alternative in entry.pop("contractsText")]
        senses = entry.pop("senses", [])
        regions = [set(s.get("region", [])) for s in senses] or [set(r) for r in entry.get("regionsBySense", [])]
        if regions and all(regions) and not entry.get("region"):
            entry["region"] = sorted(set.union(*regions))
        entry["hasMeaning"] = bool(senses)
        entry["anchors"] = self.names.anchors(name)
        entry["splitFrom"] = self.names.split.get(name)
        entry["weight"] = self.entry_weight.get(name, 0)
        for field in INTERNAL:
            entry.pop(field, None)
        return {k: v for k, v in entry.items() if v not in (None, [], "", {}) and (v or k != "hasMeaning")}

    def contract_part(self, text: str) -> dict:
        found = self.best(text) or self.best(text.capitalize())
        if not found:
            self.counts["contractionPartsUnknown"] += 1
            return {"text": text}
        return {"text": text, "id": found[0], "codes": found[2]}

    def is_german(self, entry: dict) -> bool:
        """Known from German text or much translated. The count of the others (Summer) comes from English subtitles."""
        return entry.get("translations", 0) >= MANY_TRANSLATIONS or (
            entry["lemma"].lower(), weights.SAME_CLASS.get(entry["class"], entry["class"])) in self.in_treebank

    def expression_values(self, verb_senses) -> dict[str, list]:
        collected, explained = {}, set()
        for name, glosses, listed in self.query("SELECT name, glosses, listed FROM expr ORDER BY name, rowid"):
            collected.setdefault(name, {"glosses": [], "source": "en"})["glosses"] += json.loads(glosses)
            if not listed:
                explained.add(name)
        for lemma, sense in verb_senses:
            for phrase, glosses in expressions.from_asks(lemma, sense):
                collected.setdefault(phrase, {"glosses": [], "source": "en"})["glosses"] += glosses
                explained.add(phrase)
        only_listed = collected.keys() - explained
        folded = {fold(name) for name in collected}
        for phrase, gloss in expressions.HAND:
            if fold(phrase) not in folded:
                collected[phrase] = {"glosses": [gloss], "source": "hand"}
                self.counts["expressionsByHand"] += 1
        by_key = defaultdict(list)
        for phrase in sorted(collected):
            if expressions.is_free_use(phrase):
                self.counts["expressionsOfFreeUseDropped"] += 1
                continue
            words = expressions.words_of(phrase, lambda w: (found := self.best(w)) and found[:2])
            if phrase in only_listed and not expressions.is_said_so(words):
                self.counts["listedExpressionsLeftOut"] += 1
                continue
            key = expressions.key_word(words, lambda n: self.entry_weight.get(n, 0) if n else -1)
            if key is None or len(("expression/" + key).encode()) > MAX_KEY:
                self.counts["expressionsWithoutKey"] += 1
                continue
            sense = collected[phrase]
            glosses = list(dict.fromkeys(sense["glosses"]))[:4]
            by_key[key].append({"name": phrase, "words": words, "glosses": glosses, "source": sense["source"],
                                **({"greeting": True} if any("greeting" in gloss for gloss in glosses) else {})})
        return by_key

    def write(self, path: Path, rows_path: Path, sources: list[dict], sample_words: set[str]) -> dict:
        path.unlink(missing_ok=True)
        rows_path.unlink(missing_ok=True)
        rows = sqlite3.connect(rows_path)
        rows.executescript("""PRAGMA journal_mode=OFF;
            CREATE TABLE word(name TEXT PRIMARY KEY, lemma TEXT, cls TEXT, weight INTEGER, german INTEGER, data TEXT) WITHOUT ROWID;
            CREATE TABLE expression(name TEXT PRIMARY KEY, data TEXT) WITHOUT ROWID;
            CREATE TABLE phrase(name TEXT, data TEXT);
            CREATE TABLE proper(name TEXT PRIMARY KEY) WITHOUT ROWID;
            CREATE TABLE lead(name TEXT, target TEXT, PRIMARY KEY(name, target)) WITHOUT ROWID;""")
        out = sqlite3.connect(path)
        out.execute("PRAGMA page_size=65536")
        out.execute("PRAGMA journal_mode=OFF")
        out.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID")
        summary = {"classes": Counter(), "samples": defaultdict(list), "forms": 0, "joins": 0, "expressions": 0,
                   "largestValue": 0, "expressionKeys": 0}
        self.joins = defaultdict(set)
        self.first_parts = defaultdict(Counter)
        verb_senses = []
        entries = 0

        def put(key: str, value: bytes):
            if len(key.encode()) > MAX_KEY:
                self.counts["keysTooLong"] += 1
                return
            if len(value) > MAX_VALUE:
                raise RuntimeError(f"{key}: value of {len(value)} bytes exceeds 64 KiB")
            summary["largestValue"] = max(summary["largestValue"], len(value))
            out.execute("INSERT INTO resource_entries VALUES(?,?)", (key, value))

        for name, data in self.query("SELECT name, data FROM entry ORDER BY name"):
            full = json.loads(data)
            senses = full.get("senses", [])
            kept = {k: full[k] for k in ("senses", "meant", "gender", "plural", "variantOf", "variant") if full.get(k)}
            rows.execute("INSERT INTO word VALUES(?,?,?,?,?,?)", (
                name, full["lemma"], full["class"], self.entry_weight.get(name, 0), self.is_german(full), dumps(kept)))
            entry = self.finish(full, name)
            if entry["class"] == "verb":
                verb_senses += [(entry["lemma"], s) for s in senses if s.get("source") == "en" and s.get("asks")]
            put("entry/" + name, packed(entry))
            entries += 1
            summary["classes"][entry["class"]] += 1
            if entry["lemma"] in sample_words:
                summary["samples"][entry["lemma"]].append((name, entry))
        beside = self.name_lines()
        self.counts["nameLines"] = sum(map(len, beside.values()))
        for text, found in sorted(self.first_parts.items()):
            beside.setdefault(fold(text), []).extend(derive.first_lines(text, found))
        current, lines = None, []
        for key, name, spelling, codes, weight in self.query(
                "SELECT key, name, spelling, codes, weight FROM wline ORDER BY key, weight DESC, apart, name, spelling"):
            if key != current:
                if lines:
                    put("form/" + current, "\n".join(lines + beside.pop(current, [])).encode())
                    summary["forms"] += 1
                current, lines = key, []
            lines.append(f"{name}\t{spelling}\t{codes}\t{weight}")
        if lines:
            put("form/" + current, "\n".join(lines + beside.pop(current, [])).encode())
            summary["forms"] += 1
        for key, others in sorted(beside.items()):
            if others:
                put("form/" + key, "\n".join(others).encode())
        for lemma in sorted(self.joins):
            put("joins/" + lemma, "\n".join(f"{p}\t{n}" for p, n in sorted(self.joins[lemma])).encode())
            summary["joins"] += 1
        for key, items in sorted(self.expression_values(verb_senses).items()):
            items.sort(key=lambda item: item["name"])
            for item in items:
                sense = {"glosses": item.pop("glosses"), "source": item.pop("source")}
                rows.execute("INSERT INTO expression VALUES(?,?)", (item["name"], dumps(sense)))
            value = encoded(items) if len(encoded(items)) <= MAX_VALUE else None
            while value is None:
                items.pop()
                self.counts["expressionsDroppedForSize"] += 1
                value = encoded(items) if len(encoded(items)) <= MAX_VALUE else None
            put("expression/" + key, value)
            summary["expressions"] += len(items)
            summary["expressionKeys"] += 1
        for old, new in sorted(self.names.older.items()):
            put(f"older/de:word/{escaped(old)}", encoded([f"de:word/{escaped(name)}" for name in new]))
        rows.executemany("INSERT INTO phrase VALUES(?,?)", self.query("SELECT name, meant FROM phrase ORDER BY rowid"))
        # Basic forms that a source calls a form (Kopfschmerzen, öfter) or another spelling (rausfinden) of a usual word.
        rows.executemany("INSERT OR IGNORE INTO lead VALUES(?,?)", self.query("""SELECT DISTINCT e.lemma, x.target FROM entry e JOIN (
            SELECT spelling, lemma AS target FROM formof UNION SELECT spelling, target FROM alt UNION SELECT name, target FROM lead) x
            ON x.spelling=e.lemma AND x.target!=e.lemma ORDER BY 1, 2"""))
        rows.executemany("INSERT INTO proper VALUES(?)", self.query("SELECT DISTINCT name FROM proper ORDER BY name"))
        rows.commit()
        rows.close()
        put("metadata", encoded({"package": PACKAGE, "release": str(self.names.release), "itemKeys": {"de:word/": "entry/"},
                                 "schema": "org.mlearn.german.lexicon", "schemaVersion": 1, "entries": entries,
                                 "sources": [{k: s[k] for k in ("file", "sha256", "license", "attribution")} for s in sources]}))
        out.commit()
        out.execute("VACUUM")
        out.close()
        summary["entries"] = entries
        summary["withoutBase"] = sorted(self.without_base - self.lead.keys())
        return summary


def main(arguments: list[str]) -> None:
    started = time.time()
    OUTPUT.mkdir(parents=True, exist_ok=True)
    sources = check_sources(json.loads(PIN_PATH.read_text()))
    work, part = OUTPUT / "lexicon.staging.sqlite", OUTPUT / "lexicon.sqlite.part"
    work.unlink(missing_ok=True)
    try:
        make(sources, work, part, started)
    finally:
        work.unlink(missing_ok=True)
        part.unlink(missing_ok=True)


def make(sources: list[dict], work: Path, part: Path, started: float) -> None:
    build = Build(work, Names.read(NAMES))
    log("staging both extracts")
    staged = staging.stage(build.db, SOURCES / GERMAN, SOURCES / ENGLISH, log)
    check_extract(sources, GERMAN, staged["de"])
    check_extract(sources, ENGLISH, staged["en"])
    build.entries()
    build.lines()
    log("lines collected")
    build.aggregate()
    build.weigh()
    log("weights done")
    build.facts()
    given = OUTPUT / "names" / NAMES.name
    build.names.write(given)
    if not NAMES.exists() or given.read_bytes() != NAMES.read_bytes():
        log("NOT FOR A RELEASE: words or meanings got names that language-plugins/german/names does not hold. `prepare-german.py release` keeps them.")
    summary = build.write(part, OUTPUT / "rows.sqlite", sources, set(report.SAMPLE_WORDS))
    size = part.stat().st_size
    if size > MAX_FILE:
        raise SystemExit(f"lexicon.sqlite would be {size} bytes, more than {MAX_FILE}")
    destination = OUTPUT / "lexicon.sqlite"
    part.replace(destination)
    digest = sha256(destination)
    build.db.close()
    report.write(OUTPUT / "lexicon-report.md", destination, {
        "sha256": digest, "size": size, "seconds": round(time.time() - started), "sources": sources,
        "staged": staged, "counts": build.counts, "merge": build.stats, "endings": build.endings, "summary": summary,
        "subtitles": SOURCES / SUBTITLES})
    log(f"lexicon.sqlite {size} bytes sha256 {digest}")
