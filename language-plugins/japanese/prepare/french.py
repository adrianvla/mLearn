"""What the French Wiktionary says about Japanese words, as a dictionary pack (dictionary-packs/FORMAT.md).

Its pages of Japanese words lead. Its own French words turned round only fill a word that has no page. Nothing is translated here: a meaning is
what somebody wrote there. A word is matched with an entry of the dictionary only if its spelling, its reading and its class leave exactly one;
what fits two is left out and counted. No meaning gets an anchor, because nobody has said which English one it is."""
import gzip
import json
import re
import unicodedata
from collections import Counter, defaultdict

# Which classes of the text analyzer a page of this kind is about, and which it can be about if none of the first is there. A kind that is missing
# is about a character or a part of a word.
CLASSES = {
    "noun": ({"名詞", "代名詞"}, {"形状詞", "接尾辞", "副詞"}), "name": ({"名詞"}, set()), "num": ({"名詞"}, set()), "verb": ({"動詞"}, {"名詞"}),
    "adj": ({"形容詞", "形状詞", "連体詞"}, {"名詞"}), "adv": ({"副詞"}, {"名詞", "形状詞"}), "pron": ({"代名詞"}, {"名詞"}),
    "particle": ({"助詞", "接続助詞"}, set()), "conj": ({"接続詞"}, {"助詞", "接続助詞"}), "intj": ({"感動詞"}, {"副詞"}), "suffix": ({"接尾辞"}, {"名詞"}),
    "prefix": ({"接頭辞"}, {"名詞"}), "classifier": ({"接尾辞"}, {"名詞"}), "onomatopoeia": ({"副詞"}, {"名詞", "形状詞"}), "phrase": (set(), set()),
    "proverb": (set(), set())}
LABELS = {
    "colloquial": "colloquial", "familiar": "colloquial", "slang": "slang", "vulgar": "vulgar", "derogatory": "derogatory", "pejorative": "derogatory",
    "humorous": "humorous", "ironic": "ironic", "euphemistic": "euphemistic", "childish": "childish", "formal": "formal", "literary": "literary",
    "dated": "dated", "archaic": "archaic", "Ancient": "archaic", "obsolete": "obsolete", "historical": "historical", "rare": "rare", "regional": "regional",
    "dialectal": "dialectal", "figuratively": "figurative", "figurative": "figurative", "analogy": "figurative", "idiomatic": "idiomatic"}
FADED = {"dated", "archaic", "obsolete", "historical", "rare"}
# A sentence about the word or its page, and no meaning of it.
ABOUT = re.compile(r"(?i)^(?:variante|forme|autre (?:forme|écriture|orthographe)|orthographe|graphie|lecture|synonyme d|abréviation d|contraction d|voir |"
                   r"(?:première|deuxième|troisième) personne|forme |base |radical|kanji |sinogramme|nom de famille|prénom|(?:patronyme|nom propre)\b|\*|définition|.{0,20}(?:manquante|à préciser))")
TEXTS, EXAMPLES, NOTES, TURNED = 6, 2, 4, 3
MAX_TEXT, MAX_EXAMPLE, LONG = 300, 400, 60

KANA = dict(zip("あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわゐゑをんがぎぐげござじずぜぞだぢづでどばびぶべぼぱぴぷぺぽゔ",
                "a i u e o ka ki ku ke ko sa shi su se so ta chi tsu te to na ni nu ne no ha hi fu he ho ma mi mu me mo ya yu yo ra ri ru re ro wa i e o n "
                "ga gi gu ge go za ji zu ze zo da ji zu de do ba bi bu be bo pa pi pu pe po vu".split()))
SMALL = dict(zip("ゃゅょぁぃぅぇぉ", "ya yu yo a i u e o".split()))


def hiragana(text: str) -> str:
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in text)


def is_kana(text: str) -> bool:
    return bool(text) and all("ぁ" <= c <= "ゖ" or c == "ー" for c in hiragana(text))


def latin(kana: str) -> str:
    """A reading as it can be compared with one in Latin letters. How long a vowel is gets lost, because people write it in many ways."""
    out, double = "", False
    for c in hiragana(kana):
        if c == "っ":
            double = True
            continue
        if c in SMALL and out:
            small = SMALL[c]
            out = re.sub(r"(?:i|u|e|o)$", "", out) + (small[1:] if small[0] == "y" and out[-3:] in ("shi", "chi") or small[0] == "y" and out[-2:] == "ji" else small)
            continue
        sound = KANA.get(c, "")
        out, double = out + (sound[:1] if double else "") + sound, False
    return loose(out)


def loose(text: str) -> str:
    text = "".join(c for c in unicodedata.normalize("NFKD", text.lower()) if c.isascii() and c.isalpha())
    return re.sub(r"([aeiou])\1+", r"\1", text.replace("ou", "o").replace("ei", "e").replace("mb", "nb").replace("mp", "np").replace("mm", "nm").replace("tch", "cch"))


