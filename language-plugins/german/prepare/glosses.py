"""What the French and the Russian Wiktionary say about German words, as short meanings: their pages of German words
(`page`) and their own words turned round (`turned`). Only what they wrote is used; a text is cut, never reworded."""
import gzip
import json
import re
import unicodedata
from collections import defaultdict
from itertools import takewhile

import dewiktionary
from labels import regions_of, sense_tags

CLASSES = {**dewiktionary.CLASSES, "name": "noun", "article": "article", "contraction": "contraction", "abbrev": "abbreviation"}
MAX_TEXT, MAX_NOTE = 200, 300
# German that was left inside a foreign text: les gens oder; à, teilweise ohne Übersetzung.
GERMAN = re.compile(r"\b(?:oder|ohne|auch|zum|zur|nach|mit|bei|und|für|von|wie|als|sich|jemand\w*|jmdm?|etwas|nichts|beispiel|nicht|der|die|das|dem|den|"
                    r"eine?[mnrs]?|ist|im|auf|wird|h(?:er|in)(?:ein|aus|um|auf|ab|unter|über))\b", re.IGNORECASE)
WORDS = {"fr": 4, "ru": 4, "en": 6}
STRESS = "\u0301"
# How each Wiktionary writes the labels of a meaning, beside the tags that the extract already knows.
LABELS = {
    "fr": {"familier": "colloquial", "familiar": "colloquial", "populaire": "colloquial", "argot": "slang", "vulgaire": "vulgar",
           "péjoratif": "derogatory", "vieilli": "dated", "désuet": "obsolete", "archaïsme": "archaic", "Ancient": "archaic",
           "soutenu": "formal", "littéraire": "literary", "extrêmement rare": "rare", "peu usité": "rare", "euphemism": "euphemistic",
           "pronominal": "reflexive", "réfléchi": "reflexive", "transitif": "transitive", "intransitif": "intransitive",
           "impersonnel": "impersonal", "plaisanterie": "humorous", "analogy": "figurative", "metonymically": "figurative"},
    "ru": {"разг": "colloquial", "фам": "colloquial", "жарг": "jargon", "груб": "vulgar", "вульг": "vulgar", "неценз": "vulgar",
           "бран": "derogatory", "презр": "derogatory", "пренебр": "derogatory", "неодобр": "derogatory", "устар": "obsolete",
           "истор": "historical", "ист": "historical", "перен": "figurative", "поэт": "literary", "книжн": "literary",
           "высок": "formal", "редк": "rare", "шутл": "humorous", "ирон": "ironic", "диал": "dialectal", "рег": "regional",
           "эвф": "euphemistic", "детск": "childish"}}
REGIONS = {"Suisse": "CH", "Autriche": "AT", "Liechtenstein": "LI", "австр": "AT", "австрийск": "AT", "швейц": "CH",
           "ю.-нем": "DE-S", "южн.-нем": "DE-S", "бав": "DE-S", "с.-нем": "DE-N"}
