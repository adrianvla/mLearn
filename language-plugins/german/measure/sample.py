"""Shows what the package finds in sentences, for a person to read.

Usage: python3 -I language-plugins/german/measure/sample.py SENTENCES.jsonl > SAMPLE.md

Each line has `text`, `spoken` (true or false) and `verdict`, the words of the person who chose it.
Everything else comes from the package itself, in the real host.
"""
from pathlib import Path
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

TITLES = {True: "Spoken German", False: "Written German"}


def meanings(names: list[str]) -> dict[str, str]:
    requests = [{"call": "links", "input": {"of": "items", "items": [name], "seen": []}} for name in names]
    out = {}
    for name, answer in zip(names, host.call(requests)):
        items = answer["ok"]["items"] if "ok" in answer else []
        senses = items[0].get("senses", []) if items else []
        out[name] = "; ".join(senses[0]["definitions"][:2]) if senses else ""
    return out


def called(name: str) -> str:
    """`de:word/See/noun/der` as a person would say it."""
    one = host.Found([name], [])
    if not one.words():
        kind, _, rest = name.split(":", 1)[1].partition("/")
        return f"{kind}: {host.urllib.parse.unquote(rest)}"
    basic, word_class, mark = one.words()[0]
    gender = mark.split("/")[0]
    if word_class == "noun" and gender in ("der", "die", "das"):
        return f"{gender} {basic}"
    forms = {"sep": " (in two pieces)", "insep": " (never in two pieces)"}
    return basic + (forms.get(mark, "") if word_class == "verb" else "")


def lines(text: str, found: list[host.Found], known: dict[str, str]) -> list[str]:
    data = text.encode()
    out = []
    for one in found:
        pieces = " … ".join(data[start:end].decode() for start, end in one.places) or "(not written)"
        if one.names:
            readings = [f"**{called(name)}**" + (f" – {known[name]}" if known[name] else "") for name in one.names]
            said = " *or* ".join(readings)
        elif one.parts:
            parts = [called(found[at].names[0]) if found[at].names else "?" for at in one.parts]
            said = f"in no dictionary, made of {' + '.join(parts)}"
        else:
            said = "nothing known"
        out.append(f"- {pieces.strip() or '(not written)'}: {said}")
    return out


def main(path: Path) -> None:
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    found, errors = host.read([row["text"] for row in rows])
    if errors:
        raise SystemExit(f"refused: {errors}")
    names = sorted({name for entries in found for one in entries for name in one.names})
    known = meanings(names)
    number = 0
    for spoken, title in TITLES.items():
        print(f"## {title}\n")
        for row, entries in zip(rows, found):
            if row["spoken"] is spoken:
                number += 1
                print(f"### {number}. {row['text']}\n")
                print(f"{row['verdict']}\n")
                print("\n".join(lines(row["text"], entries, known)) + "\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
