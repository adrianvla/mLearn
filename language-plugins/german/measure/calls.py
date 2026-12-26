"""Makes a run of all five calls in the real host, for `tests/host_run.rs` to check.

Usage: python3 -I language-plugins/german/measure/calls.py OUT.jsonl SENTENCES.jsonl...

Reads every text, then asks for the links, the neighbours and the questions of the words found, and
answers each question with options. Pages of the whole list and bad input follow. Each line of OUT
has the call, its input and the answer.
"""
from collections import Counter
from pathlib import Path
import json
import random
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

SEED = 20261226
MOST_ITEMS = 700
PAGES = 40
BAD = [
    {"call": "read", "input": {"content": [{"ch": "smell", "v": "Hallo"}]}},
    {"call": "read", "input": {"content": [{"ch": "text", "v": "Haus " * 5000}]}},
    {"call": "links", "input": {"of": "items", "items": ["de:word/Quarkzz/noun/der"], "seen": []}},
    {"call": "links", "input": {"of": "items", "items": ["fr:word/chat"], "seen": []}},
    {"call": "check", "input": {"task": "nonsense", "response": {"chose": {"options": [], "chosen": 1}}}},
    {"call": "ask", "input": {"item": None, "own": None, "links": [], "options": None}},
    {"call": "sing", "input": None},
]
ODD_TEXTS = ["", " ", "\n", "'", "-", "…", "ß", "🙂 Hallo 🙂", "A\u0308pfel", "0190er-Nummern", "x" * 2000]


def run(requests: list[dict], out: list[dict]) -> list[dict]:
    answers = host.call_shared(requests) if requests else []
    lines = []
    for request, answer in zip(requests, answers):
        line = {**request, **{key: answer[key] for key in ("ok", "error") if key in answer}}
        lines.append(line)
    out += lines
    return lines


def questions(items: list[str], meanings: dict[str, str], seed: random.Random) -> list[dict]:
    asks = [{"call": "ask", "input": {"item": item, "own": None, "links": [], "options": None}} for item in items]
    nouns = [item for item in meanings if "/noun/" in item]
    for item in nouns[:200]:
        others = seed.sample([other for other in nouns if other != item], 3)
        options = {"seed": 3, "others": others}
        link = {"item": item, "own": None, "links": [meanings[item]], "options": options}
        asks.append({"call": "ask", "input": link})
    own = {"id": "card-1", "form": "Handschuh", "sound": "", "meaning": "glove", "audio": None}
    asks.append({"call": "ask", "input": {"item": None, "own": own, "links": [], "options": None}})
    return asks


def main(path: Path, files: list[Path]) -> None:
    seed, out = random.Random(SEED), []
    texts = [json.loads(line)["text"] for file in files for line in file.read_text().splitlines() if line]
    run([{"call": "describe", "input": None}], out)
    reads = run([host.request([text]) for text in [*texts, *ODD_TEXTS]], out)
    hints, seen = {}, {}
    for line in reads:
        for found in line.get("ok", {"found": [[]]})["found"][0]:
            for item in found["items"]:
                hints.setdefault(item["item"], item.get("hints", []))
                seen.setdefault(item["item"], item["dots"])
    items = sorted(hints)
    items = sorted(seed.sample(items, min(MOST_ITEMS, len(items))))
    opened = run([{"call": "links", "input": {"of": "items", "items": [item], "seen": seen[item],
                                              "hints": hints[item]}} for item in items], out)
    unopened = [line["input"]["items"][0] for line in opened if "error" in line]
    main_links = {one["item"]: one["main"] for line in opened if "ok" in line for one in line["ok"]["items"]}
    meanings = {item: main["de:meaning"] for item, main in main_links.items() if "de:meaning" in main}
    run([{"call": "links", "input": {"of": "around", "item": item, "after": None}} for item in items], out)
    asked = run(questions(items, meanings, seed), out)
    checks, parts = [], []
    for line in asked:
        for question in line.get("ok", {"questions": []})["questions"]:
            if question["response"]["kind"] != "choice_id":
                continue
            for chosen in range(1, len(question["response"]["options"]) + 1):
                response = {"chose": {"options": [], "chosen": chosen}}
                checks.append({"call": "check", "input": {"task": question["task"], "response": response}})
                parts.append([part["id"] for part in question["parts"]])
    for line, ids in zip(run(checks, out), parts):
        line["asked"] = ids
    after = None
    for _ in range(PAGES):
        page = run([{"call": "links", "input": {"of": "page", "after": after, "limit": 64}}], out)[0]
        after = page.get("ok", {}).get("next")
        if not after:
            break
    bad = run(BAD, out)
    path.write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in out))
    calls = Counter((line["call"], "ok" if "ok" in line else "error") for line in out)
    print({f"{call} {result}": count for (call, result), count in sorted(calls.items())})
    refused = Counter((line["call"], line["error"][:90]) for line in out if "error" in line)
    print("errors", refused.most_common(20))
    rights = Counter(line["ok"]["parts"][0]["got"] for line in out if line["call"] == "check" and "ok" in line)
    print("found by read but unknown to links", len(unopened), unopened[:20])
    print("answers to questions with options", dict(rights), "| bad input answered", sum("ok" in b for b in bad))


if __name__ == "__main__":
    main(Path(sys.argv[1]), [Path(file) for file in sys.argv[2:]])