RUSSIAN_LABEL = re.compile(r"^((?:[а-яё]+\.?-)?[а-яё]+)\.(?:,? |$)")
# What stands behind a word on a page and is no meaning: propre. → voir sauber; mais — Note d’usage.
LEFTOVER = re.compile(r"(?i)\s*(?:→|— |\bnotes? d['’]usage|\\).*$")
GRAMMAR = re.compile(r"^(?i:(transitif|intransitif|réfléchi|pronominal|impersonnel))(?:(?:,| et| ou)(?: \w+if)?)* (?!et |ou )(?=\w)")
# Contraction de von dem: du. Contraction de in dem (« dans le »), sens spatial.
CONTRACTION = re.compile(r"(?i)contraction de [^:(]+(?:\(«\s*([^»]+?)\s*»\)|:\s*(.+))")
ONLY = re.compile(r"(?i)[\s,(]*\bau (pluriel|singulier) uniquement\b[\s:,)]*")
NO_TRANSLATION = re.compile(r"(?i)^(?:(?:sans|autres?) traductions?\b|autres? sens$|sens général d|définition manquante|exemples? d['’]utilisation|ne se traduit|intraduisible|не переводится)")
SYNONYM = re.compile(r"(?i)^synonyme d(?:e |['’])([^\s,;(]+?)\.?$")
TWICE = re.compile(r"\b(que|de|le|la|les|un|une|à|et) \1\b")
# A sentence about the word instead of a word.
EXPLAINS = {"fr": re.compile(r"(?i)^(?:l[ea] |l['’]|une? )?(?:qui |que |(?:suf|pré)fixe |employée?,? (?:avec|pour|comme|surtout|dans (?!une? ))|relati(?:f|ve) (?:à|aux?) |(?:action|fait|manière|sorte|type|ensemble) d(?:es? |['’])|état d['’](?:être|une?) |"
                             r"personne (?:qui|d|ayant|chargée|à)|nom (?:de (?!famille|domaine|guerre|jeune|baptême|plume)|d['’]une? |donné)|ancien nom|"
                             r"(?:indique|désigne|souligne|intensifie|renforce|caractérise|exprime|introduit|sert)(?: |$)|(?:utilisée?s?|suivie?) |marque (?:l[ae' ’]|un)|"
                             r"terme (?:d|qui|pour|utilisé|général|courtois|péjoratif)|se dit|forme (?:d|abrégée|contractée|courte|verbale)|"
                             r"mot (?:qui|pour|utilisé|servant)|particule (?:qui|verbale|séparable|modale|indiqu|de |d['’])|pronom (?:qui|utilisé|pour|de )|verbe (?:qui|pour|utilisé)|"
                             r"(?:première|deuxième|troisième) personne|(?:variante|féminin|pluriel|abréviation|contraction|modalité|possesseur|habitante?s?|synonyme|comparatif|superlatif|racine) "
                             r"(?:ortho|rég|des? |du |d['’])|celui |celle |ce qui |quelque chose |quelqu['’]un (?:qui|de |d['’])|au subjonctif|en subjonctif|(?:en )?parlant d|"
                             r"invariable |bitransitif|avec (?:l['’]|le |un )(?:accusatif|datif|génitif|infinitif|complément|verbe)|dans (?:le sens|l['’]expression|la locution|les expressions)|avec (?:zu|würde|aus|mit|um|von|haben|sein)\b|verbe de |expression (?:polie|de )|pour exprimer |forme exclamative|possesseur|dans un contexte|on dit$|juron$|conjugué|au sens |sens (?:temporel|spatial|figuré)|parfois$|(?:surtout|souvent) (?:en|dans|avec|pour) |par opposition )"),
            "ru": re.compile(r"(?i)^(?:безличн|употр|указывает|выражает|обозначает|образует|служит |частица|относящ|сокр|форма |см\. |то же)"),
            "en": re.compile(r"(?i)^(?:used |indicates|expresses|forms |a (?:particle|word|term) )")}


def clean(text: str) -> str:
    text = unicodedata.normalize("NFC", re.sub(r"\^\([^)]*\)|&lsqb;|&rsqb;|&nbsp;", " ", text))
    text = re.sub(r"‚[^‘]*‘", " ", text)
    text = re.sub(r"\b([cdjlmnst]|qu)(['’]) (?=[a-zà-ÿ])", r"\1\2", re.sub(r"\[[^\]]*\]", " ", text))
    text = "".join(c for c in text if unicodedata.category(c) not in ("Cc", "Cs", "Zl", "Zp", "Cf"))
    text = re.sub(r"\s+([,;.)])", r"\1", re.sub(r"\(\s+", "(", " ".join(text.split())))
    return re.sub(r"\(\s*[?.,;]*\s*\)", "", text).replace("´", "’").strip(" ,;:/.·–—=*")


