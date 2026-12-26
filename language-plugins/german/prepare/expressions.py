"""Fixed expressions with gaps: from English Wiktionary phrases, from verbs that take a preposition, and a
short list written by hand for the frames the data lacks (je ... desto, eine Entscheidung treffen)."""
import re

from fold import fold
from labels import PREPOSITIONS

GAPS = {"jemand": "nom", "jemanden": "acc", "jemandem": "dat", "jemandes": "gen", "jmd.": "nom", "jmdn.": "acc",
        "jmdm.": "dat", "etwas": "thing", "etw.": "thing", "sich": "reflexive", "…": "words", "...": "words",
        "seinen": "possessive", "seinem": "possessive", "seiner": "possessive", "seines": "possessive",
        "seine": "possessive"}
HAND = [
    ("eine Entscheidung treffen", "to make a decision"),
    ("je … desto", "the … the (je mehr, desto besser: the more, the better)"),
    ("je … umso", "the … the (je früher, umso besser: the sooner, the better)"),
    ("entweder … oder", "either … or"),
    ("weder … noch", "neither … nor"),
    ("sowohl … als auch", "both … and"),
    ("nicht nur … sondern auch", "not only … but also"),
    ("zwar … aber", "admittedly … but"),
    ("um … zu", "in order to"),
    ("ohne … zu", "without (doing)"),
    ("anstatt … zu", "instead of (doing)"),
    ("eine Frage stellen", "to ask a question"),
    ("eine Rolle spielen", "to play a part; to matter"),
    ("Rücksicht nehmen auf", "to show consideration for"),
    ("Abschied nehmen von", "to say goodbye to"),
    ("in Kauf nehmen", "to accept, to put up with"),
    ("zur Verfügung stehen", "to be available"),
    ("Angst haben vor", "to be afraid of"),
    ("Lust haben auf", "to feel like (having or doing)"),
    ("recht haben", "to be right"),
    ("Bescheid sagen", "to let someone know"),
    ("Bescheid wissen", "to know (about it)"),
]
CASE_GAP = {"acc": ("jemanden", "etwas"), "dat": ("jemandem", "etwas"), "gen": ("jemandes", "einer Sache")}
# With a bare preposition these are nearly always the free use: in die Stadt gehen, mit dem Bus kommen.
FREE_VERBS = {"gehen", "kommen", "sein", "haben", "machen", "werden"}
PERSON = re.compile(r"\b(someone|somebody|person|people)\b")


def is_free_use(name: str) -> bool:
    """zu etwas kommen, bei jemandem sein; but zu sich kommen is fixed."""
    words = name.split()
    return len(words) == 3 and words[0] in PREPOSITIONS and GAPS.get(words[1], "reflexive") != "reflexive" and words[2] in FREE_VERBS


def from_asks(lemma: str, sense: dict) -> list[tuple[str, list[str]]]:
    """sich freuen [with auf (+ accusative)] -> sich auf etwas freuen."""
    out = []
    for ask in sense.get("asks", []):
        preposition = ask.get("preposition")
        if not preposition:
            continue
        person = bool(PERSON.search(" ".join(sense["glosses"])))
        gap = CASE_GAP.get(ask.get("case"), ("jemanden", "etwas"))[0 if person else 1]
        words = (["sich"] if ask.get("reflexive") else []) + [preposition, gap, lemma]
        out.append((" ".join(words), sense["glosses"]))
    return out


def words_of(name: str, best) -> list[dict]:
    """best(word) gives (id, lemma) of the most usual analysis of a word, or None."""
    words = []
    for text in re.findall(r"…|\.\.\.|[\wäöüÄÖÜß'.-]+", name):
        text = text.strip(".") if text not in ("...", "jmd.", "jmdn.", "jmdm.", "etw.") else text
        if not text:
            continue
        gap = GAPS.get(text)
        if gap:
            words.append({"text": text, "gap": gap})
            continue
        found = best(text)
        words.append({"text": text, "lemma": found[1] if found else text, **({"id": found[0]} if found else {})})
    return words


def key_word(words: list[dict], weight_of) -> str | None:
    """The folded lemma of the rarest word; an unknown word counts as rarest."""
    content = [w for w in words if "lemma" in w]
    if not content:
        return None
    rarest = min(content, key=lambda w: (weight_of(w.get("id")), fold(w["lemma"])))
    return fold(rarest["lemma"])
