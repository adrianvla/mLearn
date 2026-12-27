"""The closed classes, written by hand: articles, pronouns, determiners, contractions, spoken forms and
particles. Each entry lists every analysis of its forms. Meanings are short and marked "hand"; data entries
of the same lemma and class are replaced, see `owned`."""

EIN_ENDINGS = {"m": ("", "es", "em", "en"), "f": ("e", "er", "er", "e"), "n": ("", "es", "em", ""),
               "p": ("e", "er", "en", "e")}
DER_ENDINGS = {"m": ("er", "es", "em", "en"), "f": ("e", "er", "er", "e"), "n": ("es", "es", "em", "es"),
               "p": ("e", "er", "en", "e")}
CASES = "ngda"


def declined(table: dict, stem: str, plural: bool = True, short: str | None = None) -> list[tuple[str, str]]:
    forms = []
    for gender, endings in table.items():
        if gender == "p" and not plural:
            continue
        for case, ending in zip(CASES, endings):
            base = short if short and ending else stem
            forms.append((base + ending, f"{case}p" if gender == "p" else f"{gender}-{case}s"))
    return forms


def forms_of(*pairs: str) -> list[tuple[str, str]]:
    return [(pair.split(":")[0], pair.split(":")[1]) for pair in pairs]


ARTICLE_DER = forms_of("der:m-ns", "des:m-gs", "dem:m-ds", "den:m-as", "die:f-ns", "der:f-gs", "der:f-ds",
                       "die:f-as", "das:n-ns", "des:n-gs", "dem:n-ds", "das:n-as", "die:np", "der:gp", "den:dp",
                       "die:ap")
PRONOUN_DER = forms_of("der:m-ns", "dessen:m-gs", "dem:m-ds", "den:m-as", "die:f-ns", "deren:f-gs", "der:f-ds",
                       "die:f-as", "das:n-ns", "dessen:n-gs", "dem:n-ds", "das:n-as", "die:np", "deren:gp",
                       "denen:dp", "die:ap")
EIN_SPOKEN = forms_of("'n:m-ns", "'n:n-ns", "'n:n-as", "'ne:f-ns", "'ne:f-as", "ne:f-ns", "ne:f-as", "'nen:m-as",
                      "nen:m-as", "'nem:m-ds", "'nem:n-ds", "nem:m-ds", "nem:n-ds", "'ner:f-gs", "'ner:f-ds",
                      "ner:f-ds", "'nes:n-gs")


def weak_plural(stem: str) -> list[tuple[str, str]]:
    """After an article: die vielen, der beiden."""
    return [(stem + "en", code) for code in ("np", "gp", "dp", "ap")]


def hand(*glosses: str) -> list[dict]:
    return [{"glosses": [gloss], "tags": [], "region": [], "source": "hand"} for gloss in glosses]