def key(text: str, language: str) -> str:
    """What two texts have in common that say the same: without article, reflexive pronoun, stress and signs."""
    text = re.sub(r"\([^)]*\)", " ", text).lower().replace("’", "'").replace(STRESS, "").replace("ё", "е")
    text = " ".join(re.findall(r"[\w'-]+", text))
    pattern = {"fr": r"^(?:(?:le|la|les|un|une|des|du|se|être) |l'|s'|d')", "en": r"^(?:to be|to|the|an?|be) ", "ru": r"^$"}[language]
    return re.sub(pattern, "", text) or text


def without_notes(text: str) -> tuple[str, list[str]]:
    """A text and what stands in brackets in it."""
    notes = [note.strip(" ,;:.") for note in re.findall(r"\(([^()]*)\)", text)]
    return clean(re.sub(r"\([^()]*\)", " ", text)), [note for note in notes if len(note) > 1]


def pieces(text: str) -> list[str]:
    text = TWICE.sub(r"\1", re.sub(r"(?i)\s+oder$|[\s,…]*\betc\b\.?", "", text))
    return [one for piece in re.split(r"[;,/]| \| |\. (?=\w{4})", text) if (one := clean(piece)) and re.search(r"\w", one)]


def is_whole(text: str) -> bool:
    """Not one half of a bracket, no phonetic writing, and no part of a web address (j%C3%A4germeister)."""
    return not re.search(r"[()\[\]{}<>|~=\\]| \+ |^zu | (?:transitif|intransitif)$|%[0-9A-F]{2}", text)


def plain_spelling(text: str) -> str:
    """Without the marks that French writes or leaves out: boîte and boite, cœur and coeur are both right."""
    return text.lower().replace("’", "'").replace("œ", "oe").translate(str.maketrans("îïûü", "iiuu"))


def sound(text: str) -> str:
    """What a French word and its usual misspellings have in common: etre, attrapper, quelquonque, enbarquement, au dessus.
    An accent at the end stays, because casse is not cassé, and so does ss, because caser is not casser."""
    text = plain_spelling(text)
    end = re.search(r"[éèê]e?s?$", text)
    text, end = (text[:end.start()], end[0]) if end else (text, "")
    text = "".join(c for c in unicodedata.normalize("NFKD", text) if not unicodedata.combining(c))
    text = re.sub(r"^(au|par|vis|vis-a) (?=\w)", r"\1-", re.sub(r"^vis a vis$", "vis-a-vis", text))
    text = re.sub(r"n(?=[bp])", "m", re.sub(r"qu(?=[aeio])|c(?![eiyh])", "k", re.sub(r"([b-df-hj-np-rtv-z])\1", r"\1", text)))
    return text + end


class Gloss:
    """One meaning of a page: its words, or an explanation if it has none. A longer phrase that says the same (se promener
    sans but précis) counts as an explanation too, but `says` that it may stand for a word that has nothing else."""

    def __init__(self, words: list[str], notes: list[str], labels: list[str], regions: list[str], explains: bool, says: bool, contracts: bool = False):
        self.words, self.notes, self.labels, self.regions, self.explains, self.says = words, notes, labels, regions, explains, says
        # The words stand for both parts of a contraction: du for vom, not le for am before a date.
        self.contracts = contracts


def is_german(text: str, lemma: str) -> bool:
    """in Ordnung: correct explains an expression, not the word."""
    words = text.split()
    return bool(GERMAN.search(text)) and (len(words) > 1 or not GERMAN.sub("", text)) or len(words) > 1 and lemma.islower() and lemma in text.lower().split()


