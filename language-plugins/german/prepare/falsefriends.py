"""False friends of a pair of languages, decided from the data. A usual German word is one when it is spelled like a word of
the other language (Gift), or nearly so (Fabrik, fabric), never means that word, and another German word does mean it."""
import re
import unicodedata
from difflib import SequenceMatcher
from collections import defaultdict

CLASSES = {"noun", "verb", "adjective", "adverb"}
WORD = {"en": re.compile(r"^(?:to |a |an |the )?([a-z]+)$"), "fr": re.compile(r"^(?:le |la |les |l'|se |s')?([a-zà-ÿœ]+)$"),
        "ru": re.compile(r"^([а-яё]+)$")}
TOP = 10000
MIN_PARTNER = 200
MIN_NEAR_PARTNER = 1000
SENSES = 4
# Where no usual German word is explained with the English one.
HAND = {"Gymnasium/noun/das": "gymnasium", "Wand/noun/die": "wand"}
# What a learner thinks of at the English word. A word that is not here is explained by an English word of the data.
MEANING = {
    "actual": "real", "all": "everything", "also": "too", "alter": "change", "angel": "heavenly being", "art": "painting and sculpture",
    "bad": "not good", "bald": "without hair", "band": "group of musicians", "become": "come to be", "beer": "drink made from malt",
    "billion": "a thousand million", "boot": "heavy shoe", "branch": "part of a tree", "brave": "without fear", "brief": "short",
    "chef": "cook", "deck": "floor of a ship", "dose": "amount of medicine", "eventual": "final", "fabric": "cloth", "fade": "lose colour",
    "fall": "drop", "fast": "quick", "fee": "money for a service", "fell": "dropped", "fund": "money for a purpose", "gang": "group of criminals",
    "gift": "present", "grab": "take quickly", "gymnasium": "sports hall", "halt": "stop", "handy": "useful", "hang": "be fixed at the top",
    "hell": "place of the devil", "herd": "group of animals", "hose": "pipe for water", "hut": "small wooden house",
    "kind": "friendly, or a sort", "last": "final", "list": "names one below the other", "locker": "small cupboard with a lock",
    "lose": "no longer have", "mark": "spot or sign", "mess": "disorder", "mist": "thin fog", "mitten": "warm glove", "muster": "gather",
    "mutter": "speak quietly", "not": "used to deny something", "nun": "woman in a convent", "parole": "early release from prison",
    "personal": "private", "pest": "harmful animal", "probe": "examine", "quote": "repeat the words of someone", "rat": "animal like a big mouse",
    "rent": "money for a flat", "rock": "stone", "roman": "of ancient Rome", "rot": "go bad", "same": "not different", "see": "use the eyes",
    "sensible": "reasonable", "smoking": "use of cigarettes", "spend": "pay out", "spot": "small mark", "stab": "wound with a knife",
    "stadium": "large sports ground", "star": "light in the night sky", "stern": "strict", "still": "even now", "strand": "single thread",
    "tablet": "pill", "tag": "label", "taste": "what the tongue tells", "wall": "side of a room", "wand": "magic stick", "want": "wish to have",
    "well": "deep hole with water", "west": "where the sun sets"}
# Pairs nobody mistakes, or whose English word means about the same or is hardly known.
NO_MISTAKE = {"dank", "dick", "extra", "fad", "gratis", "gut", "herb", "lump", "marine", "maul", "nah", "pack", "puff", "rad", "rein", "sauce",
              "spitz", "stark", "tee", "toll", "ton", "tour", "wild"}


def headwords(glosses: list[str], language: str = "en") -> list[str]:
    out = []
    for gloss in glosses:
        for piece in re.split(r"[;,]", re.sub(r"\([^)]*\)", "", gloss.lower().replace("’", "'").replace("\u0301", ""))):
            match = WORD[language].match(piece.strip())
            if match and match[1] not in out:
                out.append(match[1])
    return out