ENTRIES = [
    {"id": "der/article", "class": "article", "lemma": "der", "senses": hand("the"), "forms": ARTICLE_DER},
    {"id": "ein/article", "class": "article", "lemma": "ein", "senses": hand("a, an"),
     "forms": declined(EIN_ENDINGS, "ein", plural=False) + EIN_SPOKEN},
    {"id": "der/pronoun/rel", "class": "pronoun", "lemma": "der", "senses": hand("who, which, that (relative)"),
     "forms": PRONOUN_DER},
    {"id": "der/pronoun/dem", "class": "pronoun", "lemma": "der",
     "senses": hand("this one, that one; he, she, it, they (pointing)"), "forms": PRONOUN_DER + forms_of("derer:gp")},
    {"id": "ich/pronoun", "class": "pronoun", "lemma": "ich", "senses": hand("I"),
     "forms": forms_of("ich:1s-nom", "meiner:1s-gen", "mir:1s-dat", "mich:1s-acc")},
    {"id": "du/pronoun", "class": "pronoun", "lemma": "du", "senses": hand("you (one person you know well)"),
     "forms": forms_of("du:2s-nom", "deiner:2s-gen", "dir:2s-dat", "dich:2s-acc")},
    {"id": "er/pronoun", "class": "pronoun", "lemma": "er", "senses": hand("he; it (for a masculine noun)"),
     "forms": forms_of("er:3ms-nom", "seiner:3ms-gen", "ihm:3ms-dat", "ihn:3ms-acc")},
    {"id": "es/pronoun", "class": "pronoun", "lemma": "es", "senses": hand("it; there (es gibt)"),
     "forms": forms_of("es:3ns-nom", "es:3ns-acc", "seiner:3ns-gen", "ihm:3ns-dat", "'s:3ns-nom", "'s:3ns-acc")},
    {"id": "sie/pronoun/3s", "class": "pronoun", "lemma": "sie", "senses": hand("she; her; it (for a feminine noun)"),
     "forms": forms_of("sie:3fs-nom", "sie:3fs-acc", "ihrer:3fs-gen", "ihr:3fs-dat"), "gsd": "Sing"},
    {"id": "wir/pronoun", "class": "pronoun", "lemma": "wir", "senses": hand("we"),
     "forms": forms_of("wir:1p-nom", "unser:1p-gen", "uns:1p-dat", "uns:1p-acc")},
    {"id": "ihr/pronoun", "class": "pronoun", "lemma": "ihr", "senses": hand("you (several people you know well)"),
     "forms": forms_of("ihr:2p-nom", "euer:2p-gen", "euch:2p-dat", "euch:2p-acc")},
    {"id": "sie/pronoun/3p", "class": "pronoun", "lemma": "sie", "senses": hand("they; them"),
     "forms": forms_of("sie:3p-nom", "sie:3p-acc", "ihrer:3p-gen", "ihnen:3p-dat"), "gsd": "Plur"},
    {"id": "Sie/pronoun", "class": "pronoun", "lemma": "Sie", "senses": hand("you (polite, one or several people)"),
     "forms": forms_of("Sie:3p-nom", "Sie:3p-acc", "Ihrer:3p-gen", "Ihnen:3p-dat")},
    {"id": "sich/pronoun", "class": "pronoun", "lemma": "sich",
     "senses": hand("oneself, himself, herself, itself, themselves; each other"),
     "forms": forms_of("sich:3s-dat", "sich:3s-acc", "sich:3p-dat", "sich:3p-acc")},
    {"id": "man/pronoun", "class": "pronoun", "lemma": "man", "senses": hand("one, you, people (anyone)"),
     "forms": forms_of("man:3s-nom", "einem:3s-dat", "einen:3s-acc")},
    {"id": "wer/pronoun", "class": "pronoun", "lemma": "wer", "senses": hand("who; whoever; (spoken) someone"),
     "forms": forms_of("wer:3s-nom", "wessen:3s-gen", "wem:3s-dat", "wen:3s-acc")},
    {"id": "was/pronoun", "class": "pronoun", "lemma": "was", "senses": hand("what; whatever; (spoken) something"),
     "forms": forms_of("was:3ns-nom", "was:3ns-acc", "wessen:3ns-gen")},
    {"id": "kein/determiner", "class": "determiner", "lemma": "kein", "senses": hand("no, not a, not any"),
     "forms": declined(EIN_ENDINGS, "kein")},
    {"id": "mein/determiner", "class": "determiner", "lemma": "mein", "senses": hand("my"), "forms": declined(EIN_ENDINGS, "mein")},
    {"id": "dein/determiner", "class": "determiner", "lemma": "dein", "senses": hand("your (one person you know well)"),
     "forms": declined(EIN_ENDINGS, "dein")},
    {"id": "sein/determiner", "class": "determiner", "lemma": "sein", "senses": hand("his; its"),
     "forms": declined(EIN_ENDINGS, "sein")},
    {"id": "ihr/determiner", "class": "determiner", "lemma": "ihr", "senses": hand("her; its; their"),
     "forms": declined(EIN_ENDINGS, "ihr")},
    {"id": "unser/determiner", "class": "determiner", "lemma": "unser", "senses": hand("our"),
     "forms": declined(EIN_ENDINGS, "unser") + declined(EIN_ENDINGS, "unser", short="unsr")},
    {"id": "euer/determiner", "class": "determiner", "lemma": "euer", "senses": hand("your (several people you know well)"),
     "forms": declined(EIN_ENDINGS, "euer", short="eur")},
    {"id": "Ihr/determiner", "class": "determiner", "lemma": "Ihr", "senses": hand("your (polite)"),
     "forms": declined(EIN_ENDINGS, "Ihr")},
    {"id": "dieser/determiner", "class": "determiner", "lemma": "dieser", "senses": hand("this, these; this one"),
     "forms": declined(DER_ENDINGS, "dies") + forms_of("dies:n-ns", "dies:n-as")},
    {"id": "jener/determiner", "class": "determiner", "lemma": "jener", "senses": hand("that, those"),
     "forms": declined(DER_ENDINGS, "jen")},
    {"id": "jeder/determiner", "class": "determiner", "lemma": "jeder", "senses": hand("every, each; everyone"),
     "forms": declined(DER_ENDINGS, "jed", plural=False)},
    {"id": "welcher/determiner", "class": "determiner", "lemma": "welcher", "senses": hand("which; (spoken) some"),
     "forms": declined(DER_ENDINGS, "welch") + forms_of("welch:-")},
    {"id": "mancher/determiner", "class": "determiner", "lemma": "mancher", "senses": hand("some, many a"),
     "forms": declined(DER_ENDINGS, "manch") + forms_of("manch:-")},
    {"id": "solcher/determiner", "class": "determiner", "lemma": "solcher", "senses": hand("such"),
     "forms": declined(DER_ENDINGS, "solch") + forms_of("solch:-")},
    {"id": "alle/determiner", "class": "determiner", "lemma": "alle",
     "senses": hand("all, every; everyone; everything (alles)"),
     "forms": declined(DER_ENDINGS, "all") + forms_of("all:-", "allen:m-gs", "allen:n-gs")},
    {"id": "einige/determiner", "class": "determiner", "lemma": "einige", "senses": hand("some, a few, several"),
     "forms": declined(DER_ENDINGS, "einig") + forms_of("einigen:m-gs", "einigen:n-gs")},
    {"id": "mehrere/determiner", "class": "determiner", "lemma": "mehrere", "senses": hand("several"),
     "gsdLemma": "mehr", "forms": forms_of("mehrere:np", "mehrerer:gp", "mehreren:dp", "mehrere:ap",
                                           "mehreres:n-ns", "mehreres:n-as")},
    {"id": "beide/determiner", "class": "determiner", "lemma": "beide", "senses": hand("both; the two"),
     "forms": forms_of("beide:np", "beider:gp", "beide:ap", "beides:n-ns", "beides:n-as", "beidem:n-ds")
     + weak_plural("beid")},
    {"id": "viel/determiner", "class": "determiner", "lemma": "viel", "senses": hand("much, many, a lot of"),
     "forms": declined(DER_ENDINGS, "viel") + forms_of("viel:-", "vielen:m-gs", "vielen:n-gs") + weak_plural("viel")},
    {"id": "wenig/determiner", "class": "determiner", "lemma": "wenig", "senses": hand("little, few, not much, not many"),
     "forms": declined(DER_ENDINGS, "wenig") + forms_of("wenig:-", "wenigen:m-gs", "wenigen:n-gs")
     + weak_plural("wenig") + forms_of("wenigste:sup-e", "wenigsten:sup-en")},
    {"id": "anderer/determiner", "class": "determiner", "lemma": "anderer", "senses": hand("other, another, different"),
     "forms": declined(DER_ENDINGS, "ander") + weak_plural("ander")
     + forms_of("andere:m-ns", "andere:n-ns", "andere:n-as", "anderen:m-gs", "anderen:n-gs", "anderen:m-ds",
                "anderen:n-ds", "anderen:f-gs", "anderen:f-ds", "andern:dp", "andern:m-as", "andern:m-ds", "andern:n-ds")},
]
# How the usual meaning of the auxiliary and modal verbs begins. English Wiktionary starts with their use in tenses.
FIRST_MEANING = {"sein/verb": "to be", "haben/verb": "to have", "werden/verb": "to become", "können/verb": "to be able",
                 "müssen/verb": "to have to", "sollen/verb": "should", "wollen/verb": "to want",
                 "dürfen/verb": "to be allowed", "mögen/verb": "to like",
                 # Neither source shows by a label or by its order that another meaning is the usual one.
                 "Film/noun/der": "motion picture", "beschließen/verb/insep": "to resolve, decide",
                 "zurücktreten/verb/sep": "to resign", "gleich/adjective": "same; very similar"}
