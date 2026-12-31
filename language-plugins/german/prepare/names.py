"""Names that last. A word (item) and each of its numbered German meanings (anchor) get a name once. The next build reads
the list of the last one (`names/words.tsv.xz`), keeps every name it can and leads on from the others. Rules: README,
"Names".

The list is text packed with xz, one line each, sorted:
  release <number>
  item    <item> <state> {<anchor> <state> <definition>}   state: "" is there, "-" has left the source
  older   <old name> {<name of today>}
A definition is kept as its words in small letters. One that is longer than KEPT letters is cut there and ends in ~ and a
hash of the whole, so that two with the same beginning stay apart. A word without a German definition has one anchor "="
with its first foreign meaning, which only tells two such words apart."""
import base64
import hashlib
import lzma
import re
import unicodedata
from collections import Counter, defaultdict

from fold import ARTICLES

LENGTH = 6
KEPT = 90
# How alike two definitions are when one may have come out of the other. It never makes them the same meaning.
ALIKE = 0.5
GRAMMAR = {"der", "die", "das", "pl", "sep", "insep"}
NOTHING = "="


def plain(text: str) -> str:
    """The words of a definition in small letters: ^([1]) and signs say nothing about the meaning."""
    text = unicodedata.normalize("NFC", re.sub(r"\^\([^)]*\)", "", text or "")).lower()
    return " ".join(re.findall(r"\w+", text))


def token(text: str, length: int = LENGTH) -> str:
    return base64.b32encode(hashlib.sha256(plain(text).encode()).digest()).decode().lower()[:length]


def kept(text: str) -> str:
    words = plain(text)
    return words if len(words) <= KEPT else f"{words[:KEPT].strip()} ~{token(text)}"


def alike(a: str, b: str) -> float:
    """The share of words that two kept definitions have in common."""
    ours, theirs = ({word for word in text.split() if word[0] != "~"} for text in (a, b))
    return 2 * len(ours & theirs) / (len(ours) + len(theirs)) if ours and theirs else 0.0


def says_the_same(a: str, b: str) -> bool:
    """The same words but for articles. Any other difference may be another meaning (Handlung, Ergebnis des Verlierens), and
    a wrong match says for ever that a learner knows it."""
    if "~" in a + b:
        return a == b
    ours, theirs = ([word for word in text.split() if word not in ARTICLES] for text in (a, b))
    return a == b or bool(ours) and ours == theirs


def base_of(item: str) -> str:
    """The name without the sign that tells two words with the same grammar apart."""
    parts = item.split("/")
    return "/".join(parts[:3] if len(parts) > 2 and parts[2] in GRAMMAR else parts[:2])


def word_of(item: str) -> tuple[str, str]:
    lemma, cls = item.split("/")[:2]
    return lemma, cls


def pairs(old: list[str], new: list[str]) -> dict[int, int]:
    """Which new text is which old one: the very same first."""
    found = {}
    for is_same in (str.__eq__, says_the_same):
        for at, text in enumerate(new):
            if at not in found:
                same = next((i for i, one in enumerate(old) if is_same(one, text) and i not in found.values()), None)
                if same is not None:
                    found[at] = same
    return found


