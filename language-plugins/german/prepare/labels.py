"""Labels of both sources: regions, usage tags and what a word asks for."""
import re

REGION_TAGS = {
    "Austrian German": "AT", "Austria": "AT", "Vienna": "AT",
    "Swiss Standard German": "CH", "Swiss German": "CH", "Switzerland": "CH", "Swiss-German": "CH",
    "Liechtenstein": "LI",
    "South-German": "DE-S", "South German": "DE-S", "Southern-Germany": "DE-S", "southern-Germany": "DE-S",
    "Bavarian": "DE-S", "Bavaria": "DE-S", "Swabian": "DE-S", "Alemannic": "DE-S", "East Franconian German": "DE-S",
    "Upper-German": "DE-S",
    "North German": "DE-N", "Northern-Germany": "DE-N", "Northwestern Germany": "DE-N", "Northwest-German": "DE-N",
}
REGION_WORDS = (("österreich", "AT"), ("schweiz", "CH"), ("süddeutsch", "DE-S"), ("bairisch", "DE-S"),
                ("norddeutsch", "DE-N"))
KEPT_TAGS = {
    "colloquial": "colloquial", "informal": "colloquial", "casual": "colloquial", "familiär": "colloquial",
    "umgangssprachlich": "colloquial", "slang": "slang", "vulgar": "vulgar", "derogatory": "derogatory",
    "pejorative": "derogatory", "offensive": "derogatory", "archaic": "archaic", "obsolete": "obsolete",
    "dated": "dated", "outdated": "dated", "historical": "historical", "figurative": "figurative",
    "figuratively": "figurative", "formal": "formal", "gehoben": "formal", "literary": "literary",
    "poetic": "literary", "rare": "rare", "regional": "regional", "dialectal": "dialectal", "humorous": "humorous",
    "jocular": "humorous", "euphemistic": "euphemistic", "transitive": "transitive", "intransitive": "intransitive",
    "reflexive": "reflexive", "impersonal": "impersonal", "childish": "childish", "ironic": "ironic",
    "jargon": "jargon", "proscribed": "nonstandard", "nonstandard": "nonstandard", "idiomatic": "idiomatic",
    "uncountable": "uncountable", "plural-only": "plural-only", "no-plural": "singular-only",
}
PREPOSITIONS = {"an", "auf", "aus", "bei", "durch", "für", "gegen", "in", "mit", "nach", "über", "um", "unter",
                "von", "vor", "zu", "zwischen", "hinter", "neben", "wegen", "gegenüber", "ohne", "seit"}
CASE_WORDS = {"akkusativ": "acc", "dativ": "dat", "genitiv": "gen", "accusative": "acc", "dative": "dat",
              "genitive": "gen", "jemanden": "acc", "jemandem": "dat", "jemandes": "gen", "jmdn.": "acc",
              "jmdm.": "dat", "den": "acc", "dem": "dat"}


def regions_of(labels) -> list[str]:
    found = []
    for label in labels:
        region = REGION_TAGS.get(label)
        if region is None:
            lowered = label.lower()
            region = next((code for word, code in REGION_WORDS if word in lowered), None)
        if region and region not in found:
            found.append(region)
    return sorted(found)


def sense_tags(labels) -> list[str]:
    found = []
    for label in labels:
        tag = KEPT_TAGS.get(label.strip(" ,"))
        if tag and tag not in found:
            found.append(tag)
    return found


def asks_from_label(label: str, lemma: str) -> list[dict]:
    """A German usage label such as "sich auf etwas freuen" or "mit Dativ"."""
    lowered = label.lower()
    asks = []
    words = re.findall(r"[\wäöüß.]+", lowered)
    if lemma.lower() in words or "sich" in words:
        reflexive = "sich" in words
        for position, word in enumerate(words):
            if word in PREPOSITIONS and position + 1 < len(words) and words[position + 1] != lemma.lower():
                ask = {"preposition": word}
                case = next((CASE_WORDS[w] for w in words[position + 1:] if w in CASE_WORDS), None)
                if case:
                    ask["case"] = case
                if reflexive:
                    ask["reflexive"] = True
                asks.append(ask)
        if reflexive and not asks:
            asks.append({"reflexive": True})
    if re.search(r"(?<!seltener )(?<!selten )\bmit dativ", lowered):
        asks.append({"case": "dat"})
    if re.search(r"(?<!seltener )(?<!selten )\bmit akkusativ", lowered):
        asks.append({"case": "acc"})
    if re.search(r"(?<!seltener )(?<!selten )\bmit genitiv", lowered) and lemma[:1].islower():
        asks.append({"case": "gen"})
    return asks


BRACKET = re.compile(r"\[([^\]]*)\]")
OBJECT = re.compile(r"^(?:with )?(?:(dative|accusative|genitive)\b|([a-zäöü]+)(?: \(\+ (dative|accusative|genitive)\))?)")
SHORT_CASE = {"dative": "dat", "accusative": "acc", "genitive": "gen"}


def english_asks(raw_gloss: str) -> list[dict]:
    """English brackets: "[with dative]", "[with auf (+ accusative)]", with "(reflexive)" before."""
    asks = []
    reflexive = bool(re.match(r"\((?:[^)]*\b)?reflexive", raw_gloss))
    for bracket in BRACKET.findall(raw_gloss):
        if not bracket.startswith("with "):
            continue
        for piece in re.split(r"\band\b|\bor\b|,", re.sub(r"‘[^’]*’", "", bracket)):
            match = OBJECT.match(piece.strip())
            if not match:
                continue
            case, preposition, preposition_case = match.groups()
            if case:
                ask = {"case": SHORT_CASE[case]}
            elif preposition in PREPOSITIONS:
                ask = {"preposition": preposition}
                if preposition_case:
                    ask["case"] = SHORT_CASE[preposition_case]
            else:
                continue
            if reflexive:
                ask["reflexive"] = True
            asks.append(ask)
    if reflexive and not asks:
        asks.append({"reflexive": True})
    return asks


def unique(items: list[dict]) -> list[dict]:
    seen, out = set(), []
    for item in items:
        key = tuple(sorted(item.items()))
        if key not in seen:
            seen.add(key)
            out.append(item)
    return out