def all_words(glosses: list[str]) -> set[str]:
    return {w for gloss in glosses for w in re.findall(r"[^\W\d_]+", gloss.lower().replace("\u0301", ""))}


def is_cognate(english: str, own_heads: set[str]) -> bool:
    """okay and ok, analyse and analysis, but not personal and personnel."""
    return any(len(h) >= 2 and (english.startswith(h) or h.startswith(english) or len(english) > 5 and h.startswith(english[:-1]))
               for h in own_heads)


RUSSIAN = dict(zip("абвгдеёжзийклмнопрстуфхцчшщъыьэюя", "a b v g d e e zh z i i k l m n o p r s t u f h ts ch sh sh  i  e iu ia".split(" ")))
GERMAN_SOUNDS = (("tsch", "ch"), ("sch", "sh"), ("ch", "h"), ("ck", "k"), ("ph", "f"), ("th", "t"), ("qu", "kv"), ("tz", "ts"), ("z", "ts"),
                 ("v", "f"), ("w", "v"), ("x", "ks"), ("y", "i"), ("j", "i"), ("c", "k"), ("ie", "i"))


def looks(word: str, language: str) -> str:
    """A foreign word in the letters in which a German word is compared with it."""
    word = word.lower()
    if language == "ru":
        return without_end("".join(RUSSIAN.get(c, c) for c in word))
    if language == "fr":
        word = unicodedata.normalize("NFKD", word.replace("œ", "oe")).encode("ascii", "ignore").decode()
    return word


def without_end(word: str) -> str:
    """Familie and фамилия, Artist and артист: doubled letters and the vowel at the end say nothing."""
    return re.sub(r"[aeiou]+$", "", re.sub(r"(.)\1", r"\1", word))


def german_looks(lemma: str, cls: str, language: str) -> list[str]:
    """The ways a German word may look to somebody who speaks the other language, the same spelling first."""
    base = lemma.lower().replace("ß", "ss")
    if language == "en":
        return [base, *nearly_alike(lemma, cls)]
    if language == "ru":
        for old, new in GERMAN_SOUNDS:
            base = base.replace(old, new)
        base = base.replace("ä", "e").replace("ö", "e").replace("ü", "iu")
        return [short] if len(short := without_end(base)) >= 4 else []
    if re.search("[äöü]", base) and not base.endswith(("ös", "tät", "är", "ör")):
        return [base]
    ends = {"noun": ((r"k$", "que"), (r"k$", "c"), (r"tät$", "te"), (r"(?<=[^aeiou])$", "e"), (r"(?<=[^aeiou])e$", ""), (r"tion$", "tion"), (r"ie$", "ie")),
            "verb": ((r"ieren$", "er"), (r"ieren$", "ir"), (r"en$", "er")),
            "adjective": ((r"isch$", "ique"), (r"iv$", "if"), (r"ös$", "eux"), (r"ell$", "el"), (r"(?<=[^aeiou])$", "e"), (r"är$", "aire"))}
    near = [re.sub(pattern, end, form) for form in (base, base.replace("k", "c")) for pattern, end in ends.get(cls, ()) if len(base) >= 5]
    return list(dict.fromkeys([base, *near]))


def is_related(word: str, own_words: set[str], language: str) -> bool:
    """ministère beside ministre misleads nobody."""
    ours = looks(word, language)
    return any(SequenceMatcher(None, ours, looks(own, language)).ratio() >= 0.75 for own in own_words if len(own) > 3)


def nearly_alike(lemma: str, cls: str) -> list[str]:
    """English spellings a learner may read into the German word: Fabrik -> fabric, Rente -> rent, Tablett -> tablet,
    brav -> brave, aktuell -> actual, sensibel -> sensible, spenden -> spend, bekommen -> become."""
    base = lemma.lower()
    if cls == "verb":
        stem = base[:-2] if base.endswith("en") else base
        found = [stem] if len(stem) >= 5 else []
        if "k" in stem and stem[-1:] == stem[-2:-1]:
            found.append(stem.replace("k", "c")[:-1] + "e")
    elif cls == "adjective":
        found = [re.sub(r"ell$", "al", base.replace("k", "c")), re.sub(r"el$", "le", base), re.sub(r"v$", "ve", base)]
    else:
        found = [re.sub(pattern, end, base) for pattern, end in ((r"k$", "c"), (r"tt$", "t"), (r"(?<=[^aeiou])e$", ""))
                 if cls == "noun" and len(base) >= 5]
    return [w for w in dict.fromkeys(found) if w != base]


