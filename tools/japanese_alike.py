"""Japanese words that are likely taken for each other: written with the same or similar characters, or
sounding the same or nearly so. Words that share a meaning or a spelling are left out.
"""
from collections import defaultdict
from itertools import combinations
import re
from alike import distance, likeliest

# Nobody takes a word for one they hardly ever meet.
PER_MILLION = 1
LONGEST = 6
# 会社 and 社会; 待つ and 持つ, whose characters share most of their parts; 先生 and 学生.
SAME_CHARACTERS, SIMILAR_CHARACTER, SHARED_CHARACTER = 0.9, 0.4, 0.4
# 橋 and 箸; おばさん and おばあさん.
SAME_SOUND, NEAR_SOUND = 0.9, 0.7
PLAIN = str.maketrans("がぎぐげござじずぜぞだぢづでどばびぶべぼぱぴぷぺぽ", "かきくけこさしすせそたちつてとはひふへほはひふへほ")


def is_character(sign: str) -> bool:
    return "\u3400" <= sign <= "\u9fff" or sign == "々"


def hiragana(text: str) -> str:
    return "".join(chr(ord(sign) - 0x60) if "\u30a1" <= sign <= "\u30f6" else sign for sign in text)


def meaning(gloss: str) -> str:
    return re.sub(r"^(to|a|an|the) ", "", re.sub(r"\([^)]*\)", "", gloss).strip().lower())


class Word:
    """What the list and the cards show of an entry first, and what tells it from another one."""

    def __init__(self, record):
        rare = record.get("rare", [])
        usual = [pair for pair in record["variants"] if pair["written"] not in rare and pair["reading"] not in rare]
        pairs = usual or record["variants"]
        shown = next((pair for pair in pairs if pair["written"] == record["headword"]), pairs[0])
        self.sound = hiragana(shown["reading"])
        self.form = shown["reading"] if record["senses"][0].get("kana") else shown["written"]
        self.meanings = {meaning(gloss) for sense in record["senses"] for gloss in sense["glosses"]}
        self.spellings = {pair["written"] for pair in record["variants"] if any(map(is_character, pair["written"]))}

    def is_same(self, other: "Word") -> bool:
        return bool(self.meanings & other.meanings or self.spellings & other.spellings)


def character_likeness(one: str, other: str, parts: dict[str, set[str]]) -> float:
    """Which share of their parts two characters have in common."""
    first, second = parts.get(one, set()) - {one}, parts.get(other, set()) - {other}
    return len(first & second) / len(first | second) if first | second else 0


def form_likeness(one: str, other: str, parts: dict[str, set[str]]) -> float:
    if one == other or len(one) != len(other):
        return 0
    if sorted(one) == sorted(other):
        return SAME_CHARACTERS
    changed = [(a, b) for a, b in zip(one, other) if a != b]
    if len(changed) > 1 or not all(map(is_character, changed[0])):
        return 0
    alike = character_likeness(*changed[0], parts)
    if alike >= 0.5:
        return SIMILAR_CHARACTER + 0.4 * alike
    return SHARED_CHARACTER if sum(map(is_character, one)) > 1 else 0


def sound_likeness(one: str, other: str) -> float:
    """One long vowel, small っ or pair of dots more or less is easily missed in a word of some length."""
    if one == other:
        return SAME_SOUND
    if min(len(one), len(other)) < 3 or distance(one, other) != 1:
        return 0
    if one.translate(PLAIN) == other.translate(PLAIN):
        return NEAR_SOUND
    short, long = sorted((one, other), key=len)
    added = next((sign for at, sign in enumerate(long) if long[:at] + long[at + 1:] == short), "")
    return NEAR_SOUND if added in tuple("っーあいうえお") else 0


def groups(words: dict[str, Word]):
    """Only words that have something in common are compared."""
    found = defaultdict(list)
    for name, word in words.items():
        found["sound", word.sound].append(name)
        for key in {word.sound.translate(PLAIN)} | {
                word.sound[:at] + word.sound[at + 1:] for at, sign in enumerate(word.sound) if sign in "っーあいうえお"}:
            found["near", key].append(name)
        if len(word.form) <= LONGEST and any(map(is_character, word.form)):
            found["signs", "".join(sorted(word.form))].append(name)
            for at, sign in enumerate(word.form):
                if is_character(sign):
                    found["but", word.form[:at] + "\0" + word.form[at + 1:]].append(name)
    for near in list(found):
        if near[0] == "near":
            found[near] += [name for name in found.get(("sound", near[1]), []) if name not in found[near]]
    return found.values()


def alike(words: dict[str, Word], per_million: dict[str, float], parts: dict[str, set[str]]) -> dict[str, dict]:
    """For each entry the ones it looks like and the ones it sounds like."""
    looks, sounds = defaultdict(dict), defaultdict(dict)
    for one, other in {pair for names in groups(words) for pair in combinations(sorted(names), 2)}:
        first, second = words[one], words[other]
        if first.is_same(second):
            continue
        sound = sound_likeness(first.sound, second.sound)
        in_kana = not any(map(is_character, first.form + second.form))
        look = sound if in_kana and first.form != second.form else form_likeness(first.form, second.form, parts)
        for found, likeness in ((looks, look), (sounds, sound)):
            if likeness:
                found[one][other] = found[other][one] = likeness
    return {name: {kind: likeliest(found[name], per_million) for kind, found in (("looks", looks), ("sounds", sounds)) if name in found}
            for name in words if name in looks or name in sounds}
