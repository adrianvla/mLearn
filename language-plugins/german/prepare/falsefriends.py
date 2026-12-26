"""False friends, decided from the data. A usual German word is one when it is spelled like an English word (Gift),
or nearly so (Fabrik, fabric), never means that word, and another German word does mean it."""
import re
from collections import defaultdict

CLASSES = {"noun", "verb", "adjective", "adverb"}
WORD = re.compile(r"^(?:to |a |an |the )?([a-z]+)$")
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


def headwords(glosses: list[str]) -> list[str]:
    out = []
    for gloss in glosses:
        for piece in re.split(r"[;,]", re.sub(r"\([^)]*\)", "", gloss.lower())):
            match = WORD.match(piece.strip())
            if match and match[1] not in out:
                out.append(match[1])
    return out


def all_words(glosses: list[str]) -> set[str]:
    return {w for gloss in glosses for w in re.findall(r"[a-z]+", gloss.lower())}


def is_cognate(english: str, own_heads: set[str]) -> bool:
    """okay and ok, analyse and analysis, but not personal and personnel."""
    return any(len(h) >= 2 and (english.startswith(h) or h.startswith(english) or len(english) > 5 and h.startswith(english[:-1]))
               for h in own_heads)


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


def find(entries, is_german) -> list[dict]:
    """entries: (id, lemma, class, [glosses of each of the first senses], all glosses, weight), sorted by id.
    is_german(id, lemma, class) tells whether the word is known from German text or a German dictionary: the count of
    others (Summer) comes from English subtitles."""
    main = defaultdict(list)
    for name, lemma, cls, firsts, glosses, weight in entries:
        for sense_rank, sense in enumerate(firsts[:SENSES]):
            for word_rank, word in enumerate(headwords(sense)):
                score = weight / (1 + sense_rank) / (1 + word_rank)
                if score >= MIN_PARTNER:
                    main[word].append((score, name, lemma, cls, sense))
    ranked = sorted((e for e in entries if e[2] in CLASSES and is_german(*e[:3])), key=lambda e: (-e[5], e[0]))
    out = []
    for name, lemma, cls, firsts, glosses, weight in ranked[:TOP]:
        if name in HAND:
            out.append({"id": name, "word": HAND[name], "means": MEANING[HAND[name]], "other": ""})
            continue
        # A meaning far down the list (spenden: to spend generously) does not save the learner from the mistake.
        own_words, own_heads = all_words([g for sense in firsts for g in sense]), set(headwords(glosses))
        # Berliner is a name, not a word one could mistake.
        exact = [] if cls == "verb" or cls == "adjective" and lemma[0].isupper() else [lemma.lower()]
        for english in exact + nearly_alike(lemma, cls):
            partners = [p for p in main.get(english, [])
                        if len(english) >= 3 and (english in exact or p[3] == cls and p[0] >= MIN_NEAR_PARTNER)]
            if not partners or english in NO_MISTAKE or english in own_words or is_cognate(english, own_heads):
                continue
            _, other, other_lemma, _, sense = max(partners, key=lambda p: (p[3] == cls, p[0]))
            # gratis is explained as free, and so is umsonst (gratis, free): the same meaning in both languages.
            if other_lemma.lower() == lemma.lower() or english in exact and own_heads & set(headwords(sense)):
                continue
            means = MEANING.get(english) or next((w for w in headwords(sense) if w != english and w not in own_heads), None)
            if means is None:
                continue
            out.append({"id": name, "word": english, "means": means, "other": other})
            break
    return sorted(out, key=lambda f: f["id"])
