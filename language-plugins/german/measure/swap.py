"""Reads the same sentences with different dictionary packs and one Wasm, and prints what differs.

Usage: python3 -I language-plugins/german/measure/swap.py SENTENCES.jsonl... [--show WORD...]

What is found in a text, and every link that is not about a meaning, must be the same with each choice.
A meaning keeps its link only where two packs name the same anchor. Exits with 1 if that does not hold.
"""
from collections import Counter
from pathlib import Path
import argparse
import hashlib
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

CHOICES = {
    "French": host.packs(host.FRENCH),
    "English": host.packs(host.ENGLISH),
    "Russian": host.packs(host.RUSSIAN),
    "English, then French": host.packs(host.ENGLISH, host.FRENCH),
    "no pack": host.packs(),
    "French again": host.packs(host.FRENCH),
}
ABOUT_MEANING = {"written", "heard"}
SHOW = ["Tisch/noun/der", "Schloss/noun/das", "verstehen/verb/insep", "Figur/noun/die", "Gift/noun/das", "Feuer/noun/das"]
AT_ONCE = 8


def look_up(items: list[str], chosen: dict[str, Path]) -> dict[str, dict]:
    """Every item with its links. A shorter answer is continued, as the app does."""
    found, left = {}, [items[at : at + AT_ONCE] for at in range(0, len(items), AT_ONCE)]
    while left:
        calls = [{"call": "links", "input": {"of": "items", "items": some, "seen": []}} for some in left]
        rest = []
        for some, answer in zip(left, host.call_shared(calls, chosen)):
            if "error" in answer:
                raise SystemExit(f"{some[0]}: {answer['error']}")
            answered = answer["ok"]["items"]
            found.update((item["item"], item) for item in answered)
            if len(answered) < len(some):
                rest.append(some[len(answered) :])
        left = rest
    return found


def links(item: dict, about_meaning: bool) -> set[str]:
    return {link["link"] for link in item["links"] if (link["kind"] in ABOUT_MEANING) is about_meaning}


def wrong_names(items: dict[str, dict]) -> list[str]:
    """Older names that are also a name of today, or that two links claim."""
    every = [link for item in items.values() for link in item["links"]]
    now = {link["link"] for link in every}
    older = Counter(name for link in every for name in link.get("sameAs", []))
    return sorted(name for name, count in older.items() if count > 1 or name in now)


def meaning(item: dict) -> str:
    senses = item.get("senses", [])
    if not senses:
        return "– " + "; ".join(value for fact in item.get("facts", [])[-1:] for value in fact["values"])
    return f"{'; '.join(senses[0]['definitions'][:3])} [{senses[0]['heading']}]"


def main(files: list[Path], show: list[str]) -> None:
    texts = [json.loads(line)["text"] for file in files for line in file.read_text().splitlines() if line]
    calls = [host.request([text]) for text in texts]
    print("Wasm", hashlib.sha256(host.MODULE.read_bytes()).hexdigest()[:16], "for every choice;", len(texts), "sentences")
    failures, reads, known = [], {}, {}
    names: list[str] = []
    for choice, chosen in CHOICES.items():
        answers = [{key: answer[key] for key in ("ok", "error") if key in answer} for answer in host.call_shared(calls, chosen)]
        reads[choice] = [json.dumps(answer, ensure_ascii=False) for answer in answers]
        if not names:
            found = {item["item"] for answer in answers if "ok" in answer
                     for one in answer["ok"]["found"][0] for item in one["items"]}
            names = sorted(found | {f"de:word/{word}" for word in show})
        known[choice] = look_up(names, chosen)
    first = next(iter(CHOICES))
    rules = {name for name in names if name.startswith("de:rule/")}
    for choice, items in known.items():
        differing = sum(a != b for a, b in zip(reads[choice], reads[first]))
        other = [name for name in names if links(items[name], False) != links(known[first][name], False)]
        with_meaning = [name for name in names if items[name].get("senses")]
        kept = sum(len(links(items[name], True) & links(known[first][name], True)) for name in names)
        every = sum(len(links(items[name], True)) for name in names)
        wrong = wrong_names(items)
        filled = [name for name in with_meaning if "(" in items[name]["senses"][0]["heading"]]
        print(f"\n{choice}\n  sentences read differently than with {first}: {differing}"
              f"\n  items with other links that are not about a meaning: {len(other)}"
              f"\n  with a meaning: {len(with_meaning)} of {len(names) - len(rules)}, of these from the second pack: {len(filled)}"
              f"\n  links about a meaning: {every}, the same as with {first}: {kept}"
              f"\n  older names that are wrong: {len(wrong)}")
        if differing or other or wrong:
            failures.append((choice, other[:5], wrong[:5]))
    if known["French again"] != known["French"]:
        failures.append(("French again is not French", [], []))
    print("\nWhat a learner reads first")
    for word in show:
        print(f"  {word}")
        for choice in list(CHOICES)[:-1]:
            print(f"    {choice}: {meaning(known[choice][f'de:word/{word}'])}")
    print("\nFAIL" if failures else "\nPASS", *failures, sep="\n  " if failures else "")
    raise SystemExit(bool(failures))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("sentences", type=Path, nargs="+")
    parser.add_argument("--show", nargs="+", default=SHOW)
    given = parser.parse_args()
    main(given.sentences, given.show)
