"""Writes the dictionary packs German to French, English and Russian (dictionary-packs/FORMAT.md) from rows.sqlite, which
the build of the word file leaves behind, and from the French and Russian Wiktionary.

German Wiktionary leads, because its translations say which numbered meaning they belong to. The German pages of the
other Wiktionary confirm the order, explain, and add what is missing. Its own words turned round only fill an empty word.
Nothing here is translated: a meaning is what a source wrote."""
import json
import lzma
import re
import shutil
import sqlite3
import unicodedata
import zlib
from collections import Counter, defaultdict
from pathlib import Path

import falsefriends
import merge
from fold import escaped, fold
from glosses import EXPLAINS, GERMAN, LEFTOVER, MAX_NOTE, Gloss, Pages, clean, is_whole, key, pieces, plain_spelling, sound
from lexicon import NAMES, OUTPUT, PACKAGE, PIN_PATH, ROOT, SOURCES, SUBTITLES, log
from names import alike, kept

DATA = ROOT / "dictionary-packs/german"
LANGUAGES = {"fr": ("Allemand – français", "français"), "en": ("German – English", "English"), "ru": ("Немецкий – русский", "русский")}
# What the builder makes of a source. The day of the newest source is added, because every file with other content needs a version of its own.
VERSION = "2.0"
LICENSE = "CC-BY-SA-4.0"
MAX_MEANINGS, MAX_TEXTS, MAX_KEY, MAX_VALUE = 24, 6, 251, 16 * 1024
# A pack may say a meaning with so many texts, and keep it apart with so many notes.
ALL_TEXTS, ALL_NOTES = 12, 4
# How a part of a gloss begins that tells how the phrase is used and not what it means.
TELLS_THE_USE = re.compile(r"(?i)(?:used|said|indicat\w+|express\w+|denot\w+|introduc\w+)\b")
WIKTIONARY = {"de": "German", "en": "English", "fr": "French", "ru": "Russian"}
FADED = {"archaic", "obsolete", "dated", "historical"}
SELDOM = {"rare", "regional", "dialectal", "nonstandard"}
MARKED = {"vulgar", "slang", "derogatory", "jargon", "childish", "humorous", "ironic"}
VERBAL = {"reflexive", "transitive", "intransitive", "impersonal"}
# A note that speaks about the page or its grammar does not help to choose the meaning.
ABOUT_THE_PAGE = re.compile(r"(?i)\b(?:voir|conjonctif|factitif|inessif|sens \d|ici forme|infinitif|participe|indicatif|remplace)\b|\+$|^.{0,3}$")
# The extract keeps these words of a phrase as tags: acquiescer [de la] tête. What is left is no French.
LOST = {"de", "la", "le", "les", "un", "une", "d’", "d'", "en"}
ADDRESS = {"madame", "monsieur", "mademoiselle"}
# A word that stands only on the French side is trusted from this strength on, for a frequent word only if it is usual itself.
WEAK_LINK, FREQUENT, FEW = 0.2, 2000, 3
# A meaning that so many languages translate is neither regional, rare nor colloquial because one source alone says so.
WIDE = 10
# A word that translates only one German word says little by it: temporiser never stands before attendre.
COMMON = 2
ALIKE = ({"article", "pronoun", "determiner", "numeral"}, {"determiner", "numeral", "adjective"}, {"adjective", "adverb"},
         {"adverb", "particle", "conjunction", "interjection"}, {"adverb", "preposition"}, {"contraction", "preposition"})
# The spelling under which the Wiktionaries explain a word of the closed list.
FILED_AS = {"alle": "all", "solcher": "solch", "mancher": "manch", "anderer": "andere"}
# Translations that are only said elsewhere: courriel (Canada) never stands before e-mail, nor fraunceiz (Gallo) beside français.
ELSEWHERE = re.compile(r"(?i)canad|kanada|québec|quebec|belgi|louisiana|[ak]c?k?adi|prinz-edward|luxemb|archaic|outdated|obsolete|rare|regional|dialect|selten|veralte|landschaftl|mundart|"
                       r"\bgallo\b|normand|normann|walloni|neubraunschweig|neuschottland|neufundland|magdalenen|gaspé|kap-breton|haiti|kongo|burundi|ruanda|elfenbein|zentralafrik|"
                       r"madagask|neukaledoni|réunion|antillen|saint-pierre|bas-maine|(?:nord|süd)frankreich|els(?:ass|aß)|lothring")
# Switzerland is not elsewhere for a class in Switzerland: nonante (Swiss Standard German, Belgien) stays.
HERE = re.compile(r"(?i)schweiz|swiss")
MAX_EXPLANATION, CLAUSE = 80, re.compile(r"[,;] | — | qui ")
KINDS_OF_NAMES = {"patronyme", "prénom", "ville", "commune"}
# An elision before a consonant is written speech: d’la s’cousse.
SWALLOWED = re.compile(r"(?i)\b[cdjlmst]['’](?=[bcdfgjklmnpqrstvwxz])")
# What is true of ich is false of mir, which leads to the same word: première personne du singulier au nominatif.
ONE_FORM = re.compile(r"(?i)nominati|accusati|dati[fv]|g[ée]niti[fv]|personne du (?:singulier|pluriel)|(?:именительн|дательн|винительн|родительн)")
SPOKEN = re.compile(r"(?i)colloquial|slang|vulgar|umgangs")
CYRILLIC = dict(zip("абвгдеёжзийклмнопрстуфхцчшщъыьэюя",
                    "a b v g d e e zh z i j k l m n o p r s t u f kh ts ch sh shch  y  e yu ya".split(" ")))


def fits(item: str, page: str) -> bool:
    """Whether a page of this class can explain the word. The Wiktionaries file small words under different classes."""
    return item == page or any({item, page} <= group for group in ALIKE)


def slug(text: str) -> str:
    text = "".join(CYRILLIC.get(c, c) for c in key(text, "ru") if c != "ё")
    text = unicodedata.normalize("NFKD", text.replace("œ", "oe").replace("æ", "ae").replace("ß", "ss"))
    words = re.findall(r"[a-z0-9]+", text.encode("ascii", "ignore").decode().lower())
    out = ""
    for word in words:
        if len(out) + len(word) > 24:
            break
        out = f"{out}-{word}".strip("-")
    return out or (words[0][:24] if words else "m")


class Meaning:
    def __init__(self, texts: list[str], source: str, anchor: str | None = None, labels=(), regions=(), notes=(), asks=()):
        self.texts, self.source, self.anchor = texts, source, anchor
        self.labels, self.regions, self.notes, self.asks = list(labels), list(regions), list(notes), list(asks)
        self.name: str | None = None
        self.was: list[str] = []
        self.split: list[str] = []
        self.score = 0.0
        self.languages = 0
        self.borrowed = False
        # Anchors that a reader took back or that were not certain.
        self.given_up: list[str] = []
        # The source gives its first word at several definitions, so the word does not tell which one is meant.
        self.shared = False
        self.written: dict[str, dict] = {}
        # The texts under which an older build may know this meaning.
        self.known_as = [known_text(texts)]
        # Those of a wider or narrower one that is shown together with this one now.
        self.took_in: list[str] = []

    def copy(self, notes: list[str]) -> "Meaning":
        """The same meaning at another word, where it has a name of its own."""
        copy = Meaning(self.texts, self.source, None, self.labels, self.regions, notes)
        copy.written, copy.borrowed = self.written, True
        return copy

    def say_one_thing_each(self) -> None:
        """Only what a source wrote into one gloss is taken apart. The notes it had come first."""
        if not any(";" in text for text in self.texts):
            return
        said = [apart(text) if ";" in text else ([text], []) for text in self.texts]
        self.texts = list(dict.fromkeys(text for texts, _ in said for text in texts))[:ALL_TEXTS]
        self.notes = list(dict.fromkeys([*self.notes, *(note for _, notes in said for note in notes)]))[:ALL_NOTES]

    def record(self) -> dict:
        out = {"name": self.name, **({"anchor": self.anchor} if self.anchor else {})}
        written = [self.written.get(text, {"text": text}) for text in self.texts]
        out["texts"] = [one for at, one in enumerate(written) if one not in written[:at]]
        out["source"] = self.source
        for field, value in (("labels", self.labels), ("regions", self.regions), ("asks", self.asks), ("notes", self.notes),
                             ("was", self.was), ("splitFrom", self.split)):
            if value:
                out[field] = (sorted(set(value)) if field in ("was", "splitFrom") else list(dict.fromkeys(value)))[:16 if field in ("was", "splitFrom") else 4 if field == "notes" else 8]
        return out


