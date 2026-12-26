"""lexicon-report.md: what the file holds, how much of spoken German it covers, and where it is weak."""
import json
import sqlite3

from fold import fold, opened

SAMPLE_WORDS = ("umfahren", "See", "Bank", "Handschuh", "Zeitung", "gehen", "aufstehen", "helfen", "warten", "dass",
                "daß", "Velo", "Jänner", "parkieren", "Gift", "bekommen", "Chef", "sie", "ihr", "der", "zum", "Masse",
                "Maße", "im", "zwei", "es", "viele", "alle", "einige", "mehrere", "beide", "erste", "Gericht", "Kater",
                "Messe", "Tenor", "Lache", "wußte", "reissen", "anstrengen", "strengt", "nachahmen", "ahmt")
BRIEF_EXPRESSIONS = (("Entscheidung", "eine Entscheidung treffen"), ("warten", "auf"), ("freuen", "auf"),
                     ("freuen", "über"), ("desto", "je"))
# Read at https://www.dwds.de/wb/<word> on 25 December 2026.
WEB_CHECK = {
    "umfahren": "DWDS has both verbs: fährt um, hat/ist umgefahren; umfährt, hat umfahren.",
    "See": "DWDS: two entries, der See and die See, both with the plural Seen.",
    "Bank": "DWDS: two entries, both die: plural Bänke and plural Banken.",
    "Handschuh": "DWDS: der, plural Handschuhe, parts Hand and Schuh.",
    "Zeitung": "DWDS: die, plural Zeitungen.",
    "gehen": "DWDS: geht, ging, ist gegangen.",
    "aufstehen": "DWDS: steht auf, stand auf, ist/hat aufgestanden.",
    "helfen": "DWDS: hilft, half, hat geholfen.",
    "warten": "DWDS: wartet, wartete, hat gewartet.",
    "dass": "DWDS: conjunction.",
    "daß": "DWDS leads to dass and calls daß an invalid spelling.",
    "Velo": "DWDS: das, plural Velos.",
    "Jänner": "DWDS: der, plural Jänner, mostly singular.",
    "parkieren": "DWDS: parkiert, parkierte, hat parkiert; mostly CH.",
    "Gift": "DWDS: das, plural Gifte; and die Gift, singular only. It does not show der Gift.",
    "bekommen": "DWDS: bekommt, bekam, hat/ist bekommen.",
    "Chef": "DWDS: der, plural Chefs.",
    "sie": "DWDS: two entries, singular feminine and plural.",
    "ihr": "DWDS: two entries, personal pronoun in the plural and possessive pronoun.",
    "der": "DWDS: definite article der, die, das.",
    "zum": "DWDS: preposition and article, zu and dem.",
    "Masse": "DWDS: die, plural Massen.",
    "Maße": "DWDS: plural of das Maß.",
    "viele": "DWDS: basic form viel.",
    "alle": "DWDS: two entries, the adjective (used up) and the pronoun.",
    "einige": "DWDS: indefinite pronoun with the basic form einige.",
    "mehrere": "DWDS: indefinite pronoun with the basic form mehrere.",
    "Gericht": "DWDS: two entries, both das, plural Gerichte.",
    "Kater": "DWDS: der, plural Kater, one entry; German Wiktionary has two.",
    "Messe": "DWDS: two entries, both die, plural Messen; German Wiktionary has one row, so it stays one word.",
    "Tenor": "DWDS: two entries, both der: plural Tenöre, and singular only.",
    "Lache": "DWDS: two entries, both die, plural Lachen, with a different sound.",
}
DEFAULTS = [
    "The weights learn from `gsd-train` only. Until build 2 they also learned from `gsd-dev`, the file the plain "
    "lookup is measured on.",
    "`means` of a false friend explains the English word in English. The usual ones are explained by hand, and pairs nobody "
    "mistakes are left out by hand (*gut, stark, dick*).",
    "`past`, `participle` and `present` come only from the tables of the sources. A form that one source marks as old, "
    "regional or colloquial, or that only one of the two has, is not taught; a second form needs 3% of the use of the first "
    "one. If the usual form is regular, nothing is stored. All other forms stay in `form/`.",
    "*mit, nach, zu, von, bei, aus, seit, gegenüber* always ask for dative, *für, durch, gegen, ohne, um* for accusative, "
    "*wegen* for genitive or dative. For the others English Wiktionary decides where the two disagree.",
    "The first meaning of the prepositions with two cases, of *um, nach, aber, mal, je, ob, denn, gleich* and of *Film, "
    "beschließen, zurücktreten* is set by hand; the sources give no sign which meaning is the usual one. An old meaning is "
    "never the first (*aufhören*).",
    "*gehen, kommen, sein, haben, machen, werden* make no expression with a bare preposition (*in etwas gehen*).",
    "The words of an expression carry `text`, the form it has in the expression (*altes* in *altes Haus*), and a gap names "
    "its case (`acc` for *jemanden* in *jemanden mal können*). The dictionary does not say that an address has no article.",
    "A false friend needs another German word that is explained with the English word. *Gymnasium* and *Wand* have none "
    "that is usual and are set by hand.",
    "The first meaning of *sein, haben, werden* and the modal verbs is set by hand. Meanings from English Wiktionary come "
    "before translations from the German one, and a meaning is named once.",
    "*weg* has no adjective of its own (passed out), so that *er ist weg* leads to the adverb (away, gone).",
    "The mark after `=` is the first English meaning without brackets and without a, an, the or to at its start.",
    "*alle, einige, mehrere, beide, viel, wenig, anderer, mancher, solcher, jeder* are determiners written by hand. "
    "Their use as pronouns has no entry of its own.",
    "An ordinal is a numeral with the basic form *erste*, as in German Wiktionary; the treebank writes *erst*.",
    "Verbs written in two words (*Recht haben*) are no verb entries.",
    "A base verb the sources give without a table (*ahmen, dachen*) takes its finite forms from the table of its "
    "separable verb (*nachahmen, abdachen*). Where neither has a table (*ansamen*), and for an old spelling whose usual "
    "word is regular (*theilen*), it gets the regular forms.",
    "A verb marked separable that also stands without a prefix (*machinieren*) gets no lines for a first piece, unless "
    "its participle has *ge* inside (*upgeloadet*).",
    "A word whose meanings are all archaic, obsolete or dated keeps only its basic form where a living word has the "
    "same form.",
    "Rows of one spelling, class and mark are two words only with two etymologies in German Wiktionary or in two "
    "etymology sections of English Wiktionary, and only if the second has a meaning that is not obsolete, historical, "
    "rare or regional. A second word without one is left out (*Auto*, order).",
    "Words of one spelling and class divide its count by their gender in `gsd-train` (from 5 cases on) and by the "
    "subtitle count of their plurals (*Mütter*, *Muttern*), and by the number of translations German Wiktionary has for "
    "them. Five are set first by hand: *das Mal* (time), *das Plastik, das Pony, das Center, der Single*.",
    "The forms of a variant spelling carry the id of the usual word (*reisst* is `reißen/verb`). The variant keeps its "
    "entry with `variantOf`. A variant with a meaning of its own (*bummeln*, listed as an old form of *baumeln*) stays "
    "a word. The treebank keeps old spellings as basic forms (*daß, Prozeß*), so each of them counts there as a mistake.",
    "A variant with its own table that other verbs are built on (*kucken* in *wegkucken*, *endigen* in *beendigen*) keeps "
    "its forms and is their `base`, unless it only differs in *ß* (*reissen*).",
]
CONTRACT_CHANGES = [
    "In `README.md`, \"An entry\": each alternative in `contracts` is a list of `{\"text\", \"id\", \"codes\"}`, not of ids.",
    "In `README.md`, \"A line of form/\": the line of a variant spelling has the id of the usual word.",
]
WEAKNESSES = [
    "*Messe* is one word: German Wiktionary has one row for it and tells the origins apart only inside its text.",
    "*haten* (to hate, from English) stays a verb: English Wiktionary gives it a meaning and a full table.",
    "Words of one spelling, gender and plural (*Gericht*, *Kater*) share their count by the number of their "
    "translations, which is only a rough sign of use.",
    "The treebank is news, reviews and wiki. Where it knows a form, its shares also decide for spoken German.",
    "First names and English words of the subtitles (*John*, *Mr.*, *the*) have no form line. Some abbreviations and "
    "names have a line but no meaning.",
    "The false friends are found by rule. The list was read once as a whole.",
    "*fahren* starts with *to go at speed*, because English Wiktionary lists it first in one single etymology section.",
    "*ansamen* and the old spelling *mittheilen* are not found in two pieces. The obsolete base *samen* leaves *samt* and "
    "*samte* to living words.",
    "*radfahren* and *probefahren* have the base *fahren*, but no entry in `joins/`, because the data writes their "
    "first part with a capital (*fährt Rad*).",
    "Short words that the sources only explain as a shortening and give without a table (*Sani, Defi*) are missing, and "
    "so is *euere*.",
    "The mistakes on `gsd-dev` were read while the weights were changed, so its numbers are not those of an unseen text.",
]