def find(entries, is_german, language: str = "en", explained=lambda word, cls: None) -> list[dict]:
    """entries: (id, lemma, class, [glosses of each of the first senses], all glosses, weight), sorted by id.
    is_german(id, lemma, class) tells whether the word is known from German text or a German dictionary: the count of
    others (Summer) comes from English subtitles. explained(word, class) explains a foreign word where no German word does."""
    main = defaultdict(list)
    for name, lemma, cls, firsts, glosses, weight in entries:
        for sense_rank, sense in enumerate(firsts[:SENSES]):
            for word_rank, word in enumerate(headwords(sense, language)):
                score = weight / (1 + sense_rank) / (1 + word_rank)
                if score >= MIN_PARTNER:
                    main[word].append((score, name, lemma, cls, sense))
    ranked = sorted((e for e in entries if e[2] in CLASSES and is_german(*e[:3])), key=lambda e: (-e[5], e[0]))
    known, unmistaken, by_look = (MEANING, NO_MISTAKE, {}) if language == "en" else ({}, set(), defaultdict(list))
    for word in sorted(main) if language != "en" else ():
        by_look[looks(word, language)].append(word)
    out = []
    for name, lemma, cls, firsts, glosses, weight in ranked[:TOP]:
        if name in HAND and language == "en":
            out.append({"id": name, "word": HAND[name], "means": MEANING[HAND[name]], "other": ""})
            continue
        # A meaning far down the list (spenden: to spend generously) does not save the learner from the mistake.
        own_words, own_heads = all_words([g for sense in firsts for g in sense]), set(headwords(glosses, language))
        if language != "en":
            own_words = all_words(glosses)
        # Berliner is a name, not a word one could mistake.
        same, *near = german_looks(lemma, cls, language) or [""]
        exact = [] if cls == "verb" or cls == "adjective" and lemma[0].isupper() else by_look.get(same, []) if by_look else [same]
        for english in exact + [word for look in near for word in (by_look.get(look, []) if by_look else [look])]:
            # Rock is a skirt and has a twin that is rock. The page is about both, so only the meanings of its own count.
            twin = language != "en" and any(p[1] != name and p[2:4] == (lemma, cls) and headwords(p[4], language)[:1] == [english] for p in main.get(english, []))
            shown = [g for sense in firsts for g in sense]
            words, heads = (all_words(shown), set(headwords(shown, language))) if twin else (own_words, own_heads)
            partners = [p for p in main.get(english, [])
                        if len(english) >= 3 and (english in exact and (language != "ru" or p[3] == cls)
                                                  or p[3] == cls and p[0] >= MIN_NEAR_PARTNER)]
            if not partners or english in unmistaken or english in words or is_cognate(english, heads):
                continue
            if language != "en" and is_related(english, words, language):
                continue
            _, other, other_lemma, _, sense = max(partners, key=lambda p: (p[3] == cls, p[0]))
            # gratis is explained as free, and so is umsonst (gratis, free): the same meaning in both languages.
            if other_lemma.lower() == lemma.lower() and not twin or english in exact and heads & set(headwords(sense, language)):
                continue
            means = known.get(english) or next((w for w in headwords(sense, language) if w != english and w not in heads), None)
            means = means or explained(english, cls)
            # uni is short for université, and so is Uni.
            if means is None or language != "en" and all_words([means]) <= words:
                continue
            out.append({"id": name, "word": english, "means": means, "other": other})
            break
    return sorted(out, key=lambda f: f["id"])