def apart(text: str) -> tuple[list[str], list[str]]:
    """The separate things a gloss says, as (texts, notes): peanuts; a low, minuscule price are two texts. What tells how a phrase is
    used is a note, and so is a remark in brackets that says several things itself."""
    parts, notes, depth, opened_at = [""], [], 0, 0
    for letter in text:
        if letter in "([":
            opened_at = opened_at if depth else len(parts[-1])
            depth += 1
        if letter == ";" and depth == 0:
            parts.append("")
            continue
        parts[-1] += letter
        if letter in ")]" and depth:
            depth -= 1
            if depth == 0 and ";" in parts[-1][opened_at:]:
                notes.append(" ".join(parts[-1][opened_at + 1:-1].split()))
                parts[-1] = parts[-1][:opened_at]
    texts = []
    for part in parts:
        part = re.sub(r"\s+([,.!?])", r"\1", " ".join(part.split()))
        # What is left of a bracket that was never closed.
        texts += [one for one in (piece.strip() for piece in part.split(";")) if re.search(r"\w", one)]
    uses = [one for one in texts if TELLS_THE_USE.match(one)]
    if len(uses) == len(texts):
        uses = uses[1:]
    return [one for one in texts if one not in uses], uses + notes


def literal(text: str) -> str:
    """For the rows of a reader: du tout is not tout, and un peu is not peu."""
    return text.lower().replace("’", "'")


def known_text(texts: list[str]) -> str:
    return kept(" ".join(texts))


def asks_codes(asks: list[dict]) -> list[str]:
    codes = ("+".join(["sich"] * bool(ask.get("reflexive")) + [ask[k] for k in ("preposition", "case") if ask.get(k)]) for ask in asks)
    return [code for code in dict.fromkeys(codes) if code]


class Own:
    """The names of the meanings of one pack, kept from build to build like those of the words. A name without a state is in
    use, `>x` is called x now, `<x` was joined into x, and `-` is gone; none is ever given to another meaning. The text finds the
    meaning again, so a name that leads on needs none, and one that the name itself spells is left out. An anchor has no part in
    it: whether two packs mean the same can be corrected, and the name stays."""

    def __init__(self, path: Path, older: dict[str, list[str]]):
        self.old: dict[str, dict[str, tuple[str, str]]] = defaultdict(dict)
        self.new: dict[str, dict[str, tuple[str, str]]] = {}
        if path.exists():
            with lzma.open(path, "rt", encoding="utf-8") as lines:
                for line in lines:
                    item, name, state, text = line.rstrip("\n").split("\t")
                    text = text or (name.replace("-", " ") if state in ("", "-") else "")
                    for now in older.get(item, [item]):
                        self.old[now].setdefault(name, (state, text))

    def name(self, item: str, meanings: list[Meaning]) -> None:
        old, found, parted = self.old.get(item, {}), {}, {}
        waiting = {name: text for name, (state, text) in old.items() if state in ("", "-")}
        for name, text in waiting.items():
            # Two meanings with one text: the name belongs to the one it was made for.
            same_text = [m for m in meanings if text in m.known_as and m not in found.values()]
            if same_text:
                found[name] = min(same_text, key=lambda m: slug(m.texts[0]) != re.sub(r"-\d+$", "", name))
        for name, text in waiting.items():
            if name not in found and (one := next((m for m in meanings if text in m.took_in), None)):
                parted[name] = one
        rest = [m for m in meanings if m not in found.values()]
        for name, text in waiting.items():
            if name in found or name in parted or old[name][0] == "-":
                continue
            ranked = sorted(((max(alike(text, known) for known in m.known_as), -at) for at, m in enumerate(rest)), reverse=True)
            if ranked and ranked[0][0] >= 0.6 and (len(ranked) == 1 or ranked[0][0] >= ranked[1][0] + 0.2):
                best = rest[-ranked[0][1]]
                if best not in found.values():
                    # Other words may be another meaning: only the same ones in another order keep the name.
                    same = any(set(text.split()) == set(known.split()) for known in best.known_as)
                    (found if same else parted)[name] = best
        for name, text in waiting.items():
            # A twin that is gone for now leaves its name behind, and finds it again when it comes back.
            if name not in found and name not in parted and not any(text in m.known_as for m in meanings):
                self.lead(name, text, old[name][0], meanings, found, parted)
        used, out = set(old), {}
        for meaning in meanings:
            olds = [name for name, m in found.items() if m is meaning]
            meaning.name = olds[0] if olds else self.fresh(meaning, used)
            used.add(meaning.name)
            out[meaning.name] = ("", meaning.known_as[0])
            before = olds[1:]
            meaning.was += before if len(before) == 1 else []
            meaning.split += before if len(before) > 1 else []
            for name in (name for name, m in parted.items() if m is meaning):
                meaning.split.append(name)
                out[name] = (f"<{meaning.name}", "")
            for name in before:
                out[name] = ((">" if len(before) == 1 else "<") + meaning.name, "")
            for name, (state, _) in old.items():
                if state[:1] in ("<", ">") and meaning.name in (state[1:], out.get(state[1:], ("",))[0][1:]):
                    joined = "<" in state[0] + out.get(state[1:], ("",))[0][:1]
                    (meaning.split if joined else meaning.was).append(name)
                    out[name] = (("<" if joined else ">") + meaning.name, "")
        for name, (state, text) in old.items():
            out.setdefault(name, (state if state[:1] in ("<", ">") else "-", text))
        if out:
            self.new[item] = out

    @staticmethod
    def fresh(meaning: Meaning, used: set[str]) -> str:
        base, number = slug(meaning.texts[0]), 1
        name = base
        while name in used:
            number += 1
            name = f"{base}-{number}"
        return name

    @staticmethod
    def lead(name: str, text: str, state: str, meanings: list[Meaning], found: dict[str, Meaning], parted: dict[str, Meaning]) -> None:
        """Where a name leads whose meaning has other words now. entretenir, le soigner transitif is still entretenir without the
        rest. With more words, or beside a meaning that has a name already, who knew the old one does not know all of the new."""
        def base(one: str) -> str:
            return re.sub(r"-\d+$", "", one)

        def share(meaning: Meaning) -> float:
            return sum(f" {kept(one)} " in f" {text} " for one in meaning.texts) / len(meaning.texts)
        best = max(meanings, key=lambda meaning: (share(meaning) > 0, slug(meaning.texts[0]) == base(name), share(meaning)))
        if not share(best):
            return
        names = [one for one, meaning in found.items() if meaning is best]
        same = share(best) == 1 and slug(best.texts[0]) == base(name)
        (found if same and (not names or state == "-" and all(base(one) == base(name) for one in names)) else parted)[name] = best

    def unkept(self) -> int:
        """How many names this build gave that no list holds yet. The next build may give others."""
        return sum(name not in self.old.get(item, {}) for item, names in self.new.items() for name in names)

    def write(self, path: Path) -> None:
        for item in self.old.keys() - self.new.keys():
            self.new[item] = {name: (state or "-", text) for name, (state, text) in self.old[item].items()}
        path.parent.mkdir(parents=True, exist_ok=True)
        with lzma.open(path, "wb", preset=9 | lzma.PRESET_EXTREME) as out:
            for item in sorted(self.new):
                for name, (state, text) in sorted(self.new[item].items()):
                    text = "" if text == name.replace("-", " ") else text
                    out.write(f"{item}\t{name}\t{state}\t{text}\n".encode())


