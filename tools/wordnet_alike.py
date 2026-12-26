"""English words that are written nearly alike, such as "affect" and "effect".

WordNet has no pronunciation, so words that only sound alike are not found. Words that share a meaning,
belong to the same family or are forms of each other are no mix-up and are left out.
"""
from collections import defaultdict
from itertools import combinations
from alike import distance, likeliest

# Nobody takes a word for one they hardly ever meet.
PER_MILLION = 1
LEAST_ALIKE = 0.7
ENDINGS = ("s", "es", "d", "ed", "r", "er", "est", "ing", "ly", "y")


def is_form(one: str, other: str) -> bool:
    short, long = sorted((one, other), key=len)
    stems = {short} | ({short[:-1], short[:-1] + "i"} if short[-1] in "ey" else set())
    return any(long == stem + ending for stem in stems for ending in ENDINGS)


def far(length: int) -> int:
    return 2 if length >= 8 else 1


def without(word: str) -> set[str]:
    """The word with as many letters left out as it may differ in. Two words that are near share one."""
    found = {word}
    for _ in range(far(len(word))):
        found |= {part[:at] + part[at + 1:] for part in found for at in range(len(part))}
    return found


def one_form_each(found: dict[str, float], per_million: dict[str, float], family: dict[str, set]) -> dict[str, float]:
    """"premise" and "premises" are one guess."""
    kept: dict[str, float] = {}
    for word in sorted(found, key=lambda word: (-found[word], -per_million[word], word)):
        if not any(is_form(word, other) or other in family.get(word, ()) for other in kept):
            kept[word] = found[word]
    return kept


def written_alike(per_million: dict[str, float], meanings: dict[str, set], family: dict[str, set]) -> dict[str, list]:
    near = defaultdict(list)
    for word in per_million:
        if word.isascii() and word.isalpha() and len(word) > 2:
            for part in without(word):
                near[part].append(word)
    found: dict[str, dict[str, float]] = defaultdict(dict)
    for one, other in {pair for words in near.values() for pair in combinations(sorted(words), 2)}:
        longest = max(len(one), len(other))
        apart = distance(one, other)
        relatives = family.get(one, set()), family.get(other, set())
        if (apart > far(longest) or meanings[one] & meanings[other] or other in relatives[0]
                or relatives[0] & relatives[1] or is_form(one, other)):
            continue
        # A word is recognized by its beginning first.
        likeness = 1 - (apart + (one[0] != other[0]) / 2) / longest
        if likeness < LEAST_ALIKE:
            continue
        for word, taken_for in ((one, other), (other, one)):
            if per_million[taken_for] >= PER_MILLION:
                found[word][taken_for] = likeness
    return {word: likeliest(one_form_each(others, per_million, family), per_million) for word, others in found.items()}
