"""How much of the most frequent words a dictionary pack explains, and what it lacks.

python3 -I -B language-plugins/german/measure/packs.py <pack> [--words top-words.tsv] [--show WORD ...]

--show prints the first three meanings of these words (or items) as a learner sees them."""
import argparse
import json
import sqlite3
import zlib
from pathlib import Path

TOP_WORDS = Path(__file__).resolve().parents[3] / ".mlearn/german-output/top-words.tsv"
LIMITS = (500, 1000, 3000)


def opened(value: bytes) -> dict:
    return json.loads(zlib.decompress(value) if value[:1] == b"x" else value)


def shown(text: dict) -> str:
    article = text.get("article", "")
    gap = "" if not article or article.endswith("'") else " "
    return f"{article}{gap}{text['text']}" + (f" ({text['gender']})" if "gender" in text else "")


def meaning(one: dict) -> str:
    marks = [*one.get("labels", []), *one.get("regions", [])]
    return ", ".join(map(shown, one["texts"][:3])) + (f" [{', '.join(marks)}]" if marks else "") + f" <{one['source']}{' ~' if 'anchor' in one else ''}>"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("pack", type=Path)
    parser.add_argument("--words", type=Path, default=TOP_WORDS)
    parser.add_argument("--show", nargs="*", default=[])
    asked = parser.parse_args()
    db = sqlite3.connect(f"file:{asked.pack}?mode=ro", uri=True)
    top = [line.split("\t")[:2] for line in asked.words.read_text(encoding="utf-8").splitlines()]
    found = {}
    for _, item in top:
        row = db.execute("SELECT value FROM resource_entries WHERE key=?", (f"item/{item}",)).fetchone()
        found[item] = opened(row[0])["meanings"] if row else []
    if asked.show:
        for rank, item in top:
            if item in asked.show or item.removeprefix("de:word/").split("/")[0] in asked.show:
                print(rank, item.removeprefix("de:word/"), *map(meaning, found[item][:3]), sep=" | ")
        return
    print("first ... words", *LIMITS, sep="\t")
    tests = {"with a meaning": bool, "first meaning with an anchor": lambda m: bool(m) and "anchor" in m[0],
             "any meaning with an anchor": lambda m: any("anchor" in one for one in m)}
    for name, test in tests.items():
        print(name, *(f"{sum(test(found[item]) for _, item in top[:limit]) / limit:.1%}" for limit in LIMITS), sep="\t")
    missing = [f"{rank} {item.removeprefix('de:word/')}" for rank, item in top if not found[item]]
    print(f"without a meaning: {len(missing)}", *missing, sep="\n  ")


if __name__ == "__main__":
    main()