class Words:
    """The words of rows.sqlite with their numbered meanings."""

    def __init__(self, path: Path):
        db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
        self.entries, self.weight, self.german = {}, {}, set()
        self.of_lemma = defaultdict(list)
        for name, lemma, cls, weight, german, data in db.execute("SELECT * FROM word ORDER BY name"):
            self.entries[name] = {"lemma": lemma, "class": cls, **json.loads(data)}
            self.weight[name] = weight
            self.of_lemma[lemma].append(name)
            if german:
                self.german.add(name)
        self.expressions = {name: json.loads(data) for name, data in db.execute("SELECT * FROM expression ORDER BY name")}
        self.phrases = defaultdict(list)
        for name, data in db.execute("SELECT * FROM phrase ORDER BY rowid"):
            self.phrases[name] += json.loads(data)
        self.leads = defaultdict(list)
        for name, target in db.execute("SELECT * FROM lead ORDER BY name, target"):
            self.leads[name].append(target)
        self.proper = {name for (name,) in db.execute("SELECT * FROM proper")}
        db.close()


class Pack:
    def __init__(self, language: str, words: Words, pages: dict[str, Pages], own: Own):
        self.language, self.words, self.pages, self.own = language, words, pages, own
        self.records: dict[str, list[Meaning]] = {}
        self.friends: dict[str, list[dict]] = {}
        self.counts = Counter()
        self.written = pages[language].written if language in pages else set()
        self.gender, self.tagged = defaultdict(set), Counter()
        self.coarse = pages[language].coarse if language in pages else {}
        self.behind: dict[str, int] = {}
        # French word -> how many meanings of both dictionaries use it, and the known words by their sound.
        self.used, self.sounds = Counter(), defaultdict(set)
        if language in pages:
            self.count_behind()
        if language == "fr":
            self.know_genders()
            self.know_spellings()
        # Anchors that a reader took back, because the source put the text at the wrong definition: Humor is no humeur.
        self.taken_back = {(item, anchor): text for item, anchor, text, _ in table(DATA / f"{language}-anchors.tsv")}
        self.spelling = {text: verdict for text, verdict, _ in table(DATA / f"{language}-spelling.tsv")}
        texts = DATA / f"{language}-texts.json"
        self.said = json.loads(texts.read_text(encoding="utf-8")) if texts.exists() else {}

    def count_behind(self) -> None:
        """How many German words the French or Russian side translates with a word."""
        behind = defaultdict(set)
        for lemma, rows in self.pages[self.language].page.items():
            for text in (word for row in rows for one in row[2] if not one.explains for word in one.words):
                behind[key(text, self.language)].add(lemma)
        for lemma, rows in self.pages[self.language].turned.items():
            for _, word, _, _ in rows:
                behind[key(word, self.language)].add(lemma)
        self.behind = {word: len(lemmas) for word, lemmas in behind.items()}

    def know_genders(self) -> None:
        for entry in self.words.entries.values():
            for one in entry.get("meant", []):
                for word, _, tags in one.get("fr", []):
                    if entry["class"] == "noun" and "plural" not in tags:
                        self.tagged[clean(word)] += bool({"masculine", "feminine"} & set(tags))
                        self.gender[clean(word)] |= {short for tag, short in (("masculine", "m"), ("feminine", "f")) if tag in tags}
        for word, genders in self.pages["fr"].gender.items():
            if genders:
                self.gender[word] = set(genders)

    def know_spellings(self) -> None:
        for word in self.written:
            if word[:1].islower():
                self.sounds[sound(key(word, "fr"))].add(key(word, "fr"))
        for entry in self.words.entries.values():
            for one in entry.get("meant", []):
                self.used.update({key(text, "fr") for word, *_ in one.get("fr", []) for text in pieces(word)})
        for rows in self.pages["fr"].page.values():
            self.used.update(key(word, "fr") for row in rows for one in row[2] if not one.explains for word in one.words)

        for word, times in self.used.items():
            if times >= FEW and word[:1].islower():
                self.sounds[sound(word)].add(word)

    def right_spelling(self, text: str) -> set[str]:
        """être for etre, attraper for attrapper, au-dessus for au dessus: no French page has the text, and a word that sounds the
        same is used far more often. That no page has it is not enough: assentiment and expérimentation are missing there too."""
        ours = key(text, "fr")
        if self.language != "fr" or text in self.written or ours in self.written:
            return set()
        return {one for one in self.sounds.get(sound(ours), ()) if plain_spelling(one) != plain_spelling(ours) and self.used[one] > 2 * self.used[ours]}

    def misspelt(self, text: str) -> bool:
        if verdict := self.spelling.get(text):
            return verdict == "wrong"
        return self.language == "fr" and bool(SWALLOWED.search(text) or self.right_spelling(text))

    def translated(self, one: dict, sure: bool, on_page=()) -> tuple[list[str], dict[str, set[str]], dict[str, int]]:
        """The translations of a numbered meaning as single words, those said everywhere first, the tags of each word that was
        written alone (in "paragraphe, partie" nobody knows whose gender the tag is), and how far away the others are said."""
        found, alone, together = {}, {}, set()
        for word, is_sure, tags in one.get(self.language, []):
            if is_sure != sure or self.language == "fr" and " " in word and LOST & set(tags):
                continue
            said_together = pieces(LEFTOVER.sub("", re.sub(r"\([^()]*\)", " ", word)))
            for text in said_together:
                text = clean(re.sub(r" (?:[mfn]|pl)\.?$", "", text))
                if text and len(text) <= 200 and is_whole(text) and not (" " in text and GERMAN.search(text) and self.language != "en") and re.search(r"\w", text) and (self.language != "ru" or re.search("[а-яё]", text, re.I)):
                    found.setdefault(text, set()).update(tags)
                    alone.setdefault(text, set()).update(tags if len(said_together) == 1 else ())
                    # "bus, baby-car" (Neukaledonien): the tag stands behind the last one and may be true of it alone.
                    if text != clean(said_together[-1]):
                        together.add(text)

        def rank(text: str) -> int:
            said = " ".join(found[text])
            if ELSEWHERE.search(said):
                return 1 if HERE.search(said) else 2 if text in together else 3
            return 1 if SPOKEN.search(said) else 0
        texts = sorted(found, key=rank)
        if texts and (best := rank(texts[0])) < 3:
            # Nobody knows whether "bus, baby-car" is said everywhere. Then car (Réunion) stays, because the page of Bus has it too.
            texts = [text for text in texts if rank(text) <= max(1, best) or best == 2 and key(text, self.language) in on_page]
        far = {text: rank(text) for text in texts if ELSEWHERE.search(" ".join(found[text]))}
        return [text for text in texts if text[-1:] != "e" or text[:-1] not in texts], alone, far

    def whole_verb(self, text: str, tags: set[str], page: list[tuple[int, str]], german: list[str], turned: dict) -> str:
        """se battre and être assis: the extract keeps the small word as a tag or loses it. Then the page of the German word
        tells, if it knows the verb only with it. For se that must be its first meaning, or this one is reflexive in German:
        entfernen is éloigner, although a later meaning is s'éloigner."""
        if re.match(r"(?i)(?:se |s['’]|être )", text):
            return text
        said = [(at, re.match(r"(?i)(?:se |s['’]|être )", word)) for at, word in page if key(word, "fr") == key(text, "fr")]
        reflexive = "reflexive" in german
        seen = [found for _, found in said if found]
        small = seen[0][0].lower() if seen and (reflexive or len(seen) == len(said)) else ""
        if small != "être " and not reflexive and small and (said[0][0] or "transitive" in german and key(text, "fr") in turned):
            small = ""
        if tags & {"reflexive", "se", "s'", "s’"}:
            starts = re.match(r"(?i)h?[aeiouyàâéèêëîïôûœ]", text) and not (text[0] == "h" and self.pages["fr"].breaks.get(text.split()[0]))
            small = "s'" if starts else "se "
        elif "être" in tags:
            small = "être "
        self.counts["smallWordBack"] += bool(small)
        return small + text

    def cased(self, text: str, is_name: bool) -> str:
        """French pages begin every meaning with a capital letter."""
        lower = text[:1].lower() + text[1:]
        if self.language != "fr" or is_name or text[1:2].isupper() or text in self.written and lower not in self.written:
            return text
        return lower

    def french(self, text: str, tags: set[str], german_gender: list[str] | None = None) -> dict:
        """A French noun with its article: la table, l'école (f)."""
        if found := re.match(r"^(?:(le|la|les) |(l)['’] ?)(.+)$", text):
            return {"text": found[3], "article": found[1] or "l'"}
        genders = {short for tag, short in (("masculine", "m"), ("feminine", "f")) if tag in tags}
        known = self.gender.get(text, set())
        # The sources disagree (partie), or the word looks like a plural that no source knows (retrouvailles): no article.
        genders = known if len(genders) != 1 else genders & known if known else genders
        ends_as_plural = text[-1:] in ("s", "x", "z")
        if ("plural" in tags or text in self.pages["fr"].plural) and ends_as_plural:
            return {"text": text, "article": "les", **({"gender": f"{min(genders)} pl"} if len(genders) == 1 else {})}
        if len(known) == 2 and len(genders) != 1 and german_gender == ["der"] and self.coarse.get(key(text, "fr")) != "vulgar":
            # le professeur, le partenaire: French has one word for both, and the German word is a man. Not putain, a mere call.
            genders = {"m"}
        if len(genders) != 1 or text[:1].isupper() or "plural" in tags or text in ADDRESS:
            return {"text": text}
        gender = min(genders)
        if ends_as_plural and self.tagged[text] < 2 and (text not in self.written or text[:-1] in self.written and text not in self.pages["fr"].unchanging):
            return {"text": text, "gender": gender}
        first = unicodedata.normalize("NFKD", text[0].replace("œ", "o")).lower()[0]
        if first == "h":
            breaks = self.pages["fr"].breaks.get(re.split(r"[ ’']", text)[0])
            if breaks is None:
                return {"text": text, "gender": gender}
            first = "k" if breaks else "o"
        if first in "aeiou" and text not in ("ouistiti", "oui", "onze", "onzième", "uhlan"):
            return {"text": text, "article": "l'", "gender": gender}
        return {"text": text, "article": "le" if gender == "m" else "la"}

    def rows_of(self, item: str) -> list[tuple]:
        """The pages that explain this word: the same class if there is one, and the same gender if a page tells it."""
        return self.page_rows(self.language, item)

    def page_rows(self, language: str, item: str) -> list[tuple]:
        entry = self.words.entries[item]
        pages = self.pages[language].page.get(entry["lemma"], [])
        if entry["class"] in ("determiner", "pronoun"):
            pages = pages + self.pages[language].page.get(FILED_AS.get(entry["lemma"], ""), [])
        rows = [row for row in pages if row[0] == entry["class"]]
        if not any(not FADED & set(one.labels) for row in rows for one in row[2]):
            rows += [row for row in pages if row[0] != entry["class"] and fits(entry["class"], row[0])]
        genders = entry.get("gender", [])
        twins = [other for other in self.words.of_lemma[entry["lemma"]] if self.words.entries[other]["class"] == entry["class"]]
        if genders and len(twins) > 1:
            rows = [row for row in rows if not row[1] or set(row[1]) & set(genders)]
        # das Franken is a region and der Franken is money. The page of a name helps against its gender only if there is no other.
        return [row for row in rows if not (row[3] and row[1] and genders and not set(row[1]) & set(genders))] or rows

    def is_alone(self, item: str) -> bool:
        """No second word with this spelling, class and gender, to which a page could belong as well."""
        entry = self.words.entries[item]
        twins = [other for other in self.words.of_lemma[entry["lemma"]] if other != item and self.words.entries[other]["class"] == entry["class"]
                 and not self.words.entries[other].get("variantOf")]
        genders = set(entry.get("gender", []))
        return not any(not genders or genders & set(self.words.entries[other].get("gender", [])) for other in twins)

    def order_elsewhere(self, item: str, meant: list[dict]) -> list[float]:
        """How early the pages of the English, French and Russian Wiktionary name each numbered meaning, 0 to 1: each
        is found by its own translations into that language."""
        entry = self.words.entries[item]
        ranked = {"en": [[key(piece, "en") for text in sense["glosses"] for piece in pieces(re.sub(r"\([^)]*\)|\[[^\]]*\]", "", text))]
                         for sense in entry.get("senses", []) if sense.get("source") == "en"]}
        for language in ("fr", "ru"):
            ranked[language] = [[key(word, language) for word in one.words] for row in self.page_rows(language, item) for one in row[2]]
        out = []
        for one in meant:
            votes, asked = 0.0, 0
            for language, senses in ranked.items():
                if not senses:
                    continue
                ours = {key(clean(word), language) for word, *_ in one.get(language, [])}
                at = next((i for i, sense in enumerate(senses) if ours & set(sense)), None)
                asked += 1
                votes += 0 if at is None else 1 / (1 + at)
            out.append(votes / asked if asked else 0.0)
        return out

    def meanings(self, item: str) -> list[Meaning]:
        entry = self.words.entries[item]
        meant = entry.get("meant", [])
        found: list[Meaning] = []
        most = max((one.get("languages", 0) for one in meant), default=0) or 1
        elsewhere = self.order_elsewhere(item, meant)
        page = [(one, row[3]) for row in self.rows_of(item) for one in row[2]] if self.language in self.pages else []
        page = [(common, False) if is_name and (common := self.no_name(one, entry["lemma"])) else (one, is_name) for one, is_name in page]
        if entry["class"] == "contraction":
            page = [(one, is_name) for one, is_name in page if one.contracts]
        said = [(at, word) for at, (gloss, _) in enumerate(page) for word in gloss.words]
        page_first = {}
        for at, (one, _) in enumerate(page):
            for place, word in enumerate(one.words):
                page_first.setdefault(key(word, self.language), (at, place))
        turned = self.turned_words(entry)
        said_of: dict[Meaning, list[set[str]]] = defaultdict(list)
        uses = Counter(word for one, _ in page for word in {self.exact(word) for word in one.words})
        for at, one in enumerate(meant):
            for sure in (True, False):
                texts, tags, far = self.translated(one, sure, page_first)
                if not texts:
                    continue
                if self.language == "fr" and entry["class"] == "verb":
                    texts = list(dict.fromkeys(self.whole_verb(text, tags.get(text, set()), said, one["tags"], turned) for text in texts))
                # foehn is said in Switzerland and stays behind sèche-cheveux, whatever the other sources name first.
                texts = sorted(self.best_first(texts, page_first, turned), key=lambda text: far.get(text, 0))
                anchor = self.anchor_of(item, one) if sure else None
                if anchor and (same := next((m for m in found if m.anchor == anchor), None)):
                    same.texts = list(dict.fromkeys(same.texts + texts))[:MAX_TEXTS]
                    continue
                meaning = Meaning(texts[:MAX_TEXTS], "de-wiktionary", anchor, one["tags"], one["region"])
                meaning.score = (1 / (1 + at) + 2 * elsewhere[at] + 1.5 * one["languages"] / most
                                 + 0.5 * max(min(1.0, turned.get(key(text, self.language), 0.0)) for text in texts))
                meaning.languages = one["languages"]
                meaning.given_up = [one["anchor"]] if sure and not anchor and one.get("anchor") else []
                self.write_texts(meaning, entry, tags)
                found.append(meaning)
        for at, (one, is_name) in enumerate(page):
            keys = {self.exact(word) for word in one.words}
            same = max(found, key=lambda m: len(keys & {self.exact(text) for text in m.texts}), default=None)
            if same and keys & {self.exact(text) for text in same.texts}:
                same.score += 0.6 / (1 + at)
                main = self.exact(same.texts[0])
                notes = [note for note in one.notes if not ABOUT_THE_PAGE.search(note)]
                # tomber (mourir au combat) is one use of several: its note is false for the others.
                if notes and not same.notes and same.source == "de-wiktionary" and main in keys and uses[main] == 1:
                    same.notes, same.source = notes, f"de-{self.language}-wikt"
                if main in keys:
                    said_of[same].append(set(one.labels) - FADED - SELDOM)
                    # Nachricht is nouvelle on its page and on the page of nouvelle: said twice, so it stands beside information.
                    shown = {self.exact(text) for m in found for text in m.texts}
                    more = [self.cased(word, is_name) for word in one.words if turned.get(self.cased(word, is_name)) and self.exact(word) not in shown]
                    if more and same.source in ("de-wiktionary", f"de-{self.language}-wikt") and len(same.texts) < MAX_TEXTS:
                        same.source = f"de-{self.language}-wikt"
                        same.texts = (same.texts + more)[:MAX_TEXTS]
                        self.write_texts(same, entry, {})
                continue
            if one.explains or not self.is_alone(item) or is_name and (found or any(not name for _, name in page)):
                continue
            meaning = Meaning([self.cased(word, is_name) for word in one.words][:MAX_TEXTS], f"{self.language}-wiktionary",
                              None, one.labels, one.regions, one.notes)
            meaning.score = 1.8 / (1 + at)
            self.write_texts(meaning, entry, {})
            found.append(meaning)
        english = [set(sense.get("tags", [])) for sense in entry.get("senses", []) if sense.get("source") == "en"]
        for meaning, said in said_of.items():
            labels = set.intersection(*said)
            # Auto is short for something, not colloquial: neither of the other sources says so of any meaning.
            for label in ("colloquial", "regional", "rare") if meaning.languages >= WIDE else ():
                if label in meaning.labels and english and not any(label in one for one in [*said, *english]):
                    meaning.labels.remove(label)
            meaning.labels += sorted(labels - set(meaning.labels) - (VERBAL if VERBAL & set(meaning.labels) else set()))
        if self.language == "en":
            found = self.with_english(item, entry, found)
        if not found and self.is_alone(item) and (turned := self.trusted(item, turned)):
            best = sorted(turned, key=lambda word: (-turned[word], word))[:3]
            meaning = Meaning([word for word in best if turned[word] >= turned[best[0]] / 2], f"{self.language}-turned")
            self.write_texts(meaning, entry, {})
            meaning.notes = [one.words[0] for one, _ in page if one.explains and len(one.words[0]) <= MAX_NOTE][:1]
            found.append(meaning)
        self.counts["onlyExplained"] += not found and any(one.explains and not one.says for one, _ in page)
        if self.is_alone(item) and (not found or found[0].source.endswith("turned")):
            found += [Meaning([self.cased(one.words[0], is_name)], f"{self.language}-wiktionary", None, one.labels, one.regions, one.notes)
                      for one, is_name in page if one.explains and one.says]
        if entry["class"] == "numeral" and found:
            # huit heures and âgé de vingt ans are uses of the number and no meanings: halb acht is not 8:30.
            number = set(found[0].texts[0].split())
            found = [meaning for meaning in found if not number < set(meaning.texts[0].split())]
        for meaning in found:
            self.keep_good_texts(meaning, entry)
        for meaning in [one for one in found if len(one.texts) == 1]:
            # attrapper alone is no second meaning beside attraper.
            right = self.right_spelling(meaning.texts[0])
            if right and (beside := next((m for m in found if right & {key(text, "fr") for text in m.texts}), None)):
                beside.took_in += meaning.known_as + meaning.took_in
                found.remove(meaning)
        for meaning in found:
            # Spital is old in Germany and the usual word in Switzerland, where English Wiktionary knows it without that label.
            if FADED & set(meaning.labels) and any(set(meaning.regions) & set(sense.get("region", [])) and not FADED & set(sense.get("tags", []))
                                                   for sense in entry.get("senses", []) if sense.get("source") == "en"):
                meaning.labels = [label for label in meaning.labels if label not in FADED]
            if not (MARKED | {"colloquial"}) & set(meaning.labels) and all(self.coarse.get(key(text, self.language)) for text in meaning.texts):
                meaning.labels.append(self.coarse[key(meaning.texts[0], self.language)])
            meaning.score -= self.disfavour(meaning)
            if entry["class"] in ("pronoun", "article", "determiner"):
                meaning.notes = [note for note in meaning.notes if not ONE_FORM.search(note)]
        found.sort(key=lambda m: -m.score)
        if item == "der/article" and found and self.language in self.pages:
            self.add_forms(found[0])
        given = Counter(word for one in meant for word in {self.exact(clean(text)) for said, *_ in one.get(self.language, []) for text in pieces(said)})
        for meaning in found:
            meaning.shared = given[self.exact(meaning.texts[0])] > 1
        return self.joined(found)

    def anchor_of(self, item: str, one: dict) -> str | None:
        """The anchor of a numbered meaning, unless a reader took it back. A row counts only for the text that was read."""
        row = (f"de:word/{escaped(item)}", one.get("anchor"))
        if self.taken_back.get(row) not in [word for word, *_ in one.get(self.language, [])]:
            return one.get("anchor")
        self.counts["anchorsTakenBack"] += 1
        del self.taken_back[row]
        return None

    def no_name(self, one: Gloss, lemma: str) -> Gloss | None:
        """The meaning of a page that is filed as a name but gives a common word, in small letters: Franc Suisse, Vendredi saint."""
        if self.language != "fr" or one.explains or len(one.words) != 1 or one.words[0] in self.written or one.words[0].lower() in KINDS_OF_NAMES:
            return None
        small = one.words[0].lower()
        return Gloss([small], one.notes, one.labels, one.regions, False, one.says) if small in self.written and fold(small) != fold(lemma) else None

    def keep_good_texts(self, meaning: Meaning, entry: dict) -> None:
        """Leaves out a misspelt text and the word for a man beside the one for a woman (Lehrerin: enseignante, not maître), as
        long as the meaning has another text."""
        good = [text for text in meaning.texts if not self.misspelt(text)] or meaning.texts
        if entry["class"] == "noun" and entry.get("gender") == ["die"] and entry["lemma"].endswith("in") and any(
                "der" in self.words.entries[name].get("gender", []) for name in self.words.of_lemma.get(entry["lemma"][:-2], [])):
            def gender(text: str) -> str:
                said = meaning.written.get(text, {})
                return {"le": "m", "la": "f"}.get(said.get("article", ""), said.get("gender", ""))
            if any(gender(text) == "f" for text in good):
                good = [text for text in good if gender(text) != "m"]
        self.counts["textsLeftOut"] += len(meaning.texts) - len(good)
        meaning.texts = good

    def note_registers(self, meaning: Meaning, cls: str | None) -> None:
        """A familiar or coarse French word beside a neutral one has no label of its own, so a note names it: gosse : familier.
        Only an entry of the same class counts, because the slang verb reporter says nothing about le report. An expression has none."""
        if self.language != "fr" or (MARKED | {"colloquial"}) & set(meaning.labels):
            return
        for text in meaning.texts:
            labels = [label for theirs, label in self.pages["fr"].familiar.get(key(text, "fr"), {}).items() if cls is None or fits(cls, theirs)]
            label = labels[0] if labels and all(labels) else ""
            # The source calls laps de temps and confiance en soi familiar, so of the phrases only the coarse ones are named.
            if label and (label != "colloquial" or " " not in text) and (said := self.said.get(f"label.{label}")):
                meaning.notes = [*meaning.notes, f"{text} : {said}"]

    def exact(self, text: str) -> str:
        """As key, but s'asseoir is not asseoir."""
        found = key(text, self.language)
        return f"se {found}" if self.language == "fr" and re.match(r"(?i)(?:se |s['’])", text) else found

    def trusted(self, item: str, turned: dict[str, float]) -> dict[str, float]:
        """The turned words that may fill an empty word. déjà is only the third use of a word that has nochmal beside it, and
        hiérarque is itself too rare to explain a word that everybody says, unless both are the same word (Lord, lord). The
        Russian extract is too small to tell which of its words are rare."""
        if self.words.entries[item]["class"] == "contraction":
            return {}
        lemma = fold(self.words.entries[item]["lemma"])
        return {word: link for word, link in turned.items() if link >= WEAK_LINK and (
            self.language != "fr" or self.words.weight[item] < FREQUENT or self.behind.get(key(word, self.language), 0) >= FEW or fold(word)[:2] == lemma[:2])}

    @staticmethod
    def disfavour(meaning: Meaning) -> float:
        labels = set(meaning.labels)
        return (4 * bool(labels & FADED) + 2.5 * bool(labels & SELDOM) + 1.5 * bool(labels & MARKED) + 0.7 * ("figurative" in labels)
                + 0.5 * ("colloquial" in labels) + 1.5 * bool(meaning.regions))

    @staticmethod
    def joined(meanings: list[Meaning]) -> list[Meaning]:
        """The same words are shown once: beaucoup, not beaucoup three times. An anchor stays rather than an own name, but only
        if the word stands at one definition: horse, the animal, is not the anchor of horse, vaulting horse.
        entendre stays beside comprendre, entendre: it is another meaning."""
        out: list[Meaning] = []
        for meaning in meanings:
            twin = next((m for m in out if m.texts[0] == meaning.texts[0]
                         and (set(m.texts) >= set(meaning.texts) or set(m.texts) < set(meaning.texts))), None)
            if twin is None:
                out.append(meaning)
                continue
            stays, goes = (meaning, twin) if meaning.anchor and not (twin.anchor or twin.given_up) else (twin, meaning)
            if stays is meaning and stays.shared:
                stays.given_up.append(stays.anchor)
                stays.anchor = None
            stays.given_up += goes.given_up
            # What is true of one use only is no label of all: pierre, singular-only as a material.
            stays.labels = [label for label in stays.labels if label in goes.labels]
            out[out.index(twin)] = stays
            (stays.known_as if set(stays.texts) == set(goes.texts) else stays.took_in).extend(goes.known_as)
            stays.took_in += goes.took_in
        return out

    def best_first(self, texts: list[str], page_first: dict, turned: dict) -> list[str]:
        """Among words for one meaning the one that the other sources name too, and earlier: comprendre, not entendre."""
        def rank(at: int) -> float:
            one = key(texts[at], self.language)
            sense, place = page_first.get(one, (9, 9))
            return 1 / (1 + at) + 1.5 / (1 + sense + place / 2) * (one in page_first) + 0.7 * min(1.0, turned.get(one, 0.0)) * min(1.0, self.behind.get(one, 0) / COMMON) \
                - 0.3 * max(0, len(texts[at].split()) - 2) - 2 * (self.coarse.get(one, "colloquial") != "colloquial")
        return [texts[at] for at in sorted(range(len(texts)), key=lambda at: (-rank(at), at))]

    def turned_words(self, entry: dict) -> dict[str, float]:
        if self.language not in self.pages:
            return {}
        out = defaultdict(float)
        for cls, word, number, place in self.pages[self.language].turned.get(entry["lemma"], []):
            if fits(entry["class"], cls):
                out[word] = max(out[word], 1 / (1 + number) / (1 + place / 2))
        return out

    def add_forms(self, meaning: Meaning) -> None:
        """The article for a feminine and a plural: le, la, les for der, die, das. The pages of la and les name die."""
        pages = self.pages[self.language]
        others = dict.fromkeys(word for form in ("die", "das") for cls, word, *_ in pages.turned.get(form, []) if cls == "article")
        meaning.texts += [word for word in sorted(others, key=lambda word: word in pages.plural) if word not in meaning.texts]
        meaning.written.update({word: {"text": word, "gender": "pl"} for word in meaning.texts if word in pages.plural})

    def write_texts(self, meaning: Meaning, entry: dict, tags: dict[str, set[str]]) -> None:
        if self.language == "fr" and entry["class"] == "noun":
            for text in meaning.texts:
                if not EXPLAINS["fr"].match(text):
                    meaning.written[text] = self.french(text, tags.get(text, set()), entry.get("gender"))

    def with_english(self, item: str, entry: dict, german: list[Meaning]) -> list[Meaning]:
        """English Wiktionary explains the words, and its order stays. One of its meanings takes the anchor of a numbered
        one only if the first word of each names the other and no third meaning of the word has it."""
        senses, out = entry.get("senses", []), []
        of_german = [{key(text, "en") for text in meaning.texts} for meaning in german]
        firsts = [merge.first_meaning({"senses": [sense]}) for sense in senses]
        taken, by_hand = set(), []
        for at, sense in enumerate(senses):
            if sense.get("source") == "hand" and (german or any(s.get("source") != "hand" for s in senses)):
                by_hand.append(known_text(sense["glosses"]))
                continue
            head = key(firsts[at], "en")
            mine = [i for i, keys in enumerate(of_german) if head in keys and (german[i].anchor or german[i].given_up)]
            others = sum(head in {key(p, "en") for g in s["glosses"] for p in pieces(re.sub(r"\([^)]*\)", "", g))} for s in senses)
            texts = [text for text in (clean_gloss(gloss_) for gloss_ in sense["glosses"]) if text]
            if not texts:
                continue
            if sense.get("source") == "de":
                match = next((i for i, m in enumerate(german) if i not in taken and set(m.texts) & set(texts)), None)
            else:
                match = mine[0] if len(mine) == 1 and others == 1 and mine[0] not in taken and key(german[mine[0]].texts[0], "en") == head else None
            if match is not None:
                meaning = german[match]
                taken.add(match)
                if sense.get("source") == "en":
                    meaning.source = "de-en-wikt"
                    meaning.notes = [text for text in texts if key(text, "en") != head or "(" in text][:2]
                    meaning.labels += [label for label in sense.get("tags", []) if label not in meaning.labels]
            else:
                source = {"en": "en-wiktionary", "de": "de-wiktionary", "hand": "mlearn"}[sense["source"]]
                meaning = Meaning(texts, source, None, sense.get("tags", []), sense.get("region", []))
            meaning.asks = asks_codes(sense.get("asks", []))
            meaning.known_as = [known_text(sense["glosses"]), *meaning.known_as]
            # The order of English Wiktionary counts most; the other signs are those of the numbered meaning with this word.
            meaning.score = 3 / (1 + at) + max((german[i].score for i, keys in enumerate(of_german) if head in keys), default=0.0)
            out.append(meaning)
        said = {key(text, "en") for meaning in out for text in meaning.texts} | merge.heads({"senses": senses})
        rest = [m for i, m in enumerate(german) if i not in taken and not {key(text, "en") for text in m.texts} <= said]
        out = out + rest if out else german
        for text in by_hand if out else ():
            max(out, key=lambda m: max(alike(text, known) for known in m.known_as)).took_in.append(text)
        return out

    def build(self) -> None:
        for item in self.words.entries:
            if meanings := self.meanings(item):
                self.records[f"de:word/{escaped(item)}"] = meanings
        if gone := sorted(text for text in self.spelling if not {key(text, self.language)} & (self.used.keys() | self.behind.keys())):
            raise SystemExit(f"{self.language}-spelling.tsv: no source has the text {', '.join(gone)}")
        if self.taken_back:
            raise SystemExit(f"{self.language}-anchors.tsv: no source gives this text at this anchor: {sorted(self.taken_back)}")
        self.lead_on()
        for name, said in self.words.expressions.items():
            if meanings := self.expression(name, said):
                self.records[f"de:expression/{escaped(name).replace('/', '%2F')}"] = meanings
        self.choose_order()
        for item, meanings in self.records.items():
            del meanings[MAX_MEANINGS:]
            for meaning in meanings:
                meaning.say_one_thing_each()
            self.own.name(item, meanings)
        self.find_friends()
        classes = {f"de:word/{escaped(item)}": entry["class"] for item, entry in self.words.entries.items()}
        for item, meanings in self.records.items():
            for meaning in meanings:
                self.note_registers(meaning, classes.get(item))

    def lead_on(self) -> None:
        """A word without a meaning takes that of the usual word to which its own entry leads (nix: nichts), never as an
        anchor: the source translated the other word."""
        for item in self.words.entries:
            self.ask_siblings(item)
        for item, entry in self.words.entries.items():
            if f"de:word/{escaped(item)}" in self.records:
                continue
            target = entry.get("variantOf")
            if not target:
                named = [one["shortFor"] for one in entry.get("meant", []) if one.get("shortFor")]
                named += [text for one in entry.get("meant", [])[:1] if re.fullmatch(r"[\wäöüßÄÖÜ]+", text := one["text"].split(";")[0].strip(" !."))]
                named += self.words.leads.get(entry["lemma"], [])
                named += self.pages[self.language].leads.get(entry["lemma"], []) if self.language in self.pages else []
                target = next((other for word in named for other in sorted(self.words.of_lemma.get(word, []), key=lambda n: -self.words.weight[n])
                               if self.words.entries[other]["class"] == entry["class"] and other != item), None)
            found = self.records.get(f"de:word/{escaped(target)}") if target else None
            if not found or found[0].notes[:1] and found[0].notes[0].startswith("→"):
                continue
            self.counts["ledOn"] += 1
            self.records[f"de:word/{escaped(item)}"] = [meaning.copy([f"→ {self.words.entries[target]['lemma']}"]) for meaning in found[:3]]

    def ask_siblings(self, item: str) -> None:
        """mehr is filed as a pronoun (plus) and as an adverb (davantage), Verzeihung as a noun and as an interjection. If a
        word has one text or none, or only old ones, the entry beside it helps, if English says the same word of both."""
        entry, name = self.words.entries[item], f"de:word/{escaped(item)}"
        ours = self.records.get(name, [])
        living = [text for meaning in ours if not (FADED | SELDOM) & set(meaning.labels) for text in meaning.texts]
        if len(living) > 1 or self.language == "en" or entry.get("variantOf"):
            return
        said = merge.heads({"senses": entry.get("senses", [])})
        for other in self.words.of_lemma[entry["lemma"]]:
            if other == item or not said & merge.heads({"senses": self.words.entries[other].get("senses", [])}):
                continue
            for meaning in self.records.get(f"de:word/{escaped(other)}", []):
                if not (FADED | SELDOM) & set(meaning.labels) and not meaning.borrowed:
                    ours = [*ours, meaning.copy(meaning.notes)]
        if ours:
            living_first = sorted(ours, key=lambda meaning: bool((FADED | SELDOM) & set(meaning.labels)))
            self.records[name] = self.joined(living_first)

    def expression(self, name: str, said: dict) -> list[Meaning]:
        out = []
        for one in self.words.phrases.get(name, []):
            texts, *_ = self.translated(one, True)
            if texts:
                out.append(Meaning(texts[:MAX_TEXTS], "de-wiktionary", None, one["tags"], one["region"]))
        if self.language == "en":
            # The word file explains an expression with the translations of German Wiktionary too. They are a meaning of their own here.
            german = {word for one in self.words.phrases.get(name, []) for word, is_sure, _ in one.get("en", []) if is_sure}
            glosses = [gloss for gloss in said["glosses"] if said["source"] == "hand" or gloss not in german]
            texts = [text for text in map(clean_gloss, glosses) if text]
            meaning = Meaning(texts, "mlearn" if said["source"] == "hand" else "en-wiktionary")
            meaning.known_as = [known_text(glosses)]
            return self.joined([meaning, *out]) if texts else out
        pages = self.pages[self.language]
        for _, _, glosses, _ in pages.page.get(name, []):
            out += [Meaning([self.cased(w, False) for w in g.words][:MAX_TEXTS], f"{self.language}-wiktionary", None, g.labels, g.regions, g.notes)
                    for g in glosses if not g.explains or g.says]
        if not out and (turned := pages.turned.get(name)):
            out.append(Meaning(list(dict.fromkeys(word for _, word, _, _ in turned))[:3], f"{self.language}-turned"))
        return self.joined(out)

    def choose_order(self) -> None:
        """The order that readers chose. It only chooses among the meanings that a source gave."""
        for item, text, _ in table(DATA / f"{self.language}-order.tsv"):
            meanings = self.records.get(item, [])
            wanted = literal(text)
            having = [m for m in meanings if wanted in map(literal, m.texts)]
            chosen = min(having, key=lambda m: literal(m.texts[0]) != wanted, default=None) or self.left_out(item, wanted)
            if chosen is None:
                raise SystemExit(f"{self.language}-order.tsv: no source gives {item} the meaning {text}")
            chosen.texts.sort(key=lambda one: literal(one) != wanted)
            self.records[item] = [chosen, *(m for m in meanings if m is not chosen)]

    def left_out(self, item: str, wanted: str) -> Meaning | None:
        """A meaning that a source gives and no rule shows: a word turned round, also of ein bisschen, one that was joined
        into another meaning, or one of the entry beside this one. No rule trusts it, but a reader may."""
        name = next((name for name in self.words.of_lemma.get(item.split("/")[1], []) if f"de:word/{escaped(name)}" == item), None)
        if name is None:
            return None
        entry = self.words.entries[name]
        turned = self.pages[self.language].turned if self.language in self.pages else {}
        given = [(word, f"{self.language}-turned") for lemma in (entry["lemma"], f"ein {entry['lemma']}") for _, word, *_ in turned.get(lemma, [])]
        given += [(text, "de-wiktionary") for one in entry.get("meant", []) for text in self.translated(one, True)[0]]
        if self.language in self.pages:
            given += [(self.cased(text, False), f"{self.language}-wiktionary") for row in self.rows_of(name) for one in row[2] for word in one.words for text in pieces(word)]
        for text, source in given:
            if literal(text) == wanted:
                meaning = Meaning([text], source)
                self.write_texts(meaning, entry, {})
                return meaning
        beside = (m for other in self.words.of_lemma[entry["lemma"]] if other != name for m in self.records.get(f"de:word/{escaped(other)}", []))
        found = next((m for m in beside if wanted in map(literal, m.texts)), None)
        return found and found.copy(found.notes)

    def find_friends(self) -> None:
        rows = []
        for item, entry in self.words.entries.items():
            meanings = self.records.get(f"de:word/{escaped(item)}", [])
            if self.words.weight[item] <= 0 or not meanings:
                continue
            all_texts = [text for m in meanings for text in m.texts + m.notes]
            if self.language in self.pages:
                all_texts += [word for row in self.page_rows(self.language, item) for one in row[2] for word in one.words + one.notes]
                all_texts += [word for _, word, _, _ in self.pages[self.language].turned.get(entry["lemma"], [])]
            usual = [m.texts for m in meanings if "vulgar" not in m.labels]
            if usual:
                rows.append((item, entry["lemma"], entry["class"], usual[:falsefriends.SENSES], all_texts, self.words.weight[item]))
        found = falsefriends.find(rows, lambda name, *_: name in self.words.german, self.language, self.explained)
        friends = {f"de:word/{escaped(f['id'])}": {"word": f["word"], "means": f["means"]} for f in found}
        for item, word, means, _ in table(DATA / f"{self.language}-friends.tsv"):
            if item not in self.records:
                raise SystemExit(f"{self.language}-friends.tsv: the pack has no word {item}")
            if word == "-":
                friends.pop(item, None)
            else:
                friends[item] = {"word": word, "means": means}
        self.friends = {item: [friend] for item, friend in friends.items() if item in self.records}

    def explained(self, word: str, cls: str) -> str | None:
        """How the Wiktionary of its own language explains a word. Of a long French explanation the first clauses are enough: dose is
        quantité et proportion déterminées des ingrédients, without qui entrent dans la composition d’un remède. A long Russian one
        begins with its field and says nothing when it is cut (хим.)."""
        glosses = self.pages[self.language].own.get((word, cls), ([], []))[0] if self.language in self.pages else []
        text = clean(re.sub(r"\([^()]*\)", " ", glosses[0])) if glosses else ""
        if len(text) > MAX_EXPLANATION:
            ends = [found.start() for found in CLAUSE.finditer(text) if found.start() <= MAX_EXPLANATION] if self.language == "fr" else []
            text = text[:ends[-1]] if ends else ""
        return self.cased(text, False) if text else None

    def write(self, path: Path, release: str, pins: dict[str, dict]) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.unlink(missing_ok=True)
        db = sqlite3.connect(path)
        db.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID")
        used, count = set(), 0
        for item, meanings in sorted(self.records.items()):
            record = {"meanings": [meaning.record() for meaning in meanings], **({"falseFriends": self.friends[item]} if item in self.friends else {})}
            while len(value := dumps(record)) > MAX_VALUE:
                record["meanings"].pop()
            if len(item.encode()) > MAX_KEY:
                self.counts["namesTooLong"] += 1
                continue
            used |= {meaning["source"] for meaning in record["meanings"]}
            db.execute("INSERT INTO resource_entries VALUES(?,?)", (f"item/{item}", stored(value)))
            count += 1
        texts = DATA / f"{self.language}-texts.json"
        if texts.exists():
            db.execute("INSERT INTO resource_entries VALUES('texts',?)", (stored(dumps(json.loads(texts.read_text(encoding="utf-8")))),))
        name, own_name = LANGUAGES[self.language]
        sources = [source for source in sources_of(self.language, pins) if source["id"] in used]
        db.execute("INSERT INTO resource_entries VALUES('metadata',?)", (dumps({
            "schema": "org.mlearn.dictionary-pack", "schemaVersion": 2, "id": f"org.mlearn.de-{self.language}", "version": version(sources, pins), "name": name,
            "language": "de", "meaningLanguage": self.language, "meaningLanguageName": own_name, "words": {"package": PACKAGE, "release": release},
            **({"leadingWords": words} if (words := json.loads((ROOT / "dictionary-packs/leading-words.json").read_text(encoding="utf-8")).get(self.language)) else {}),
            "license": LICENSE, "attribution": "Wiktionary contributors; extracted by Wiktextract (kaikki.org, Tatu Ylonen); selected and ordered by mLearn",
            "sources": sources, "items": count}),))
        db.commit()
        db.execute("VACUUM")
        db.close()


