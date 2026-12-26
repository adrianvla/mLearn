"""How far two spellings are from each other. Shared by the recipes that look for likely mix-ups."""
from typing import Final

# How likely two words that look or sound the same are mixed up. Nothing measured it yet: it is less than
# even, and the likeness of two words scales it down.
MOST: Final = 0.3
# As many as one question offers.
KEPT: Final = 4


def distance(one: str, other: str) -> int:
    """Signs added, left out, changed or swapped with the next one."""
    before: list[int] = []
    row = list(range(len(other) + 1))
    for i, a in enumerate(one, 1):
        following = [i]
        for j, b in enumerate(other, 1):
            cost = min(row[j] + 1, following[-1] + 1, row[j - 1] + (a != b))
            if i > 1 and j > 1 and a == other[j - 2] and one[i - 2] == b:
                cost = min(cost, before[j - 2] + 1)
            following.append(cost)
        before, row = row, following
    return row[-1]


def likeliest(found: dict[str, float], often: dict[str, float]) -> list[list]:
    """The most alike first, and of those the one that is met most."""
    order = sorted(found.items(), key=lambda pair: (-pair[1], -often.get(pair[0], 0), pair[0]))
    return [[other, round(MOST * likeness, 3)] for other, likeness in order[:KEPT]]
