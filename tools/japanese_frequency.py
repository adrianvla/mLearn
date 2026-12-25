"""How often a dictionary entry is met, from the counts of a newspaper.

The list gives a word, its dictionary form, its type and its count, but no reading. A count therefore
goes to an entry only if the spelling and the type name one. If kana name several, it goes to the one that
is far more frequent than the others in its own spellings: みる is 見る, not 診る. Of 前 nothing says whether it
is まえ or ぜん. An entry gets a number only if most of what is counted under its spellings went to it.
Everything else has no number.
"""
from collections import Counter, defaultdict
import hashlib
from pathlib import Path

# Endings, particles and signs are nothing to study. A name is not the word written the same.
NO_WORDS = ("助詞", "助動詞", "記号", "空白", "外字", "その他")
# What JMdict calls the types of the list. A type that is not here has to be named by its spelling.
FITS = {
    "名詞": ("noun (", "noun or participle", "nouns which", "adjectival noun", "pronoun", "numeric", "adverbial noun"),
    "数": ("numeric",),
    "助数詞": ("counter",),
    "接尾": ("suffix", "noun, used as a suffix", "counter"),
    "接頭": ("prefix", "noun, used as a prefix"),
    "一段": ("Ichidan verb",),
    "五段": ("Godan verb", "Yodan verb"),
    "カ変": ("Kuru verb",),
    "サ変": ("suru verb", "Ichidan verb - zuru"),
    "形容詞": ("adjective (keiyoushi)",),
    "副詞": ("adverb", "noun ("),
    "連体詞": ("pre-noun adjectival", "noun or verb acting"),
    "接続詞": ("conjunction",),
    "感動詞": ("interjection",),
}

FAR_MORE = 10


def is_kana(spelling: str) -> bool:
    return all("\u3041" <= sign <= "\u30ff" for sign in spelling)


def verified(path: Path, pin) -> list[str]:
    data = path.read_bytes()
    if len(data) != pin["byteLength"] or hashlib.sha256(data).hexdigest() != pin["sha256"]:
        raise RuntimeError(f"Newspaper word list pin mismatch: {path.name}")
    return data.decode(errors="replace").splitlines()


def kind(names: list[str]) -> str | None:
    """The type of the list that decides which entry fits, or nothing if it is no word."""
    first, second, third = (names + ["", "", ""])[:3]
    if first in NO_WORDS or third == "人名":
        return None
    if first == "動詞":
        return second[:2]
    if third == "助数詞":
        return third
    return second if first == "名詞" and second in ("接尾", "接頭", "数") else first


def read_counts(words: list[str], types: list[str]) -> tuple[dict[str, Counter], int]:
    """How often each dictionary form is there as each type, and how many words the newspaper has."""
    names = {number: rest for number, *rest in (line.split("\t") for line in types)}
    counts, particles, running = defaultdict(Counter), Counter(), 0
    for line in words:
        # "食べ+食べる+102", a tab and the count. A form that is its own dictionary form stands alone.
        word, _, count = line.rpartition("\t")
        parts = word.split("+")
        if len(parts) < 2 or parts[-1] not in names:
            continue
        name = names[parts[-1]]
        if name[0] != "記号":
            running += int(count)
        # A sign is no word: ○ begins a line and is not 丸.
        if kind(name) and any(sign.isalpha() for sign in parts[-2]):
            counts[parts[-2]][kind(name)] += int(count)
        elif name[0] == "助詞":
            particles[parts[-2]] += int(count)
    # The list also calls some uses of a particle a noun, such as の in 行くのは.
    return {word: types for word, types in counts.items() if particles[word] <= types.total()}, running


class Entries:
    """What decides which entry a spelling belongs to."""

    def __init__(self):
        self.spelled = defaultdict(dict)

    def add(self, sequence: str, entry, senses, rare: list[str]) -> None:
        pos = tuple({p for sense in senses for p in sense["pos"]})
        kanji = entry.findall("k_ele")
        # A reading is a usual spelling only of a word that is written in kana.
        kana = not kanji or senses[0].get("kana", False)
        for form, text, mark, usual in [(k, "keb", "ke_pri", True) for k in kanji] + \
                [(r, "reb", "re_pri", kana) for r in entry.findall("r_ele")]:
            spelling = form.findtext(text)
            if spelling not in rare:
                self.spelled[spelling][sequence] = (pos, form.find(mark) is not None, usual)

    def named(self, spelling: str, type_: str) -> list[str]:
        """The entries this can be. One: it is certain."""
        found = self.spelled.get(spelling, {})
        fits = {s: e for s, e in found.items() if any(p.startswith(FITS.get(type_, ())) for p in e[0])}
        # Kana alone name no word of another type: から can be many things.
        found = fits or ({} if is_kana(spelling) else found)
        common = {s: e for s, e in found.items() if e[1]}
        usual = {s: e for s, e in common.items() if e[2]}
        for one in (found, common, usual):
            if len(one) == 1:
                return list(one)
        return list(common or found)

    def per_million(self, counts: dict[str, Counter], running: int) -> dict[str, float]:
        """Times per million words of running text."""
        # A count of none says something only of an entry with a spelling that nobody shares.
        alone = {next(iter(found)) for found in self.spelled.values() if len(found) == 1}
        certain, unsure = Counter(), []
        for spelling, types in counts.items():
            for type_, count in types.items():
                named = self.named(spelling, type_)
                if len(named) == 1:
                    certain[named[0]] += count
                elif named:
                    unsure.append((spelling, named, count))
        own, shared = Counter(certain), Counter()
        for spelling, named, count in unsure:
            first, *others = sorted(named, key=lambda sequence: (-certain[sequence], sequence))
            rest = sum(certain[other] for other in others)
            far_more = certain[first] and alone.issuperset(others) and certain[first] >= FAR_MORE * rest
            if is_kana(spelling) and far_more:
                own[first] += count
            else:
                shared.update({sequence: count for sequence in named})
        return {sequence: float(f"{count / running * 1_000_000:.3g}")
                for sequence, count in sorted(own.items()) if shared[sequence] < count}
