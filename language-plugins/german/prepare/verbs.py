"""Verb prefixes and the forms of a verb that can be worked out."""

INSEPARABLE = ("be", "emp", "ent", "er", "ge", "miss", "ver", "zer")
BOTH = ("durch", "hinter", "über", "um", "unter", "voll", "wider", "wieder")
SEPARABLE = (
    "ab", "an", "auf", "aus", "bei", "beisammen", "da", "dabei", "dafür", "dagegen", "daher", "dahin", "daneben",
    "dar", "davon", "dazu", "dazwischen", "drauf", "drein", "durcheinander", "ein", "empor", "entgegen",
    "entlang", "entzwei", "fehl", "fern", "fest", "fort", "frei", "gegenüber", "heim", "her", "herab", "heran",
    "herauf", "heraus", "herbei", "herein", "hernieder", "herüber", "herum", "herunter", "hervor", "herzu",
    "hin", "hinab", "hinauf", "hinaus", "hinein", "hinüber", "hinunter", "hinweg", "hinzu", "hoch", "kennen",
    "los", "mit", "nach", "nieder", "rauf", "raus", "rein", "rüber", "rum", "runter", "statt", "teil",
    "voran", "voraus", "vorbei", "vorüber", "vor", "weg", "weiter", "zu", "zurecht", "zurück", "zusammen",
    "zuvor", "zwischen",
)
PREFIXES = tuple(sorted(set(INSEPARABLE + BOTH + SEPARABLE), key=lambda p: (-len(p), p)))
WATCHED = ("ti3s", "pp", "pi2s", "pi3s")


def split_prefix(lemma: str, verbs: set[str], known: str | None = None) -> tuple[str, str] | None:
    """(prefix, base) when the verb is a known prefix and a verb of the dictionary."""
    if known and lemma.startswith(known) and lemma[len(known):] in verbs:
        return known, lemma[len(known):]
    for prefix in PREFIXES:
        base = lemma[len(prefix):]
        if lemma.startswith(prefix) and len(base) >= 3 and base in verbs:
            return prefix, base
    return None


def is_separable(prefix: str, participle: list[str], stated: bool | None) -> bool:
    if stated is not None:
        return stated
    if prefix in INSEPARABLE:
        return False
    if any(p.startswith(prefix + "ge") for p in participle):
        return True
    if prefix in BOTH:
        return False
    return True


def stem(lemma: str) -> str:
    if lemma.endswith(("eln", "ern")):
        return lemma[:-1]
    return lemma[:-2] if lemma.endswith("en") else lemma[:-1]


def needs_e(word_stem: str) -> bool:
    if word_stem.endswith(("d", "t")):
        return True
    return len(word_stem) > 2 and word_stem[-1] in "mn" and word_stem[-2] not in "aeiouäöülrhmn"


def weak(lemma: str) -> dict[str, list[str]]:
    """The forms of the regular conjugation, which are worked out and never stored."""
    s = stem(lemma)
    e = "e" if needs_e(s) else ""
    ge = "" if lemma.endswith("ieren") or lemma.startswith(INSEPARABLE) else "ge"
    second = s + ("est" if e else "t" if s.endswith(("s", "ß", "z", "x")) else "st")
    return {"ti3s": [s + e + "te"], "pp": [ge + s + e + "t"], "pi2s": [second], "pi3s": [s + e + "t"]}


def weak_forms(lemma: str) -> list[tuple[str, str]]:
    """Every finite form and imperative of the regular conjugation with its code."""
    regular, first = weak(lemma), stem(lemma) + "e"
    past, third = regular["ti3s"][0], regular["pi3s"][0]
    out = [(first, "pi1s"), (regular["pi2s"][0], "pi2s"), (third, "pi3s"), (lemma, "pi1p"), (third, "pi2p"), (lemma, "pi3p"),
           (first, "pk1s"), (first, "pk3s"), (lemma, "pk1p"), (lemma, "pk3p"),
           (first, "imp-s"), (stem(lemma), "imp-s"), (third, "imp-p")]
    for mood in "ik":
        out += [(past + ending, f"t{mood}{person}")
                for person, ending in (("1s", ""), ("2s", "st"), ("3s", ""), ("1p", "n"), ("2p", "t"), ("3p", "n"))]
    return out


def from_base(prefix: str, separable: bool, base_forms: dict[str, list[str]]) -> dict[str, list[str]]:
    """The forms of a prefixed verb as its base gives them."""
    out = {}
    for code, forms in base_forms.items():
        if code == "pp":
            if separable:
                out[code] = [prefix + f for f in forms]
            else:
                out[code] = [prefix + (f[2:] if f.startswith("ge") else f) for f in forms]
        elif separable:
            out[code] = list(forms)
        else:
            out[code] = [prefix + f for f in forms]
    return out


def without_base(lemma: str, prefix: str | None, separable: bool) -> dict[str, list[str]]:
    """The regular forms of a verb whose base is no word: strengte and angestrengt of anstrengen."""
    if prefix and separable:
        return from_base(prefix, True, weak(lemma[len(prefix):]))
    return weak(lemma)


def same(a: dict[str, list[str]], b: dict[str, list[str]]) -> bool:
    return all(set(a.get(code, [])) == set(b.get(code, [])) for code in WATCHED if a.get(code))