def version(sources: list[dict], pins: dict[str, dict]) -> str:
    """2.0+20261218: the day on which the newest of the sources was published."""
    used = {source.get("sha256") for source in sources}
    days = [pin["modified"] for pin in pins.values() if "modified" in pin and pin["sha256"] in used]
    return f"{VERSION}+{max(days).replace('-', '')}" if days else VERSION


def sources_of(language: str, pins: dict[str, dict]) -> list[dict]:
    def wiktionary(source: str, code: str, name: str) -> dict:
        pin = pins[f"{code}wiktionary-german.jsonl.gz"]
        return {"id": source, "name": name, "license": "CC-BY-SA-4.0 OR GFDL-1.3-or-later", "url": pin["url"], "sha256": pin["sha256"], **({"retrieved": pin["retrieved"]} if "retrieved" in pin else {}),
                "attribution": f"{WIKTIONARY[code]} Wiktionary contributors, https://{code}.wiktionary.org; Wiktextract (kaikki.org, Tatu Ylonen)"}
    other = WIKTIONARY[language]
    return [
        wiktionary("de-wiktionary", "de", "German Wiktionary, its translations"),
        wiktionary(f"de-{language}-wikt", "de", f"German Wiktionary, its translations, with notes from the {other} Wiktionary"),
        wiktionary(f"{language}-wiktionary", language, f"{other} Wiktionary, its German words"),
        wiktionary(f"{language}-turned", language, f"{other} Wiktionary, German translations of its own words, turned round"),
        {"id": "mlearn", "name": "Written by hand for mLearn", "license": LICENSE, "attribution": "mLearn"}]