class Names:
    def __init__(self):
        self.release = 0
        self.old: dict[str, dict[str, tuple[str, str]]] = {}
        self.left: set[str] = set()
        self.old_older: dict[str, list[str]] = {}
        self.of_word = defaultdict(list)
        self.items: dict[str, dict[str, tuple[str, str]]] = {}
        self.older: dict[str, list[str]] = {}
        self.split: dict[str, dict[str, list[str]]] = {}
        self.counts = Counter()

    @classmethod
    def read(cls, path) -> "Names":
        names = cls()
        if not path.exists():
            return names
        with lzma.open(path, "rt", encoding="utf-8") as lines:
            for line in lines:
                kind, *values = line.rstrip("\n").split("\t")
                if kind == "release":
                    names.release = int(values[0])
                elif kind == "older":
                    names.old_older[values[0]] = values[1:]
                else:
                    item, state, *rest = values
                    names.old[item] = {rest[i]: (rest[i + 1], rest[i + 2]) for i in range(0, len(rest), 3)}
                    names.of_word[word_of(item)].append(item)
                    if state:
                        names.left.add(item)
        return names

    def lines(self) -> list[str]:
        gone = {item for item in self.old if item not in self.items and item not in self.older}
        rows = []
        for item in sorted(gone | self.items.keys()):
            anchors = self.old[item] if item in gone else self.items[item]
            fields = [field for name, (state, text) in anchors.items() for field in (name, state, text)]
            rows.append("\t".join(["item", item, "-" if item in gone else "", *fields]))
        return rows + ["\t".join(["older", old, *new]) for old, new in sorted(self.older.items())]

    def write(self, path) -> None:
        """A new release only if a name was added, led on or lost."""
        rows = self.lines()
        before = Names()
        before.items = {item: anchors for item, anchors in self.old.items() if item not in self.left}
        before.old = {item: self.old[item] for item in self.left}
        before.older = self.old_older
        self.release += self.release == 0 or before.lines() != rows
        path.parent.mkdir(parents=True, exist_ok=True)
        with lzma.open(path, "wb", preset=9 | lzma.PRESET_EXTREME) as out:
            out.write("\n".join([f"release\t{self.release}", *rows, ""]).encode())

    def name(self, lemma: str, cls: str, entries: list[dict]) -> list[str]:
        """The names of all words of one spelling and class. An entry has `base` (its name without a mark), `grammar`
        (every gender or kind of prefix it may be named by), `plural`, `meant` (its numbered meanings) and `first`
        (its first foreign meaning). A known word keeps its name; only a newcomer gets a mark."""
        olds = self.of_word.get((lemma, cls), [])
        ours = [self.texts(entry) for entry in entries]
        theirs = {old: [text for _, text in self.old[old].values()] for old in olds}
        same = {(at, old): len(set(texts) & set(theirs[old])) for at, texts in enumerate(ours) for old in olds}

        def may_match(at: int, old: str) -> bool:
            if same[at, old]:
                return True
            if max((alike(a, b) for a in ours[at] for b in theirs[old]), default=0) >= ALIKE:
                return True
            only = sum(e["base"] == entries[at]["base"] for e in entries) == 1 == sum(base_of(o) == base_of(old) for o in olds)
            return entries[at]["base"] == base_of(old) and (only or not theirs[old])
        first = {(at, old): next((i for i, text in enumerate(ours[at]) if text in theirs[old]), 0) for at, old in same}
        order = sorted(((-same[at, old], entries[at]["base"] != base_of(old), old in self.left, first[at, old], at, old)
                        for at in range(len(entries)) for old in olds if may_match(at, old)))
        match: dict[int, str] = {}
        for *_, at, old in order:
            if at not in match and old not in match.values():
                match[at] = old
        named = {at: old for at, old in match.items() if self.still_fits(old, entries[at])}
        for base in sorted({entry["base"] for entry in entries}):
            new = [at for at, entry in enumerate(entries) if entry["base"] == base and at not in named]
            taken = any(base_of(old) == base for old in olds) or any(base_of(name) == base for name in named.values())
            plurals = [entries[at]["plural"] for at in new]
            if len(new) == 1 and not taken:
                named[new[0]] = base
            elif not taken and base.split("/")[1] == "noun" and all(plurals) and len({plural[0] for plural in plurals}) == len(plurals):
                named.update({at: f"{base}/{entries[at]['plural'][0]}" for at in new})
            else:
                for at in new:
                    first = next((one["text"] for one in entries[at]["meant"] if plain(one["text"])), entries[at]["first"])
                    named[at] = self.marked(base, first, set(named.values()))
        for at, entry in enumerate(entries):
            before = [old for old in olds if old == match.get(at)]
            for old in olds:
                owner = next((other for other, one in match.items() if one == old), None)
                if owner is None and same[at, old]:
                    before.append(old)
                elif at not in match and owner is not None and set(ours[at]) & set(theirs[old]) - set(ours[owner]):
                    before.append(old)
                    self.counts["divided"] += 1
                    self.lead(old, named[owner])
            self.define(named[at], entry.get("meant", []), entry.get("first", ""), before)
            for old in before:
                if old != named[at]:
                    self.lead(old, named[at])
        return [named[at] for at in range(len(entries))]

    @staticmethod
    def texts(entry: dict) -> list[str]:
        return [text for one in entry.get("meant", []) if (text := kept(one["text"]))] or [kept(entry["first"])] * bool(entry.get("first"))

    @staticmethod
    def still_fits(old: str, entry: dict) -> bool:
        """der Joghurt stays when das Joghurt comes first now, but a name never says a gender the word does not have."""
        parts = old.split("/")
        return len(parts) < 3 or parts[2] not in GRAMMAR or not entry["grammar"] or parts[2] in entry["grammar"]

    def marked(self, base: str, text: str, taken: set[str]) -> str:
        for length in range(LENGTH, 33):
            name = f"{base}/~{token(text, length)}"
            if name not in taken and name not in self.old and name not in self.items:
                return name
        raise ValueError(f"no free name for {base}")

    def lead(self, old: str, new: str) -> None:
        if new not in self.older.setdefault(old, []):
            self.older[old].append(new)

    def knows(self, entry: dict, beside: list[dict]) -> bool:
        """Whether a word of the list has a definition of this row that the words beside it do not have."""
        texts = {kept(one["text"]) for one in entry.get("meant", [])} - {kept(one["text"]) for word in beside for one in word.get("meant", [])} - {""}
        return any(texts & {text for _, text in self.old[old].values()} for old in self.of_word.get((entry["lemma"], entry["class"]), []))

    def define(self, item: str, meant: list[dict], first: str = "", before: list[str] | None = None) -> None:
        """Gives every numbered meaning its anchor, as the field `anchor`, and keeps the ones it had."""
        known = {}
        for old in dict.fromkeys([item, *(before or [])]):
            for anchor, (_, text) in self.old.get(old, {}).items():
                if anchor != NOTHING:
                    known.setdefault(anchor, text)
        texts = {}
        for one in meant:
            if text := kept(one["text"]):
                texts.setdefault(text, one["text"])
        olds, news = list(known), list(texts)
        found = pairs([known[anchor] for anchor in olds], news)
        given, out = {}, {}
        for at, text in enumerate(news):
            if at in found:
                anchor = olds[found[at]]
            else:
                anchor = next(name for length in range(LENGTH, 33)
                              if (name := token(texts[text], length)) not in known and name not in out)
                gone = [old for i, old in enumerate(olds) if i not in found.values()]
                origin = max(gone, key=lambda old: alike(known[old], text), default=None)
                if origin and alike(known[origin], text) >= ALIKE:
                    self.split.setdefault(item, {})[anchor] = [origin]
            given[text] = anchor
            out[anchor] = ("", text)
        for one in meant:
            if text := kept(one["text"]):
                one["anchor"] = given[text]
        for anchor in olds:
            if anchor not in out and anchor in self.old.get(item, {}):
                out[anchor] = ("-", known[anchor])
        if not out and first:
            out[NOTHING] = ("", kept(first))
        self.items[item] = out

    def settle(self, present: set[str]) -> list[str]:
        """After all words are named: leads on from names that no word has now, and returns the items that left the
        source. They keep their name and stay in the word file."""
        self.items = {item: anchors for item, anchors in self.items.items() if item in present}
        for item in present - self.items.keys():
            self.define(item, [])
        newcomers, by_lemma = defaultdict(list), defaultdict(list)
        for item in sorted(present - self.old.keys()):
            newcomers[word_of(item)].append(item)
            by_lemma[word_of(item)[0]].append(item)
        for old in sorted(self.old.keys() - present - self.older.keys()):
            theirs = {text for name, (_, text) in self.old[old].items() if name != NOTHING}
            same = [new for new in by_lemma.get(word_of(old)[0], []) if theirs & {text for _, text in self.items[new].values()}]
            alone = newcomers.get(word_of(old), [])
            if not same and len(alone) == 1 and not (theirs and any(name != NOTHING for name in self.items[alone[0]])):
                same = alone
            for new in same:
                self.lead(old, new)
        for old, new in self.old_older.items():
            for name in new:
                for now in self.older.get(name, [name]):
                    self.lead(old, now)
        self.older = {old: new for old, new in self.older.items() if new != [old]}
        return sorted(old for old in self.old if old not in present and old not in self.older)

    def anchors(self, item: str) -> list[str]:
        return [name for name, (state, _) in self.items.get(item, {}).items() if name != NOTHING and not state]
