"""Tests every line of the table "What must be right" with the real dictionary in the real host.

Usage: python3 -I language-plugins/german/measure/table.py

Each example names what must be found at which words, and what must not be found. Exits with 1 if a line fails.
"""
from pathlib import Path
import sys
import urllib.parse

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

UMFAHREN = ("word/umfahren/verb/sep", "word/umfahren/verb/insep")
# line, sentence, {words of the sentence: names that must stand there}, parts of names that must not be found
EXAMPLES = [
    ("two pieces", "Er fährt den Baum um.", {"fährt+um": UMFAHREN[:1]}, UMFAHREN[1:]),
    ("two pieces", "Er steht jeden Tag um sechs auf.", {"steht+auf": ["word/aufstehen/verb/sep"]}, []),
    ("two pieces", "Sie hat einen Apfel gegessen.", {"gegessen": ["word/essen/verb"], "hat+gegessen": ["rule/perfect"]}, []),
    ("two pieces", "Je mehr ich lese, desto besser verstehe ich es.", {"Je+desto": ["rule/je-desto"]}, []),
    ("two readings", "Ich will den Baum umfahren.", {"umfahren": UMFAHREN}, []),
    ("two readings", "Er umfährt den Baum.", {"umfährt": UMFAHREN[1:]}, UMFAHREN[:1]),
    ("one spelling", "Der See ist tief.", {"See": ["word/See/noun/der"]}, ["See/noun/die"]),
    ("one spelling", "Die See ist rau.", {"See": ["word/See/noun/die"]}, ["See/noun/der"]),
    ("one spelling", "Die Bänke im Park sind nass.", {"Bänke": ["word/Bank/noun/die/Bänke"]}, ["Banken"]),
    ("one spelling", "Die Banken sind geschlossen.", {"Banken": ["word/Bank/noun/die/Banken"]}, ["Bänke"]),
    ("glued", "Der Handschuh ist weg.", {"Handschuh": ["word/Handschuh/noun/der"]}, ["Schuh/noun/der/"]),
    ("glued", "Das Arbeitszimmer ist klein.", {"Arbeitszimmer": ["word/Arbeitszimmer/noun/das"]}, []),
    ("glued", "Der Haupt- und Nebensatz sind kurz.",
     {"Haupt-": ["word/Hauptsatz/noun/der"], "Nebensatz": ["word/Nebensatz/noun/der"]}, []),
    ("glued", "Die Donaudampfschifffahrt ist alt.", {"Donaudampfschifffahrt": []}, ["Donaudampf"]),
    ("glued", "Die Kaffeetassensammlung ist groß.",
     {"Kaffeetassensammlung": [], "Kaffeetassen": ["word/Kaffeetasse/noun/die"], "sammlung": ["word/Sammlung/noun/die"]}, []),
    ("parts that mislead", "Ich habe nichts vernommen.", {"vernommen": ["word/vernehmen/verb/insep"]}, ["word/nehmen"]),
    ("parts that mislead", "Er benimmt sich gut.", {"benimmt": ["word/benehmen/verb/insep"]}, ["word/nehmen"]),
    ("many jobs", "Sie kommt morgen.", {"Sie": ["word/sie/pronoun/3s"]}, ["word/Sie/"]),
    ("many jobs", "Kommen Sie morgen?", {"Sie": ["word/Sie/pronoun"]}, ["word/sie/"]),
    ("many jobs", "Ihr kommt morgen.", {"Ihr": ["word/ihr/pronoun"]}, ["determiner"]),
    ("many jobs", "Der Mann, der dort steht, ist alt.", {"Der": ["word/der/article"], "der": ["word/der/pronoun/rel"]}, []),
    ("many jobs", "Die Lehrer lachen.", {"Lehrer": ["word/Lehrer/noun/der"]}, []),
    ("gaps", "Er hat eine schwere Entscheidung getroffen.",
     {"eine+Entscheidung+getroffen": ["expression/eine Entscheidung treffen"]}, []),
    ("gaps", "Ich warte schon lange auf dich.", {"warte+auf": ["expression/auf etwas warten"]}, []),
    ("gaps", "Ich freue mich auf den Urlaub.", {"freue+mich+auf": ["expression/sich auf etwas freuen"]}, []),
    ("gaps", "Sie freut sich über das Geschenk.", {"freut+sich+über": ["expression/sich über etwas freuen"]}, []),
    ("spelling", "Morgen fahren wir los.", {"Morgen": ["word/morgen/adverb"]}, ["Morgen/noun"]),
    ("spelling", "Ich weiss, daß er kommt.", {"weiss": ["word/wissen/verb"], "daß": ["word/dass/conjunction"]}, []),
    ("spelling", "Das Maedchen ist muede.", {"Maedchen": ["word/Mädchen/noun/das"], "muede": ["word/müde/adjective"]}, []),
    ("spelling", "Wir brauchen eine Entschei-\ndung.", {"Entschei-\ndung": ["word/Entscheidung/noun/die"]}, []),
    ("regions", "Er fährt mit dem Velo auf der Strasse.",
     {"Velo": ["word/Velo/noun/das"], "Strasse": ["word/Straße/noun/die"]}, []),
    ("regions", "Im Jänner darf man hier parkieren.", {"Jänner": ["word/Jänner/noun/der"], "parkieren": ["word/parkieren/verb"]}, []),
    ("spoken", "Ich hab's.", {"hab": ["word/haben/verb"], "'s": ["word/es/pronoun"]}, []),
    ("spoken", "Gibt's hier 'ne Toilette?", {"Gibt": ["word/geben/verb"], "'ne": ["word/ein/article"]}, []),
    ("spoken", "Das macht nix.", {"nix": ["word/nix"]}, []),
    ("spoken", "Biste müde?", {"Bist": ["word/sein/verb"], "e": ["word/du/pronoun"]}, []),
    ("spoken", "Ich hab 'nen Hund.", {"'nen": ["word/ein/article"]}, []),
    ("spoken", "Hab keine Zeit.", {"": ["word/ich/pronoun"]}, []),
    ("false friends", "Das Gift wirkt schnell.", {"Gift": ["word/Gift/noun/das"]}, []),
    ("false friends", "Ich bekomme einen Brief.", {"bekomme": ["word/bekommen/verb/insep"]}, []),
    ("false friends", "Also gehen wir.", {"Also": ["word/also/adverb"]}, []),
    ("false friends", "Der Chef ist krank.", {"Chef": ["word/Chef/noun/der"]}, []),
]
# line, item, the label of a fact it must have, and a word in the value
FACTS = [
    ("regions", "Velo/noun/das", "Used in", "Switzerland"),
    ("regions", "Jänner/noun/der", "Used in", "Austria"),
    ("regions", "parkieren/verb", "Used in", "Switzerland"),
    ("false friends", "Gift/noun/das", "Do not confuse with", "gift"),
    ("false friends", "bekommen/verb/insep", "Do not confuse with", "become"),
    ("false friends", "also/adverb", "Do not confuse with", "also"),
    ("false friends", "Chef/noun/der", "Do not confuse with", "chef"),
    ("glued", "Handschuh/noun/der", "Gender", "Schuh"),
]