def clean_gloss(text: str) -> str:
    text = unicodedata.normalize("NFC", " ".join(text.split()))
    text = "".join(c for c in text if unicodedata.category(c) not in ("Cc", "Cs", "Zl", "Zp")).strip()[:200].strip()
    return text if re.search(r"\w", text) else ""


def dumps(value) -> bytes:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


def stored(value: bytes) -> bytes:
    return zlib.compress(value, 9) if len(value) > 300 else value


def table(path: Path) -> list[list[str]]:
    if not path.exists():
        return []
    return [line.split("\t") for line in path.read_text(encoding="utf-8").splitlines() if line and not line.startswith("#")]


def opened(value: bytes):
    return json.loads(zlib.decompress(value) if value[:1] == b"x" else value)


def top_words(lexicon: Path, words: Words, wanted: int = 3000) -> list[tuple[str, int]]:
    """The most frequent words of the subtitles: each spelling gives its count to its first analysis, and a variant to its
    usual word. Left out: abbreviations, contractions, affixes, single letters, and names without a meaning."""
    db = sqlite3.connect(f"file:{lexicon}?mode=ro", uri=True)
    entry = {}

    def get(name: str) -> dict | None:
        if name not in entry:
            row = db.execute("SELECT value FROM resource_entries WHERE key=?", (f"entry/{name}",)).fetchone()
            entry[name] = opened(row[0]) if row else None
        return entry[name]
    counts = Counter()
    with (SOURCES / SUBTITLES).open(encoding="utf-8") as lines:
        for line in lines:
            word, _, count = line.rstrip("\n").rpartition(" ")
            row = db.execute("SELECT value FROM resource_entries WHERE key=?", (f"form/{fold(word)}",)).fetchone()
            if not row:
                continue
            name, seen = row[0].decode().split("\t", 1)[0], set()
            while (found := get(name)) and get(found.get("variantOf", "")) and name not in seen:
                seen.add(name)
                name = found["variantOf"]
            if get(name):
                counts[name] += int(count)
    db.close()
    out, seen = [], set()
    for name, count in counts.most_common():
        lemma, cls = entry[name]["lemma"], entry[name]["class"]
        if cls in ("abbreviation", "prefix", "suffix", "contraction") or len(fold(lemma)) == 1 or (lemma, cls) in seen or (
                cls == "noun" and not entry[name].get("hasMeaning") and lemma in words.proper):
            continue
        seen.add((lemma, cls))
        out.append((f"de:word/{escaped(name)}", count))
        if len(out) == wanted:
            break
    return out


