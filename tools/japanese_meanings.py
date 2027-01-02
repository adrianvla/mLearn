"""Names that last for the meanings of Japanese words and characters. JMdict gives a meaning only a position, and that moves. What a
learner knows is kept under the name, so it must not change when somebody corrects the English.

The list (`language-plugins/japanese/names/meanings.tsv.xz`) is text packed with xz, one line each, sorted:
  <item> <name> <state> <word classes> <glosses>     state: "" is there, "-" has left the source
A name that is gone is never given to another meaning."""
import base64
import hashlib
import lzma
import re
from collections import defaultdict
from pathlib import Path

LENGTH = 6
# So much of the words must be the same, and so much more than in any other meaning, for a corrected meaning to keep its name.
ALIKE, AHEAD = 0.6, 0.2

Meaning = tuple[tuple[str, ...], tuple[str, ...]]


def words(text: str) -> set[str]:
    return set(re.findall(r"\w+", text.lower()))


def alike(a: str, b: str) -> float:
    """The share of words that two texts have in common."""
    ours, theirs = words(a), words(b)
    return 2 * len(ours & theirs) / (len(ours) + len(theirs)) if ours and theirs else 0.0


def flat(meaning: Meaning) -> tuple[str, str]:
    return tuple(" ; ".join(" ".join(one.split()) for one in part) for part in meaning)


class MeaningNames:
    def __init__(self, path: Path):
        self.old: dict[str, dict[str, tuple[str, tuple[str, str]]]] = defaultdict(dict)
        self.new: dict[str, dict[str, tuple[str, tuple[str, str]]]] = {}
        self.kept = path.read_bytes() if path.exists() else None
        if self.kept:
            for line in lzma.decompress(self.kept).decode().splitlines():
                item, name, state, classes, glosses = line.split("\t")
                self.old[item][name] = (state, (classes, glosses))

    def name(self, item: str, meanings: list[Meaning]) -> list[str]:
        """Two meanings with the same words are one meaning to the learner, so they share a name."""
        old, texts = self.old.get(item, {}), list(dict.fromkeys(map(flat, meanings)))
        by_text = {text: name for name, (_, text) in old.items()}
        found = {text: by_text[text] for text in texts if text in by_text}
        free = [name for name, (state, _) in old.items() if not state and name not in found.values()]
        rest = [text for text in texts if text not in found]
        for name in free:
            best = self.clear(old[name][1], rest)
            # It has to be the best for both, or a correction of one meaning takes the name of its neighbour.
            if best and self.clear(best, [old[one][1] for one in free]) == old[name][1]:
                found[best] = name
        used = set(old)
        for text in rest:
            if text not in found:
                found[text] = self.fresh(text, used)
                used.add(found[text])
        self.new[item] = {name: ("-", text) for name, (_, text) in old.items()} | {name: ("", text) for text, name in found.items()}
        return [found[flat(meaning)] for meaning in meanings]

    @staticmethod
    def clear(text: tuple[str, str], among: list[tuple[str, str]]) -> tuple[str, str] | None:
        """The one that is clearly the most alike, if it has the same word classes."""
        ranked = sorted(((alike(text[1], other[1]), other) for other in among if other[0] == text[0]), reverse=True)
        if not ranked or ranked[0][0] < ALIKE or len(ranked) > 1 and ranked[0][0] < ranked[1][0] + AHEAD:
            return None
        return ranked[0][1]

    @staticmethod
    def fresh(text: tuple[str, str], used: set[str]) -> str:
        digest = base64.b32encode(hashlib.sha256("\0".join(text).encode()).digest()).decode().lower()
        return next(name for length in range(LENGTH, 33) if (name := digest[:length]) not in used)

    def write(self, path: Path) -> bool:
        """Whether the repository holds every name of this build."""
        for item in self.old.keys() - self.new.keys():
            self.new[item] = {name: ("-", text) for name, (_, text) in self.old[item].items()}
        lines = ("\t".join([item, name, state, *text]) for item, names in sorted(self.new.items()) for name, (state, text) in sorted(names.items()))
        path.parent.mkdir(parents=True, exist_ok=True)
        data = lzma.compress(("\n".join(lines) + "\n").encode(), preset=9 | lzma.PRESET_EXTREME)
        path.write_bytes(data)
        return data == self.kept


def spelled_only(notes: list[str]) -> str | None:
    """"esp. 遭う when in kanji": this meaning is not written with the other spellings."""
    return next((found[1] for note in notes if (found := re.fullmatch(r"esp\. (.+) when in kanji", note))), None)


def take_out(db, pack, opened, stored) -> None:
    """Moves what words and characters mean into the pack. The dictionary keeps which meanings there are, each with its name."""
    def of_word(record: dict) -> list[dict]:
        out, seen = [], set()
        for sense in record["senses"]:
            glosses, notes = sense.pop("glosses"), sense.pop("notes", [])
            if only := spelled_only(notes):
                sense["only"] = only
            # Two meanings with the same words share a name, and a pack says each once.
            if sense["name"] not in seen:
                out.append({"anchor": sense["name"], "texts": glosses, "source": "jmdict", "notes": notes})
            seen.add(sense["name"])
        return out

    def of_character(record: dict) -> list[dict]:
        out = []
        for group in record["groups"]:
            english = [one["text"] for one in group.pop("meanings") if one["attributes"].get("m_lang", "en") == "en"]
            if "name" in group and all(one["anchor"] != group["name"] for one in out):
                out.append({"anchor": group["name"], "texts": english, "source": "kanjidic"})
        return out

    for prefix, item, meanings in (("entry/", "jmdict:", of_word), ("character/", "kanjidic:", of_character)):
        keys = [key for (key,) in db.execute("SELECT key FROM resource_entries WHERE key LIKE ?", (prefix + "%",))]
        for key in keys:
            record = opened(db.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()[0])
            pack.add(item + key.removeprefix(prefix), meanings(record))
            db.execute("UPDATE resource_entries SET value=? WHERE key=?", (stored(record), key))