def gloss(text: str, language: str, tags: list[str], lemma: str = "") -> Gloss | None:
    labels, regions = sense_tags(tags), regions_of(tags)
    for tag in tags:
        lowered = tag if tag in LABELS.get(language, {}) else tag.lower()
        labels += [LABELS[language][lowered]] if lowered in LABELS.get(language, {}) else []
        regions += [REGIONS[tag.rstrip(".")]] if tag.rstrip(".") in REGIONS else []
    text = unicodedata.normalize("NFC", text).strip()
    while language == "ru" and (found := RUSSIAN_LABEL.match(text)):
        labels += [LABELS["ru"][found[1]]] if found[1] in LABELS["ru"] else []
        regions += [REGIONS[found[1]]] if found[1] in REGIONS else []
        text = text[found.end():]
    text = re.sub(r"(?i)^(?:ou|et) (?=\w)", "", LEFTOVER.sub("", re.sub(r"\([^()]*→[^()]*\)", " ", text)))
    contracts = language == "fr" and CONTRACTION.match(text)
    if contracts:
        text = contracts[1] or contracts[2]
    if language == "fr" and (found := ONLY.search(text)):
        labels.append({"pluriel": "plural-only", "singulier": "singular-only"}[found[1].lower()])
        text = ONLY.sub(" ", text)
    head, notes = without_notes(clean(text))
    if language == "fr" and (found := GRAMMAR.match(head)):
        labels.append(LABELS["fr"][found[1].lower()])
        head = head[found.end():]
    labels += [LABELS[language][note.lower()] for note in notes if note.lower() in LABELS.get(language, {})]
    notes = [note for note in notes if note.lower() not in LABELS.get(language, {})]
    if language == "ru" and (found := re.match(r"^[^а-яё]*[A-Za-zÄÖÜäöüß~][^а-яё]*", head, re.IGNORECASE)):
        notes.insert(0, clean(found[0]))
        head = clean(head[found.end():])
    if language == "fr" and (found := re.match(r"^([^:]{1,50}?) ?: (.+)$", head)) and len(found[1].split()) <= WORDS["fr"]:
        if is_german(found[1], lemma) or lemma in found[1].split()[1:]:
            return None
        if EXPLAINS["fr"].match(found[1]) or re.match(r"(?i)(?:avec|souvent) |(?:concrètement|globalement|extérieurement|plus généralement|personnification)$", found[1]):
            head = clean(found[2])
        else:
            notes.append(clean(found[2]))
            head = clean(found[1])
    words = pieces(head)
    # Herz is a family name too, but that is no meaning of the word.
    if not words or NO_TRANSLATION.match(head) or head.lower().startswith("nom de famille") and "name" not in lemma.lower() or language == "ru" and not re.search("[а-яё]", head, re.IGNORECASE):
        return None
    # "seulement, exprime une référence exclusive": the word stays, the remark goes.
    named = [word for word in takewhile(lambda word: not EXPLAINS[language].match(word), words) if len(word.split()) <= WORDS[language]]
    explains = not named or named[0] != words[0] or bool(EXPLAINS[language].match(head))
    if not explains and len(named) < len(words):
        # "Pour, devant un verbe ; il devient un substantif (dont le genre est neutre)": a bracket behind the last word is about the remark.
        remark = text.find(words[len(named)])
        notes = [note for note in notes if remark < 0 or text.find(note) < remark]
    words = [head] if explains else named
    words = [word for word in dict.fromkeys(words) if len(word) <= MAX_TEXT and is_whole(word)]
    if not words:
        return None
    return Gloss(words, [n for n in dict.fromkeys(notes) if n and len(n) <= MAX_NOTE][:2], list(dict.fromkeys(labels)),
                 sorted(set(regions)), explains, not EXPLAINS[language].match(head) and len(head.split()) <= 2 * WORDS[language], bool(contracts))


