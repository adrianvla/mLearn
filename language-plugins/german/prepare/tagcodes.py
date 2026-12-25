"""Inflection tags of both Wiktionaries to the form codes of the contract (README, "A line of form/")."""
from itertools import product

from fold import ARTICLES, PRONOUNS, REFLEXIVES

CASES = {"nominative": "n", "genitive": "g", "dative": "d", "accusative": "a"}
NUMBERS = {"singular": "s", "plural": "p"}
GENDERS = {"masculine": "m", "feminine": "f", "neuter": "n"}
PERSONS = {"first-person": "1", "second-person": "2", "third-person": "3"}
PRONOUN_PERSON = {"ich": ("1", "s"), "du": ("2", "s"), "er": ("3", "s"), "sie": ("3", "s"), "es": ("3", "s"),
                  "wir": ("1", "p"), "ihr": ("2", "p")}
SKIP_VERB = {"multiword-construction", "gerundive", "honorific", "diminutive", "abbreviation", "table-tags",
             "inflection-template", "class"}
COMPOUND_TENSE = {"perfect", "pluperfect", "future", "future-i", "future-ii", "processual-passive",
                  "statal-passive", "statal-reflexive", "passive"}
SKIP_NOUN = {"diminutive", "abbreviation", "augmentative", "table-tags", "inflection-template", "female"}
NOT_A_FORM = {"—", "-", "–", "", "?"}

# Adjective endings by declension, case and gender or plural, in the case order n g d a.
ENDINGS = {
    "strong": {"m": "er en em en", "f": "e er er e", "n": "es en em es", "p": "e er en e"},
    "weak": {"m": "e en en en", "f": "e en en e", "n": "e en en e", "p": "en en en en"},
    "mixed": {"m": "er en en en", "f": "e en en e", "n": "es en en es", "p": "en en en en"},
}
CASE_ORDER = "ngda"


def expand(tags: set) -> list[set]:
    """A tag set naming several cases, persons or genders at once, as one set for each."""
    choices = []
    for dimension in (CASES, PERSONS, GENDERS):
        present = [tag for tag in dimension if tag in tags]
        choices.append(present if len(present) > 1 else [None])
    if all(choice == [None] for choice in choices):
        return [tags]
    out = []
    for picked in product(*choices):
        drop = {tag for dimension, choice in zip((CASES, PERSONS, GENDERS), picked) if choice for tag in dimension}
        out.append((tags - drop) | {tag for tag in picked if tag})
    return out


def _one(tags: set, table: dict):
    found = [value for name, value in table.items() if name in tags]
    return found[0] if len(found) == 1 else None


def words_of(form: str) -> list[str]:
    return form.replace("!", " ").split()


def noun_code(tags: set) -> str | None:
    if tags & SKIP_NOUN:
        return None
    case, number = _one(tags, CASES), _one(tags, NUMBERS)
    return case + number if case and number else None


def noun_forms(text: str, tags: set) -> list[tuple[str, str]]:
    words = [word for word in words_of(text) if word not in ARTICLES]
    if len(words) != 1 or words[0] in NOT_A_FORM:
        return []
    return [(words[0], code) for one in expand(tags) if (code := noun_code(one))]


def adjective_code(tags: set) -> str | None:
    """`pos`, `cmp` or `sup` and the ending, `-` for the bare form."""
    if tags & {"diminutive", "abbreviation", "table-tags", "inflection-template"}:
        return None
    degree = "cmp" if "comparative" in tags else "sup" if "superlative" in tags else "pos"
    if "predicative" in tags:
        return degree + "-"
    declension = _one(tags, {"strong": "strong", "weak": "weak", "mixed": "mixed"})
    case = _one(tags, CASES)
    gender = "p" if "plural" in tags else _one(tags, GENDERS)
    if declension and case and gender:
        return degree + "-" + ENDINGS[declension][gender].split()[CASE_ORDER.index(case)]
    if degree != "pos" and not tags - {"comparative", "superlative"}:
        return degree + "-"
    return None