def words_at(found: list[host.Found], text: str, words: str) -> list[str] | None:
    data = text.encode()
    wanted = words.split("+")
    out = None
    for one in found:
        if [data[start:end].decode() for start, end in one.places] == wanted:
            out = (out or []) + [urllib.parse.unquote(name.split(":", 1)[1]) for name in one.names]
    return out


def main() -> None:
    failures: dict[str, list[str]] = {line: [] for line, *_ in EXAMPLES}
    found, errors = host.read([text for _, text, *_ in EXAMPLES])
    if errors:
        raise SystemExit(f"refused: {errors}")
    for (line, text, wanted, forbidden), entries in zip(EXAMPLES, found):
        every = [urllib.parse.unquote(name) for one in entries for name in one.names]
        for words, names in wanted.items():
            there = words_at(entries, text, words)
            if there is None or not names and there or any(not any(t.startswith(n) for t in there) for n in names):
                failures[line].append(f"{text!r}: {words!r} is {there}, wanted {list(names)}")
        failures[line] += [f"{text!r}: finds {name}" for name in every for part in forbidden if part in name]
    asked = [{"call": "links", "input": {"of": "items", "items": [f"de:word/{item}"], "seen": []}}
             for _, item, *_ in FACTS]
    # The labels and the false friends are those of the English pack.
    for (line, item, label, value), answer in zip(FACTS, host.call(asked, chosen=host.packs(host.ENGLISH))):
        items = answer.get("ok", {}).get("items", [])
        facts = [fact for one in items for fact in one.get("facts", []) if fact["label"] == label]
        if not any(value in text for fact in facts for text in fact["values"]):
            failures[line].append(f"{item}: {label!r} is {[fact['values'] for fact in facts]}, wanted {value}")
    for line, wrong in failures.items():
        print("FAIL" if wrong else "PASS", line, *wrong, sep="\n     " if wrong else " ")
    raise SystemExit(any(failures.values()))


if __name__ == "__main__":
    main()