class Pages:
    def __init__(self, language: str):
        self.language = language
        # German word -> [(class, gender, [Gloss])], in the order of the page.
        self.page = defaultdict(list)
        # German word -> [(class, foreign word, number of the meaning, place in the list of translations)].
        self.turned = defaultdict(list)
        # German word -> the usual word of which its page only says that it is a synonym.
        self.leads = defaultdict(list)
        # Foreign noun -> gender, and whether an h at its start is spoken as a break (le héros).
        self.gender, self.breaks, self.plural, self.unchanging = {}, {}, set(), set()
        # Foreign word -> its first explanation, the German words for it, and how it is written.
        self.own = {}
        self.written = set()
        # Foreign words that are familiar, slang or vulgar in their first living meaning (flic), with that label, and those that
        # are vulgar only in their second (baiser, boule), without one.
        self.coarse = {}
        # Those with an entry that begins without such a label: boule is a ball, whatever its homograph means.
        self.plain = set()
        # Foreign word -> class -> the label of its first meaning, or "" if that has none (apathique) or more than one living
        # meaning has none (bousculer). One is allowed: flic, mec and marrant have a rare neutral use.
        self.familiar = {}

    def read(self, path) -> "Pages":
        with gzip.open(path, "rt", encoding="utf-8") as lines:
            for line in lines:
                row = json.loads(line)
                cls = CLASSES.get(row.get("pos"), row.get("pos"))
                if row["lang_code"] == "de":
                    self.german(row, cls)
                else:
                    self.foreign(row, cls)
        return self

    def german(self, row: dict, cls: str) -> None:
        tags = row.get("tags", [])
        found = []
        for sense in row.get("senses", []):
            said = sense.get("tags", []) + sense.get("raw_tags", [])
            if sense.get("form_of") or sense.get("alt_of") or not sense.get("glosses") or {"form-of", "alt-of", "no-gloss"} & set(said + tags):
                continue
            if lead := SYNONYM.match(sense["glosses"][-1]):
                self.leads[row["word"]].append(lead[1])
                continue
            one = gloss(sense["glosses"][-1], self.language, said, row["word"])
            if one and not any(is_german(word, row["word"]) for word in one.words):
                found.append(one)
        if found:
            gender = [article for tag, article in dewiktionary.GENDER_ARTICLE.items() if tag in tags]
            self.page[row["word"]].append((cls, gender, found, row.get("pos") == "name"))

    def foreign(self, row: dict, cls: str) -> None:
        word, tags = row["word"], row.get("tags", [])
        self.written.add(word)
        if cls == "article" and "plural" in tags:
            self.plural.add(word)
        if cls == "noun":
            gender = [short for tag, short in (("masculine", "m"), ("feminine", "f")) if tag in tags]
            self.gender.setdefault(word, set()).update(gender)
            if {"plural", "plural-only"} & set(tags):
                (self.unchanging if {"singular", "invariable"} & set(tags) else self.plural).add(word)
            ipa = " ".join(sound.get("ipa", "") for sound in row.get("sounds", []))
            if "h aspiré" in ipa or "h muet" in ipa:
                self.breaks[word] = "h aspiré" in ipa
        glosses = [sense["glosses"][-1] for sense in row.get("senses", []) if sense.get("glosses")]
        said = [set(sense_tags(sense.get("tags", []))) | {LABELS.get(self.language, {}).get(tag) for tag in sense.get("tags", [])} for sense in row.get("senses", [])]
        living = [labels for labels in said if not labels & {"dated", "obsolete", "archaic", "historical"}]
        if said:
            registers = ("vulgar", "slang", "colloquial")
            first = next((label for label in registers if label in said[0]), "")
            classes = self.familiar.setdefault(key(word, self.language), {})
            classes[cls] = classes.get(cls, first) if first and sum(not labels & set(registers) for labels in living) <= 1 else ""
        living = living[:2]
        if living:
            one, label = key(word, self.language), next((label for label in ("vulgar", "slang", "colloquial") if label in living[0]), "")
            if label or "vulgar" in living[-1]:
                self.coarse[one] = "" if one in self.plain else self.coarse.get(one, label)
            if not label:
                self.plain.add(one)
                self.coarse.update({one: ""} if one in self.coarse else {})
        german = []
        senses: dict[str, int] = {}
        for translation in row.get("translations", []):
            if translation.get("lang_code") == "de" and (target := translation.get("word")):
                number = senses.setdefault(translation.get("sense", ""), len(senses))
                place = sum(1 for _, n in german if n == number)
                german.append((target, number))
                self.turned[target].append((cls, word, number, place))
        self.own.setdefault((word, cls), (glosses[:2], german))