# What the auxiliary verbs ask for belongs to single meanings (mir wird kalt), not to the verb.
AUXILIARIES = {"sein/verb", "haben/verb", "werden/verb"}
# A first meaning of small words that is true in every usual sentence; for in, an, auf ... with both cases.
HAND_MEANING = {
    "in/preposition": "in, into", "an/preposition": "at, on, to", "auf/preposition": "on, onto", "über/preposition": "over, above; about",
    "unter/preposition": "under, below; among", "vor/preposition": "in front of; before; ago",
    "um/preposition": "at (a time); around; by (a difference)", "nach/preposition": "to (a place); after",
    "aber/adverb": "but, however; (with an adjective) really, quite",
    "mal/adverb": "just (makes a request softer); some time", "je/adverb": "each; ever; the (je mehr, desto besser: the more, the better)",
    "ob/conjunction": "whether, if", "denn/adverb": "(in questions) then, so", "gleich/adverb": "right away, in a moment; equally"}
# derselbe without its article, after im, am, zum, zur: im selben Haus.
HAND_FORMS = [("derselbe/determiner", "selben", code) for code in ("m-ds", "n-ds", "f-ds", "f-gs", "m-as", "np", "gp", "dp", "ap")] + [
    ("derselbe/determiner", "selbe", code) for code in ("m-ns", "f-ns", "f-as", "n-ns", "n-as")]
