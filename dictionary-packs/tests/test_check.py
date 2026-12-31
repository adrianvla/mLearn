import json
import lzma
import re
import sqlite3
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from packs import OWN, SCHLOSS, TISCH, valid, write  # noqa: E402

CHECK, FORMAT = HERE.parent / "check.py", HERE.parent / "FORMAT.md"


def without(record: dict, field: str) -> None:
    del record[field]


def change(key: str, how) -> dict:
    entries = valid()
    how(entries[key])
    return entries


def meanings(entries: dict, key: str) -> list[dict]:
    return entries["item/" + key]["meanings"]


class Check(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def run_check(self, pack: Path, *more: str) -> tuple[int, str]:
        done = subprocess.run([sys.executable, "-I", "-B", str(CHECK), str(pack), *more], capture_output=True, text=True)
        self.assertEqual(done.stderr, "")
        return done.returncode, done.stdout

    def refused(self, entries: dict, *said: str) -> None:
        """Exactly one fault, whose sentence names these things."""
        code, out = self.run_check(write(self.folder / "pack.sqlite", entries))
        self.assertEqual((code, out.count("\n")), (1, 1), out)
        for words in said:
            self.assertIn(words, out)

    def test_a_valid_pack_passes(self):
        code, out = self.run_check(write(self.folder / "pack.sqlite", valid()))
        self.assertEqual(code, 0, out)

    def test_packed_values_are_read(self):
        entries = valid()
        entries["item/" + TISCH] = zlib.compress(json.dumps(entries["item/" + TISCH]).encode())
        code, out = self.run_check(write(self.folder / "pack.sqlite", entries))
        self.assertEqual(code, 0, out)

    def test_the_example_of_the_document_is_a_valid_pack(self):
        code = re.search(r"```python\n(.*?)```", FORMAT.read_text(encoding="utf-8"), re.S)[1]
        script, pack = self.folder / "make.py", self.folder / "example.sqlite"
        script.write_text(code, encoding="utf-8")
        subprocess.run([sys.executable, "-I", "-B", str(script), str(pack)], check=True)
        code, out = self.run_check(pack)
        self.assertEqual(code, 0, out)

    def test_metadata_must_be_whole(self):
        self.refused(change("metadata", lambda m: without(m, "license")), '"license"')
        self.refused(change("metadata", lambda m: without(m["sources"][0], "license")), "Source 1", '"license"')
        self.refused(change("metadata", lambda m: m.update(items=4)), "promises 4 items")
        self.refused(change("metadata", lambda m: m.update(schemaVersion=2)), "version 2")
        for wrong in (True, 1.0):
            self.refused(change("metadata", lambda m: m.update(schemaVersion=wrong)), '"schemaVersion"', "whole number")

    def test_limits_count_bytes(self):
        def friend(word):
            return change("item/" + SCHLOSS, lambda r: r.update(falseFriends=[{"word": word, "means": "m"}]))
        code, out = self.run_check(write(self.folder / "pack.sqlite", friend("漢" * 33)))
        self.assertEqual(code, 0, out)
        for word in ("漢" * 34, "/" * 34):
            self.refused(friend(word), SCHLOSS, "100 bytes")
        entries = valid()
        entries["item/" + OWN]["word"]["title"] = "漢" * 100
        code, out = self.run_check(write(self.folder / "pack.sqlite", entries))
        self.assertEqual(code, 0, out)
        entries["item/" + OWN]["word"]["title"] = "漢" * 134
        self.refused(entries, OWN, "400 bytes")
        entries = valid()
        meanings(entries, SCHLOSS)[0]["notes"] = ["漢" * 401]
        self.refused(entries, SCHLOSS, "1200 bytes")

    def test_a_word_name_must_have_the_right_shape(self):
        for name in ("Tisch", "de:word/a#b", "de:word/100%", "de:word/Scho\u0308n"):
            with self.subTest(name):
                entries = valid()
                entries["item/" + name] = entries.pop("item/" + TISCH)
                self.refused(entries, "is not the name of an item")

    def test_a_name_belongs_to_one_meaning(self):
        for field, name in (("name", "chateau"), ("anchor", "k7q2mx")):
            with self.subTest(field):
                entries = valid()
                for meaning in meanings(entries, SCHLOSS):
                    meaning.pop("name")
                    meaning[field] = name
                self.refused(entries, SCHLOSS, "2 meanings", name)

    def test_an_older_name_leads_to_one_meaning(self):
        entries = valid()
        meanings(entries, SCHLOSS)[1]["was"] = ["palais"]
        self.refused(entries, SCHLOSS, '"palais"', "splitFrom")
        entries = valid()
        meanings(entries, SCHLOSS)[1]["splitFrom"] = ["palais"]
        self.refused(entries, SCHLOSS, '"palais"', 'in "was" and in "splitFrom"')
        entries = valid()
        meanings(entries, SCHLOSS)[0]["was"] = ["chateau"]
        self.refused(entries, SCHLOSS, "its own name", '"chateau"')

    def test_a_meaning_must_be_complete(self):
        for how, said in (
            (lambda m: without(m, "texts"), '"texts"'),
            (lambda m: m.update(texts=[]), '"texts"'),
            (lambda m: m["texts"][0].update(text=""), '"text"'),
            (lambda m: m["texts"][0].update(text="cha\u0302teau"), "composed"),
            (lambda m: m.update(anchor="k7q2mx"), "either an anchor or a name"),
            (lambda m: m.update(source="x"), 'the source "x"'),
            (lambda m: m.update(lables=["rare"]), 'unknown field "lables"'),
            (lambda m: m.update(was=5), '5 as "was"'),
        ):
            with self.subTest(said):
                entries = valid()
                how(meanings(entries, SCHLOSS)[0])
                self.refused(entries, SCHLOSS, said)

    def test_damaged_and_huge_values(self):
        packed = zlib.compress(json.dumps(valid()["item/" + TISCH]).encode())
        for value, said in (
            (packed[:-6], "damaged packed data"),
            (packed[:9] + b"\xff\xff" + packed[11:], "damaged packed data"),
            (zlib.compress(b" " * 50_000_000), "once it is unpacked"),
            (b"[" * 16_000, "not JSON"),
            (b'{"meanings":[],"meanings":[]}', "a field twice"),
            ('{"meanings":[]}', "must be a BLOB"),
        ):
            with self.subTest(said):
                self.refused({**valid(), "item/" + TISCH: value}, TISCH, said)

    def test_the_file_must_open_in_the_app(self):
        whole = write(self.folder / "pack.sqlite", valid()).read_bytes()
        cut, wal, broken = (self.folder / name for name in ("cut.sqlite", "wal.sqlite", "broken.sqlite"))
        cut.write_bytes(whole[:3000])
        broken.write_bytes(whole.replace(b"CREATE TABLE resource_entries(", b"CREATE TABLE \x8cesource_entries("))
        db = sqlite3.connect(write(wal, valid()))
        db.execute("PRAGMA journal_mode=WAL")
        db.close()
        view = write(self.folder / "view.sqlite", valid())
        db = sqlite3.connect(view)
        db.execute("CREATE VIEW more AS SELECT 1")
        db.close()
        for path, said in ((cut, "damaged"), (broken, "damaged"), (wal, "WAL"), (view, "nothing else"), (self.folder / "none", "There is no pack")):
            with self.subTest(path.name):
                code, out = self.run_check(path)
                self.assertEqual(code, 1)
                self.assertIn(said, out)

    def test_an_own_word_can_be_found(self):
        entries = valid()
        del entries["form/znüni"]
        self.refused(entries, OWN, "form/")

    def renamed(self, was: list, leads: dict, more: dict | None = None) -> dict:
        """The own word with these older names, these keys `older/`, and more own words."""
        entries = {**valid(), **{f"older/{old}": now for old, now in leads.items()}}
        entries["item/" + OWN]["was"] = was
        for name, older in (more or {}).items():
            entries["item/" + name] = {**valid()["item/" + OWN], **({"was": older} if older else {})}
            entries["form/znüni"].append(name)
            entries["metadata"]["items"] += 1
        return entries

    def test_an_older_name_of_an_own_word_is_gone_and_leads_to_one_word(self):
        old, other = "pack:org.example.de-fr/Znueni", "pack:org.example.de-fr/Zmorge"
        code, out = self.run_check(write(self.folder / "pack.sqlite", self.renamed([old], {old: [OWN]})))
        self.assertEqual(code, 0, out)
        self.refused(self.renamed([old], {}), OWN, f"older/{old}")
        self.refused(self.renamed([old], {old: [other]}), OWN, f"older/{old}")
        unclaimed = self.renamed([old], {old: [OWN]})
        del unclaimed["item/" + OWN]["was"]
        self.refused(unclaimed, f"older/{old}", "no word gives that name")
        self.refused(self.renamed([other], {other: [OWN]}, {other: []}), OWN, "still a word of the pack")
        self.refused(self.renamed([old], {old: [OWN]}, {other: [old]}), old, "2 words")
        self.refused(self.renamed(["pack:ch.other/Z"], {"pack:ch.other/Z": [OWN]}), OWN, "no own word of this pack")

    def test_the_number_of_names_of_an_item_is_bounded(self):
        def many(count, older):
            entries = valid()
            entries["item/" + SCHLOSS]["meanings"] = [
                {"name": f"m{at}", "texts": [{"text": "a"}], "source": "me", "was": [f"o{at}-{old}" for old in range(older)]}
                for at in range(count)]
            return entries
        code, out = self.run_check(write(self.folder / "pack.sqlite", many(8, 15)))
        self.assertEqual(code, 0, out)
        self.refused(many(8, 16), SCHLOSS, "136 names")
        old = [f"pack:org.example.de-fr/Z{at}" for at in range(16)]
        entries = self.renamed(old, {name: [OWN] for name in old})
        entries["item/" + OWN]["meanings"] = many(8, 1)["item/" + SCHLOSS]["meanings"]
        for meaning in entries["item/" + OWN]["meanings"]:
            del meaning["was"]
        self.refused(entries, OWN, "136 names")

    def test_a_name_from_before_the_packs_needs_the_list_of_the_language_package(self):
        entries = change("item/" + SCHLOSS, lambda r: r["meanings"][1].update(was=["=9eb473b0b2d8"]))
        self.refused(entries, SCHLOSS, "=9eb473b0b2d8", "no list")
        entries["metadata"].update(id="org.mlearn.de-fr", items=2)
        del entries["item/" + OWN], entries["form/znüni"]
        pack = write(self.folder / "pack.sqlite", entries)
        for line, fits in (("=9eb473b0b2d8\t>serrure\t", True), ("=9eb473b0b2d8\t>chateau\t", False),
                           ("=9eb473b0b2d8\t<serrure\t", False), ("=000000000000\t>serrure\t", False)):
            with self.subTest(line):
                with lzma.open(self.folder / "de-fr.tsv.xz", "wt", encoding="utf-8") as out:
                    out.write(f"{SCHLOSS}\t{line}\n")
                code, said = self.run_check(pack, "--names", str(self.folder))
                self.assertEqual(code, 0 if fits else 1, said)
                self.assertEqual("did not record" in said, not fits)

    def test_a_pack_cannot_rename_a_word_of_the_language_package(self):
        self.refused(change("item/" + TISCH, lambda r: r.update(was=["de:word/Bank/noun/die"])), TISCH, "only that package")

    def test_anchors_are_compared_with_the_word_list(self):
        words = {"metadata": {"itemKeys": {"de:word/": "entry/"}, "release": "1"},
                 "entry/Tisch/noun/der": {"anchors": ["k7q2mx"]}}
        pack = write(self.folder / "pack.sqlite", valid())
        code, out = self.run_check(pack, "--words", str(write(self.folder / "words.sqlite", words)))
        self.assertEqual(code, 0, out)
        self.assertIn(SCHLOSS, out)
        words["entry/Tisch/noun/der"] = {"anchors": ["other"]}
        code, out = self.run_check(pack, "--words", str(write(self.folder / "words.sqlite", words)))
        self.assertEqual(code, 1)
        self.assertIn('no anchor "k7q2mx"', out)

    def test_a_pack_belongs_to_one_language_package(self):
        words = {"metadata": {"itemKeys": {"de:word/": "entry/"}, "release": "1", "package": "org.example.other"}}
        pack = write(self.folder / "pack.sqlite", valid())
        code, out = self.run_check(pack, "--words", str(write(self.folder / "words.sqlite", words)))
        self.assertEqual((code, out.count("\n")), (1, 1), out)
        self.assertIn("org.mlearn.german", out)
        self.assertIn("org.example.other", out)

    def since(self, how) -> tuple[int, str]:
        """The valid pack is the version before; `how` changes the meanings of Schloss: chateau, serrure."""
        entries = valid()
        entries["metadata"]["version"] = "1.1"
        how(meanings(entries, SCHLOSS))
        old, new = write(self.folder / "old.sqlite", valid()), write(self.folder / "new.sqlite", entries)
        return self.run_check(new, "--before", str(old))

    def test_a_new_version_may_correct_rename_divide_and_remove(self):
        def correct(found):
            found[0].update(name="palace", was=["palais", "chateau"], texts=[{"text": "château"}, {"text": "palais"}])
            found[1].update(name="verrou", splitFrom=["serrure"])
        for how in (lambda found: None, correct, lambda found: found.pop()):
            code, out = self.since(how)
            self.assertEqual(code, 0, out)

    def test_a_new_version_keeps_what_every_name_means(self):
        def exchange(field):
            def how(found):
                found[0][field], found[1][field] = found[1][field], found[0][field]
            return how

        def exchange_older(found):
            found[0].update(name="a", was=["serrure"])
            found[1].update(name="b", was=["chateau"])

        def divide(found):
            found.append({**found[1], "name": "cadenas", "notes": ["the other half"]})
            found[1].update(name="verrou", was=["serrure"])
        broken = {
            "both parts name it": divide,
            "never moves": exchange("name"),
            "never moves to": exchange_older,
            "needs \"serrure\"": lambda found: found[1].update(name="verrou"),
            "joins 2": lambda found: (found[0].update(was=["palais", "serrure"]), found.pop()),
            "cannot be given again": lambda found: (found[0].pop("was"), found[1].update(name="palais")),
            "no longer has its older name": lambda found: found[0].pop("was")}
        for said, how in broken.items():
            with self.subTest(said):
                code, out = self.since(how)
                self.assertEqual(code, 1, out)
                self.assertIn(said, out)

    def test_other_content_needs_another_version(self):
        old = str(write(self.folder / "old.sqlite", valid()))
        packed = valid()
        packed["item/" + TISCH] = zlib.compress(json.dumps(packed["item/" + TISCH]).encode())
        code, out = self.run_check(write(self.folder / "new.sqlite", packed), "--before", old)
        self.assertEqual(code, 0, out)
        for key, how in (("item/" + TISCH, lambda r: r["meanings"][0].update(notes=["n"])), ("texts", lambda t: t.update({"kind.past": "p"}))):
            code, out = self.run_check(write(self.folder / "new.sqlite", change(key, how)), "--before", old)
            self.assertEqual((code, out.count("\n")), (1, 1), out)
            self.assertIn("version of its own", out)

    def test_only_versions_of_one_pack_are_compared(self):
        other = valid()
        other["metadata"]["id"] = "org.example.other"
        pack = write(self.folder / "pack.sqlite", valid())
        code, out = self.run_check(pack, "--before", str(write(self.folder / "other.sqlite", other)))
        self.assertEqual(code, 1)
        self.assertIn("another pack", out)


if __name__ == "__main__":
    unittest.main()