class Lexicon:
    def __init__(self, path):
        self.db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
        self.cache = {}

    def get(self, key: str):
        row = self.db.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()
        return row[0] if row else None

    def entry(self, name: str):
        if name not in self.cache:
            value = self.get("entry/" + name)
            self.cache[name] = opened(value) if value else None
        return self.cache[name]

    def lines(self, word: str) -> list[list[str]]:
        value = self.get("form/" + fold(word))
        return [line.split("\t") for line in value.decode().split("\n")] if value else []

    def meaning(self, name: str, depth: int = 0) -> bool:
        entry = self.entry(name)
        if not entry:
            return False
        if entry.get("senses") or entry.get("contracts"):
            return True
        return depth < 2 and bool(entry.get("variantOf")) and self.meaning(entry["variantOf"], depth + 1)


def coverage(lexicon: Lexicon, subtitles, limits=(5000, 20000)) -> dict:
    words = []
    with open(subtitles, encoding="utf-8") as stream:
        for line in stream:
            word, _, count = line.rstrip("\n").rpartition(" ")
            words.append((word, int(count)))
            if len(words) >= max(limits):
                break
    out = {}
    missing_form, missing_meaning = [], []
    for limit in limits:
        formed = meant = 0
        for rank, (word, count) in enumerate(words[:limit], 1):
            lines = lexicon.lines(word)
            if lines:
                formed += 1
                if any(lexicon.meaning(line[0]) for line in lines):
                    meant += 1
                elif limit == max(limits) and len(missing_meaning) < 80:
                    missing_meaning.append((rank, word, count, [line[0] for line in lines[:3]]))
            elif limit == max(limits) and len(missing_form) < 80:
                missing_form.append((rank, word, count))
        out[limit] = (formed, meant)
    return {"shares": out, "missingForm": missing_form, "missingMeaning": missing_meaning}