# The usual one of several nouns with one spelling, where the sources point to another one.
USUAL = ("Mal/noun/das/~t7d4qq", "Plastik/noun/das", "Pony/noun/das", "Center/noun/das", "Single/noun/der",
         "Fall/noun/der", "Wort/noun/das/Wörter")
# The same words where the data files them under another basic form or class.
FILED_ELSEWHERE = {("selbe", "pronoun"), ("selbe", "determiner"), ("beide", "numeral"), ("einige", "numeral"), ("einig", "pronoun"), ("all", "pronoun"),
                   ("all", "determiner"), ("manch", "pronoun"), ("manch", "determiner"), ("solch", "pronoun"),
                   ("solch", "determiner"), ("welch", "pronoun"), ("welch", "determiner"), ("wenig", "adjective"), ("anderer", "adjective"), ("ander", "adjective"),
                   ("dat", "pronoun"), ("dat", "determiner"),
                   # er ist weg: gone is the adverb; the adjective has only the colloquial side use (passed out).
                   ("weg", "adjective")}

PREPOSITION_ARTICLE = {
    "am": ("an", "dem"), "ans": ("an", "das"), "aufs": ("auf", "das"), "beim": ("bei", "dem"),
    "durchs": ("durch", "das"), "fürs": ("für", "das"), "hinterm": ("hinter", "dem"), "hinters": ("hinter", "das"),
    "im": ("in", "dem"), "ins": ("in", "das"), "übers": ("über", "das"), "überm": ("über", "dem"),
    "ums": ("um", "das"), "unterm": ("unter", "dem"), "unters": ("unter", "das"), "vom": ("von", "dem"),
    "vorm": ("vor", "dem"), "vors": ("vor", "das"), "zum": ("zu", "dem"), "zur": ("zu", "der"),
}
ARTICLE_CODES = {"dem": "m-ds n-ds", "das": "n-as", "der": "f-ds"}
ENGLISH_PREPOSITION = {"an": "at, on", "auf": "on, onto", "bei": "at, near", "durch": "through", "für": "for",
                       "hinter": "behind", "in": "in, into", "über": "over, about", "um": "around",
                       "unter": "under", "von": "from, of", "vor": "in front of, before", "zu": "to"}