def older_items(lexicon: Path) -> tuple[str, dict[str, list[str]]]:
    """The release of the names, and where the names of the last release lead."""
    db = sqlite3.connect(f"file:{lexicon}?mode=ro", uri=True)
    release = opened(db.execute("SELECT value FROM resource_entries WHERE key='metadata'").fetchone()[0])["release"]
    older = {name[len("older/"):]: opened(value) for name, value in db.execute(
        "SELECT key, value FROM resource_entries WHERE key >= 'older/' AND key < 'older0'")}
    db.close()
    return release, older


def release(_: list[str]) -> None:
    NAMES.parent.mkdir(parents=True, exist_ok=True)
    for path in sorted((OUTPUT / "names").glob("*.tsv.xz")):
        shutil.copyfile(path, NAMES.parent / path.name)
        log(f"{path.name} {path.stat().st_size} bytes kept")


def main(arguments: list[str]) -> None:
    lexicon, folder = OUTPUT / "lexicon.sqlite", OUTPUT / "packs"
    wanted = arguments or list(LANGUAGES)
    if unknown := set(wanted) - LANGUAGES.keys():
        raise SystemExit(f"no pack for {', '.join(sorted(unknown))}")
    release, older = older_items(lexicon)
    words = Words(OUTPUT / "rows.sqlite")
    (OUTPUT / "top-words.tsv").write_text("".join(f"{rank}\t{item}\t{count}\n" for rank, (item, count) in enumerate(top_words(lexicon, words), 1)),
                                          encoding="utf-8")
    log("words read")
    pages = {language: Pages(language).read(SOURCES / f"{language}wiktionary-german.jsonl.gz") for language in ("fr", "ru")}
    log("pages read")
    pins = {source["file"]: source for source in json.loads(PIN_PATH.read_text())["sources"]}
    unkept: dict[str, int] = {}
    for language in wanted:
        own = Own(NAMES.parent / f"de-{language}.tsv.xz", older)
        pack = Pack(language, words, pages, own)
        pack.build()
        own.write(OUTPUT / "names" / f"de-{language}.tsv.xz")
        pack.write(folder / f"de-{language}.sqlite", release, pins)
        if new := own.unkept():
            unkept[f"de-{language}"] = new
        log(f"de-{language}.sqlite {(folder / f'de-{language}.sqlite').stat().st_size} bytes, {len(pack.records)} items, "
            f"{len(pack.friends)} false friends, {dict(pack.counts)}")
    if unkept:
        given = ", ".join(f"{count} in {name}" for name, count in unkept.items())
        log(f"NOT FOR A RELEASE: names were given that language-plugins/german/names does not hold ({given}). Another build may give others, "
            "and what a learner knows is kept under them. `prepare-german.py release` keeps them.")
