"""False friends, decided from the data. A German word is one when it is frequent in subtitles and also
occurs in the German treebank, is spelled like an English word, never means that word, and the English word
is a main meaning of a frequent German word (one of its first senses, the earlier the stronger)."""
import re
from collections import defaultdict

CLASSES = {"noun", "verb", "adjective", "adverb"}
WORD = re.compile(r"^(?:to |a |an |the )?([a-z]+)$")
TOP = 5000
MIN_PARTNER = 5000
SENSES = 4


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


def look_alikes(lemma: str, cls: str) -> list[str]:
    """English spellings a learner may read into the German word: Gift -> gift, aktuell -> actual,
    sensibel -> sensible, bekommen -> become. A verb only in the last way, so that its stem alone
    (suchen -> such) does not count."""
    base = lemma.lower()
    if cls == "verb":
        stem = base[:-2] if base.endswith("en") else base
        if "k" in stem and len(stem) > 2 and stem[-1] == stem[-2]:
            return [stem.replace("k", "c")[:-1] + "e"]
        return []
    found = [base]
    if cls == "adjective":
        found += [re.sub(r"ell$", "al", base.replace("k", "c")), re.sub(r"el$", "le", base)]
    return [w for w in dict.fromkeys(found) if len(w) >= 3]


def find(entries, in_treebank) -> list[dict]:
    """entries: (id, lemma, class, [glosses of each of the first senses], all glosses, weight), sorted by id.
    in_treebank(lemma, class) tells whether the treebank uses the word."""
    main = defaultdict(list)
    for name, lemma, cls, firsts, glosses, weight in entries:
        for sense_rank, sense in enumerate(firsts[:SENSES]):
            for word_rank, word in enumerate(headwords(sense)[:2]):
                score = weight / (1 + sense_rank) / (1 + word_rank)
                if score >= MIN_PARTNER:
                    main[word].append((score, name, lemma, sense))
    for partners in main.values():
        partners.sort(key=lambda partner: -partner[0])
    ranked = sorted((e for e in entries if e[2] in CLASSES and in_treebank(e[1], e[2])), key=lambda e: (-e[5], e[0]))
    out = []
    for name, lemma, cls, firsts, glosses, weight in ranked[:TOP]:
        own_words, own_heads = all_words(glosses), set(headwords(glosses))
        for english in look_alikes(lemma, cls):
            if english not in main or english in own_words:
                continue
            if any(len(h) >= 2 and (english.startswith(h) or h.startswith(english)) for h in own_heads):
                continue
            _, other, other_lemma, _ = main[english][0]
            if other_lemma.lower() == lemma.lower():
                continue
            named = [(w, partner) for _, partner, _, sense in main[english] for w in headwords(sense)
                     if w != english and w not in own_heads]
            means, other = named[0] if named else (other_lemma, other)
            out.append({"id": name, "word": english, "means": means, "other": other})
            break
    return sorted(out, key=lambda f: f["id"])