# Spoken verb + pronoun: (written, other spellings, [(word, lemma id, codes)], meaning).
SPOKEN = [
    ("hab's", ["habs"], [("hab", "haben/verb", "pi1s"), ("s", "es/pronoun", "3ns-acc")], "I have it; (I) have"),
    ("gibt's", ["gibts"], [("gibt", "geben/verb", "pi3s"), ("s", "es/pronoun", "3ns-nom")], "there is, there are; is there"),
    ("geht's", ["gehts"], [("geht", "gehen/verb", "pi3s"), ("s", "es/pronoun", "3ns-nom")], "it goes; how are you (wie geht's)"),
    ("ist's", ["ists"], [("ist", "sein/verb", "pi3s"), ("s", "es/pronoun", "3ns-nom")], "it is"),
    ("war's", ["wars"], [("war", "sein/verb", "ti3s"), ("s", "es/pronoun", "3ns-nom")], "it was"),
    ("wär's", ["wärs"], [("wär", "sein/verb", "tk3s"), ("s", "es/pronoun", "3ns-nom")], "it would be"),
    ("hat's", ["hats"], [("hat", "haben/verb", "pi3s"), ("s", "es/pronoun", "3ns-nom")], "it has; has it"),
    ("mach's", ["machs"], [("mach", "machen/verb", "imp-s pi1s"), ("s", "es/pronoun", "3ns-acc")], "do it; make it"),
    ("kann's", ["kanns"], [("kann", "können/verb", "pi1s pi3s"), ("s", "es/pronoun", "3ns-acc")], "can (do) it"),
    ("isses", [], [("is", "sein/verb", "pi3s"), ("ses", "es/pronoun", "3ns-nom")], "is it; it is"),
    ("biste", [], [("bist", "sein/verb", "pi2s"), ("e", "du/pronoun", "2s-nom")], "are you; you are"),
    ("haste", [], [("hast", "haben/verb", "pi2s"), ("e", "du/pronoun", "2s-nom")], "have you; you have"),
    ("kannste", [], [("kannst", "können/verb", "pi2s"), ("e", "du/pronoun", "2s-nom")], "can you; you can"),
    ("willste", [], [("willst", "wollen/verb", "pi2s"), ("e", "du/pronoun", "2s-nom")], "do you want; you want"),
    ("weißte", [], [("weißt", "wissen/verb", "pi2s"), ("e", "du/pronoun", "2s-nom")], "you know; do you know"),
]

# Words that stand for another word: (spelling, lemma of the standard word, class, kind of variant).
HAND_VARIANTS = [("nix", "nichts", "pronoun", "spoken"), ("nich", "nicht", "particle", "spoken"),
                 ("nee", "nein", "interjection", "spoken"), ("jo", "ja", "interjection", "spoken"),
                 ("nö", "nein", "interjection", "spoken"), ("ok", "okay", "adjective", "other")]

PARTICLES = {
    "ja": "(stressing what both know) after all, you know; really",
    "doch": "(stressing, urging) after all, really; do (go on)",
    "mal": "(softening a request) just",
    "halt": "(spoken) just, simply (that is how it is)",
    "eben": "just, simply (that is how it is)",
    "schon": "(reassuring) surely, all right, indeed",
    "denn": "(in questions) then, so; tell me",
    "wohl": "probably, I suppose",
    "eh": "(spoken) anyway",
    "etwa": "(in questions) by any chance, really",
    "bloß": "just; (in warnings and wishes) only",
    "nur": "just, only",
    "ruhig": "feel free to, go ahead and",
    "eigentlich": "(in questions) actually, by the way",
    "einfach": "simply, just",
    "gar": "(with nicht or kein) at all",
    "ne": "(spoken, at the end of a sentence) right?, isn't it?",
}