def table(rows, header) -> list[str]:
    out = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    out += ["| " + " | ".join(str(cell).replace("|", "\\|") for cell in row) + " |" for row in rows]
    return out


def write(path, lexicon_path, data: dict) -> None:
    lexicon = Lexicon(lexicon_path)
    summary, counts, merge_stats = data["summary"], data["counts"], data["merge"]
    cover = coverage(lexicon, data["subtitles"])
    md = ["# German lexicon: build report", ""]
    md += [f"- File: `lexicon.sqlite`, {data['size']:,} bytes ({data['size'] / 1048576:.1f} MiB), "
           f"sha256 `{data['sha256']}`",
           f"- Built in {data['seconds']} s by `python3 -I tools/prepare-german.py build`.",
           f"- Entries {summary['entries']:,}, form keys {summary['forms']:,}, joins {summary['joins']:,}, "
           f"expressions {summary['expressions']:,} under {summary['expressionKeys']:,} keys, "
           f"largest value {summary['largestValue']:,} bytes.", ""]
    md += ["## Sources", ""] + table(
        [(s["file"], s["sha256"][:16] + "…", "yes" if s["pinned"] else "NO, not in data-pin.json", s["license"])
         for s in data["sources"]], ("File", "sha256", "Pinned", "Licence")) + [""]
    md += ["## Entries by class", ""] + table(sorted(summary["classes"].items(), key=lambda kv: -kv[1]), ("Class", "Entries")) + [""]
    md += ["## Coverage of the subtitle list", ""]
    for limit, (formed, meant) in cover["shares"].items():
        md.append(f"- Top {limit:,} words: {formed / limit:.1%} have a form line, {meant / limit:.1%} also a meaning.")
    md += ["", "### Most frequent words without a form line", ""]
    md += table(cover["missingForm"], ("Rank", "Word", "Count"))
    md += ["", "### Most frequent words with a form line but no meaning", ""]
    md += table([(r, w, c, ", ".join(ids)) for r, w, c, ids in cover["missingMeaning"]], ("Rank", "Word", "Count", "Analyses"))
    md += ["", "## The two Wiktionaries", ""]
    c = merge_stats.counts
    md += [f"- Gender compared on {c['genderCompared']:,} nouns, disagree on {c['genderDisagree']:,}; "
           f"taken from English where German had none: {c['genderFromEnglish']:,}.",
           f"- Plural compared on {c['pluralCompared']:,} nouns, disagree on {c['pluralDisagree']:,}; "
           f"taken from English where German had none: {c['pluralFromEnglish']:,}.",
           f"- English entries with no German partner: {c['englishOnly']:,} kept, {c['englishObsoleteSkipped']:,} "
           f"skipped because all their senses are obsolete or archaic and a German entry of that spelling exists.",
           f"- Data entries replaced by the closed list: {c['replacedBySmallWords']:,}.", "",
           "Gender disagreements (German first, it wins):", ""]
    md += table(merge_stats.gender_disagreements, ("Word", "German", "English"))
    md += ["", "Plural disagreements (German first, it wins):", ""]
    md += table(merge_stats.plural_disagreements, ("Word", "German", "English"))
    md += ["", "## Endings measured in the dictionary", "",
           "A rule is used only where it holds for at least 98 percent of at least 50 nouns.", ""]
    md += table([(f"-{e}", r["nouns"], r.get("gender", ""), f"{r.get('genderShare', 0):.1%}", "yes" if r["genderRule"] else "",
                  r["withPlural"], "+".join(r.get("plural", [])) if r.get("plural") else "", f"{r.get('pluralShare', 0):.1%}",
                  "yes" if r["pluralRule"] else "") for e, r in data["endings"].items()],
                ("Ending", "Nouns", "Gender", "Share", "Rule", "With plural", "Plural (off, on)", "Share", "Rule"))
    md += ["", "## Counts of the build", ""]
    md += table(sorted(dict(counts).items()) + sorted((f"staged rows {k}", v["lines"]) for k, v in data["staged"].items()), ("What", "Count"))
    alone = summary["withoutBase"]
    md += ["", "## Separable verbs without a base verb", "",
           f"{len(alone)} verbs. Their finite forms and imperatives without the prefix have a line of the verb itself, with "
           "codes that end in `-`.", "", ", ".join(name.split("/")[0] for name in alone)]
    md += ["", "## False friends found in the data", ""]
    md += table([(f["id"], f["word"], f["means"], f["other"]) for f in summary["falseFriends"]],
                ("Entry", "Looks like", "which means", "the meaning of"))
    md += ["", "## Fixed expressions of the brief", ""]
    for word, needle in BRIEF_EXPRESSIONS:
        value = lexicon.get("expression/" + fold(word))
        found = [item for item in json.loads(value)] if value else []
        hits = [item for item in found if needle in item["name"]]
        md.append(f"- `expression/{fold(word)}` with “{needle}”: " + ("; ".join(
            f"*{item['name']}* = {', '.join(item['senses'][0]['glosses'])}" for item in hits[:4]) or "NOT FOUND"))
    md += ["", "## Sample words: entries and form lines", ""]
    for word in SAMPLE_WORDS:
        md += [f"### {word}", ""]
        for name, entry in summary["samples"].get(word, []):
            shown = dict(entry)
            if len(shown.get("senses", [])) > 6:
                shown["senses"] = shown["senses"][:6] + [f"… {len(entry['senses']) - 6} more"]
            md += [f"`entry/{name}`", "", "```json", json.dumps(shown, ensure_ascii=False, indent=None), "```", ""]
        lines = lexicon.lines(word)
        md += [f"`form/{fold(word)}` ({len(lines)} lines)", "", "```"] + ["\t".join(line) for line in lines[:20]]
        md += (["…"] if len(lines) > 20 else []) + ["```", ""]
        if word in WEB_CHECK:
            md += [f"Checked on the web: {WEB_CHECK[word]}", ""]
    for title, items in (("DEFAULT choices", DEFAULTS), ("Changes the contract needs", CONTRACT_CHANGES),
                         ("Known weaknesses", WEAKNESSES)):
        md += [f"## {title}", ""] + [f"- {item}" for item in items] + [""]
    path.write_text("\n".join(md) + "\n", encoding="utf-8")