def adjective_forms(text: str, tags: set) -> list[tuple[str, str]]:
    words = [word for word in words_of(text) if word not in ARTICLES]
    superlative_phrase = len(words) == 2 and words[0] == "am"
    if superlative_phrase:
        words = words[1:]
    if len(words) != 1 or words[0] in NOT_A_FORM:
        return []
    out = []
    for one in expand(tags):
        code = adjective_code(one)
        if code is None:
            continue
        if superlative_phrase and code == "sup-":
            code = "sup-en"
        ending = code.split("-")[1]
        if ending and not words[0].endswith(ending):
            continue
        out.append((words[0], code))
    return out


PRONOUN_CASES = {"n": "nom", "g": "gen", "d": "dat", "a": "acc"}


def determiner_forms(text: str, tags: set, pronoun: bool = False) -> list[tuple[str, str]]:
    """Article-style codes: `m-ns` for a gendered singular, `np` for a plural. A pronoun with a case and
    nothing else (jemandem) is third person singular: `3s-dat`."""
    words = words_of(text)
    if len(words) != 1 or words[0] in NOT_A_FORM:
        return []
    out = []
    for one in expand(tags):
        case = _one(one, CASES)
        if not case:
            continue
        if "plural" in one:
            out.append((words[0], case + "p"))
        elif gender := _one(one, GENDERS):
            out.append((words[0], f"{gender}-{case}s"))
        elif pronoun:
            out.append((words[0], f"3s-{PRONOUN_CASES[case]}"))
    return out


def verb_code(tags: set, pronouns: list[str], separable: bool) -> str | None:
    if tags & SKIP_VERB:
        return None
    if "participle" in tags or "participle-2" in tags:
        if "present" in tags:
            return "ppr"
        if tags & {"past", "perfect", "participle-2"}:
            return "pp"
        return None
    if tags & COMPOUND_TENSE:
        return None
    if "infinitive-zu" in tags or ("extended" in tags and "infinitive" in tags):
        return "izu"
    if "infinitive" in tags:
        return "inf"
    if "imperative" in tags:
        number = _one(tags, NUMBERS)
        return f"imp-{number}" if number else None
    if tags & {"past", "preterite", "subjunctive-ii"}:
        tense = "t"
    elif tags & {"present", "subjunctive-i"}:
        tense = "p"
    else:
        return None
    mood = "k" if tags & {"subjunctive", "subjunctive-i", "subjunctive-ii"} else "i"
    person, number = _one(tags, PERSONS), _one(tags, NUMBERS)
    if (person is None or number is None) and pronouns:
        guess = PRONOUN_PERSON.get(pronouns[0])
        if guess:
            person, number = person or guess[0], number or guess[1]
    if person is None or number is None:
        return None
    code = f"{tense}{mood}{person}{number}"
    if separable and "subordinate-clause" in tags:
        code += "+"
    return code


def verb_word(text: str, code: str, prefix: str | None, separable: bool) -> str | None:
    """The one written word of a verb form. A separable main-clause form gives its finite part."""
    words = [word for word in words_of(text) if word not in PRONOUNS and word not in REFLEXIVES]
    finite = code[:1] in "pt" and code not in ("pp", "ppr")
    if len(words) == 1:
        word = words[0]
        if separable and prefix and finite and not code.endswith("+") and word.startswith(prefix):
            return None
        return None if word in NOT_A_FORM else word
    if separable and prefix and len(words) == 2 and words[1] == prefix and not code.endswith("+"):
        return words[0]
    return None


def verb_forms(text: str, tags: set, pronouns: list[str], prefix: str | None, separable: bool) -> list[tuple[str, str]]:
    out = []
    for one in expand(tags):
        code = verb_code(one, pronouns, separable)
        if code and (word := verb_word(text, code, prefix, separable)):
            out.append((word, code))
    return out