# The rows of German Wiktionary that explain a word of the closed list: its spelling there, the headings of the rows,
# and the numbers if one row explains two words.
POSSESSIVE, POINTING = ("Possessivpronomen",), ("Demonstrativpronomen",)
PERSONAL, INDEFINITE = ("Personalpronomen", "Reflexivpronomen"), ("Indefinitpronomen", "Numerale")
EXPLAINED_BY = {
    "der/article": ("der", ("Artikel",), None), "der/pronoun/rel": ("der", ("Relativpronomen",), None),
    "der/pronoun/dem": ("der", POINTING, None), "sie/pronoun/3s": ("sie", PERSONAL, "1"),
    "sie/pronoun/3p": ("sie", PERSONAL, "23"), "man/pronoun": ("man", INDEFINITE, None),
    "wer/pronoun": ("wer", ("Interrogativpronomen", "Relativpronomen", *INDEFINITE), None),
    "was/pronoun": ("was", ("Pronomen", "Interrogativpronomen"), None),
    "dieser/determiner": ("dieser", POINTING, None), "jener/determiner": ("jener", POINTING, None),
    "solcher/determiner": ("solch", POINTING, None), "alle/determiner": ("all", INDEFINITE, None),
    "welcher/determiner": ("welcher", ("Interrogativpronomen", *INDEFINITE), None),
    **{f"{word}/pronoun": (word, PERSONAL, None) for word in ("ich", "du", "er", "es", "wir", "ihr", "Sie", "sich")},
    **{f"{word}/determiner": (word, POSSESSIVE, None) for word in ("mein", "dein", "sein", "ihr", "unser", "euer", "Ihr")},
    **{f"{word}/determiner": (word, INDEFINITE, None)
       for word in ("kein", "jeder", "mancher", "einige", "mehrere", "beide", "viel", "wenig", "anderer")}}
PARTICLE_ROWS = ("Partikel", "Modalpartikel", "Gradpartikel", "Fokuspartikel")


def contractions() -> list[dict]:
    out = []
    for word, (preposition, article) in PREPOSITION_ARTICLE.items():
        joined = [[{"text": preposition, "id": f"{preposition}/preposition", "codes": "-"},
                   {"text": article, "id": "der/article", "codes": ARTICLE_CODES[article]}]]
        meaning = f"{ENGLISH_PREPOSITION[preposition]} the"
        if word == "zum":
            joined.append([{"text": "zu", "id": "zu/preposition", "codes": "-"},
                           {"text": "einem", "id": "ein/article", "codes": "m-ds n-ds"}])
            meaning += "; to a"
        out.append({"id": f"{word}/contraction", "class": "contraction", "lemma": word, "contracts": joined,
                    "senses": hand(meaning), "forms": [(word, "-")]})
    for word, others, parts, meaning in SPOKEN:
        joined = [[{"text": text, "id": lemma, "codes": codes} for text, lemma, codes in parts]]
        out.append({"id": f"{word}/contraction", "class": "contraction", "lemma": word, "contracts": joined,
                    "senses": hand(meaning), "forms": [(spelling, "-") for spelling in [word, *others]],
                    "variant": "spoken"})
    return out


def particles() -> list[dict]:
    return [{"id": f"{word}/particle", "class": "particle", "lemma": word, "senses": hand(meaning),
             "forms": [(word, "-")]} for word, meaning in PARTICLES.items()]


def meant(small: dict, replaced: dict[str, list]) -> list[dict]:
    """The numbered meanings of a word of the closed list, from the rows it replaces."""
    particle = PARTICLE_ROWS if small["class"] == "particle" else ()
    lemma, titles, numbers = EXPLAINED_BY.get(small["id"], (small["lemma"], particle, None))
    found = [one for title, row in replaced.get(lemma, []) if title in titles for one in row]
    return [one for at, one in enumerate(found, 1) if numbers is None or str(at) in numbers]


def all_entries() -> list[dict]:
    return ENTRIES + contractions() + particles()


def owned() -> set[tuple[str, str]]:
    """Lemma and class pairs whose data entries the closed list replaces."""
    spellings = {spelling for entry in ENTRIES for spelling, _ in entry["forms"]}
    owned_pairs = {(entry["lemma"], entry["class"]) for entry in all_entries()} | FILED_ELSEWHERE
    for spelling in spellings | {entry["lemma"] for entry in ENTRIES}:
        for cls in ("article", "determiner", "pronoun"):
            owned_pairs.add((spelling, cls))
    for word in list(PREPOSITION_ARTICLE) + [s[0] for s in SPOKEN] + [o for s in SPOKEN for o in s[1]]:
        owned_pairs.add((word, "contraction"))
    return owned_pairs