def outside(text: str) -> tuple[str, list[str]]:
    """A text and what stands in brackets in it."""
    notes = [" ".join(one.split()).strip(" .,;:") for one in re.findall(r"\(([^()]*)\)", text)]
    text = re.sub(r"\s+([,.])", r"\1", " ".join(re.sub(r"\([^()]*\)", " ", text).split()))
    return text, [one for one in notes if len(one) > 2 and one[0] not in "«\"“"]


def cased(text: str) -> str:
    """Every meaning begins with a capital letter there."""
    first = text.split(" ")[0]
    return text if first[1:2].isupper() or first.endswith(".") else text[:1].lower() + text[1:]


def said(gloss: str, is_name: bool = False) -> tuple[list[str], list[str]]:
    """What a gloss says, as (texts, notes): "Manger, prendre un repas." are two texts. A long one is a description and stays whole, unless it
    follows a word: "Tokyo, administrativement composé de ...". What stands behind the first sentence is a note."""
    text = unicodedata.normalize("NFC", re.sub(r"\s+", " ", gloss.replace("\u00a0", " "))).strip()
    if not text or ABOUT.match(text) or re.search(r"[{}<>|=\\]|→|https?:", text):
        return [], []
    text, notes = outside(text)
    first, *rest = [one.strip(" .,:;–—-") for one in re.split(r"(?<=\w\w)\. (?=[A-ZÀ-Ü])", text)]
    notes += [re.sub(r"(?i)^note d['’]usage\s*:?\s*", "", one) for one in rest if re.search(r"\w", one)]
    pieces = [one.strip(" .,:") for one in first.split(";")]
    if all(len(part) <= LONG // 2 for piece in pieces for part in piece.split(",")):
        pieces = [part for piece in pieces for part in re.split(r",| ou (?=\w+$)", piece)]
    elif (found := re.match(r"((?:[^\s,]+ ){0,2}[^\s,]+), (.+)", pieces[0])) and len(pieces) == 1:
        pieces, notes = [found[1]], [found[2], *notes]
    texts = [one if is_name else cased(one) for piece in pieces if re.search(r"\w", one := piece.strip(" .,:…")) and len(one.encode()) <= MAX_TEXT]
    texts = [re.sub(r"^(?:et|ou) ", "", one) for one in texts]
    return list(dict.fromkeys(texts))[:TEXTS], notes


def example(one: dict) -> dict | None:
    """A sentence with its word where the page marks it. One that marks nothing shows nothing."""
    text, means = one.get("text", ""), one.get("translation", "")
    if not means or not text or len(text.encode()) > MAX_EXAMPLE or len(means.encode()) > MAX_EXAMPLE or re.search(r"[\n\r\t]", text + means):
        return None
    if text != unicodedata.normalize("NFC", text).strip() or not one.get("bold_text_offsets"):
        return None
    places, end = [], 0
    for start, stop in one["bold_text_offsets"]:
        if not end <= start < stop <= len(text):
            return None
        places.append([len(text[:start].encode()), len(text[:stop].encode())])
        end = stop
    means = unicodedata.normalize("NFC", " ".join(means.split())).strip()
    return {"text": text, "word": places, "means": means} if means else None


class Entries:
    """The entries of the Japanese dictionary by their spelling."""

    def __init__(self, db, opened):
        self.by_form = {key[len("form/"):]: [(one["id"], hiragana(one["reading"]), frozenset(one["classes"])) for one in opened(value)]
                        for key, value in db.execute("SELECT key, value FROM resource_entries WHERE key >= 'form/' AND key < 'form0'")}
        # Those that are usually written in kana, or never in another way.
        self.in_kana = set()
        self.letters = {name for form, found in self.by_form.items() if "GREEK" in unicodedata.name(form[0], "") for name, *_ in found}
        for key, value in db.execute("SELECT key, value FROM resource_entries WHERE key >= 'entry/' AND key < 'entry0'"):
            entry = opened(value)
            if entry["senses"][0].get("kana") or all(is_kana(one["written"]) for one in entry["variants"]):
                self.in_kana.add("jmdict:" + key[len("entry/"):])

    def find(self, spelling: str, fits, classes: tuple[set[str], set[str]]) -> set[str]:
        """The entries with this spelling whose reading fits. The class decides only where there is more than one."""
        found = {(name, kinds) for name, reading, kinds in self.by_form.get(spelling, []) if fits(reading)}
        for wanted in classes if len({name for name, _ in found}) > 1 else ():
            if same := {name for name, kinds in found if kinds & wanted}:
                return same
        return {name for name, _ in found}


class French:
    def __init__(self, entries: Entries):
        self.entries, self.counts = entries, Counter()
        self.pages: dict[str, list[dict]] = defaultdict(list)
        self.turned: dict[str, list[tuple]] = defaultdict(list)

    def read(self, path) -> "French":
        with gzip.open(path, "rb") as lines:
            for line in lines:
                row = json.loads(line)
                self.page(row) if row["lang_code"] == "ja" else self.foreign(row)
        return self

    def match(self, spellings: list[str], fits, classes: tuple[set[str], set[str]], kind: str) -> str | None:
        """The one entry all spellings that the dictionary has agree on."""
        found = [names for spelling in spellings if (names := self.entries.find(spelling, fits, classes))]
        both = set.intersection(*found) if found else set()
        if len(both) > 1 and all(map(is_kana, spellings)):
            # A page that knows no other spelling is about the word that is usually written like this.
            both = both & self.entries.in_kana or both
        # 勉強する is filed under 勉強.
        if not found and any(spelling.endswith("する") and len(spelling) > 2 for spelling in spellings):
            return self.match([one.removesuffix("する") for one in spellings], lambda reading: fits(reading + "する"), ({"動詞"}, {"名詞"}), kind)
        self.counts[f"{kind}{'Matched' if len(both) == 1 else 'FitsTwo' if found else 'Unknown'}"] += 1
        return both.pop() if len(both) == 1 else None

    def page(self, row: dict) -> None:
        if row["pos"] not in CLASSES or {"surename", "given-name", "forename"} & set(row.get("tags", ())):
            self.counts["pagesOfNoWord"] += 1
            return
        meanings = []
        for sense in row["senses"]:
            if {"alt-of", "form-of", "no-gloss"} & set(sense.get("tags", ())):
                continue
            # The last gloss is the meaning itself; those before it are what it stands under.
            texts, notes = said((sense.get("glosses") or [""])[-1], row["pos"] == "name")
            if texts:
                tags = [*sense.get("tags", ()), *sense.get("raw_tags", ())]
                meanings.append({"texts": texts, "notes": notes[:NOTES], "labels": list(dict.fromkeys(LABELS[tag] for tag in tags if tag in LABELS)),
                                 "examples": [one for raw in sense.get("examples", ()) if (one := example(raw))][:EXAMPLES], "source": "fr-wiktionary"})
        if not meanings:
            self.counts["pagesWithoutMeaning"] += 1
            return
        forms = [(one["form"].strip(), set(one.get("tags", ()))) for one in row.get("forms", ()) if one.get("form")]
        readings = {hiragana(form) for form, tags in forms if {"hiragana", "katakana"} & tags and is_kana(form)}
        spellings = list(dict.fromkeys([row["word"], *(form for form, tags in forms if {"kanji", "kyujitai", "shinjitai"} & tags)]))
        if is_kana(row["word"]) and not readings:
            readings = {hiragana(row["word"])}
        item = self.match(spellings, lambda reading: not readings or reading in readings, CLASSES[row["pos"]], "pages")
        if item and "Noms des lettres grecques en japonais" in row.get("categories", ()) and item not in self.entries.letters:
            # フィー is phi there and a fee in the dictionary. The name of a letter belongs to the letter alone.
            self.counts["pagesOfAnotherLetter"] += 1
        elif item:
            self.pages[item] += meanings

    def foreign(self, row: dict) -> None:
        # No part of a word, and nobody's name.
        if row["pos"] not in CLASSES or "-" in (row["word"][0], row["word"][-1]) or re.match("Prénom|Nom de famille", row.get("pos_title", "")):
            return
        classes = CLASSES[row["pos"]]
        ours = [one for one in row["translations"] if one.get("lang_code") == "ja" and one.get("word")]
        for at, one in enumerate(ours):
            roman = loose(one.get("roman", ""))
            word = re.sub(r"[\s（(].*$", "", one["word"].strip())
            item = self.match([word], lambda reading: not roman or latin(reading) == roman, classes, "turned")
            if item:
                sense = one.get("sense", "").strip()
                several = len({other.get("sense") for other in ours}) > 1
                self.turned[item].append((at, row["word"], re.sub(r"\s+", " ", sense).strip(" .") if several else ""))

    def meanings(self, item: str) -> list[dict]:
        found = self.pages.get(item)
        if found:
            # The usual meaning stands first, and the same words are said once.
            found = sorted(found, key=lambda one: bool(FADED & set(one["labels"])))
            out = []
            for one in found:
                twin = next((other for other in out if other["texts"] == one["texts"]), None)
                if twin is None:
                    out.append(one)
                elif not twin["examples"]:
                    twin["examples"] = one["examples"]
            return out
        words: dict[str, list[tuple]] = defaultdict(list)
        for at, word, sense in self.turned.get(item, ()):
            words[word].append((at, sense))
        # A French word that leads here in several of its senses, or as its first translation, says more about it.
        order = sorted(words, key=lambda word: (-len(words[word]), min(words[word])[0], word))[:TURNED]
        out = []
        for word in order:
            notes = [sense for _, sense in sorted(words[word]) if sense and len(sense.encode()) <= MAX_TEXT]
            out.append({"texts": [word], "notes": notes[:1], "labels": [], "examples": [], "source": "fr-turned"})
        return out
