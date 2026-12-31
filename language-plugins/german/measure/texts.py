"""Known words, speed and memory on running text, in the real host.

Usage: python3 -I language-plugins/german/measure/texts.py NAME=FILE...

Each line of a file is one piece, such as a subtitle or a paragraph. The file is read twice: in full
calls, as for a chapter, and one line for each call, as for the subtitle on the screen.
"""
from collections import Counter
from pathlib import Path
import json
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import host  # noqa: E402

WORD = re.compile(r"[^\W\d_]+(?:-[^\W\d_]+)*")
METRIC = re.compile(r"phase=(\w+) .*?elapsed_us=(\d+) .*?fuel_used=(\d+) resource_queries=(\d+) resource_bytes=(\d+)")
MEMORY = re.compile(r"plugin-(?:initialize-)?memory .*?bytes=(\d+)")


def spread(values: list[float]) -> dict:
    ordered = sorted(values)
    at = lambda share: ordered[min(len(ordered) - 1, int(share * len(ordered)))]
    return {"median": at(0.5), "p95": at(0.95), "highest": ordered[-1]}


def costs(texts: list[str], groups: list[list[int]], metrics: Path) -> tuple[dict, list[dict]]:
    answers = host.call([host.request([texts[at] for at in group]) for group in groups], metrics)
    log = metrics.read_text()
    calls = [[int(n) for n in m.groups()[1:]] for m in METRIC.finditer(log) if m[1] == "call"]
    start = next([int(n) for n in m.groups()[1:]] for m in METRIC.finditer(log) if m[1] == "initialize")
    # The first call also waits for the guest to start.
    times = [answer["us"] / 1000 for answer in answers[1:]] or [answers[0]["us"] / 1000]
    report = {
        "calls": len(groups),
        "errors": sum("error" in answer for answer in answers),
        "start ms": round(start[0] / 1000, 1),
        "start fuel": start[1],
        "ms for each call": spread(times),
        "seconds in all": round(sum(answer["us"] for answer in answers) / 1e6, 2),
        "highest fuel": max(call[1] for call in calls),
        "most lookups": max(call[2] for call in calls),
        "most bytes read": max(call[3] for call in calls),
        "highest memory": max(int(size) for size in MEMORY.findall(log)),
    }
    return report, answers


def unknown(text: str, found: list[host.Found]) -> tuple[int, list[str]]:
    known = [place for one in found if one.names or one.parts for place in one.places]
    total, missing = 0, []
    for word in WORD.finditer(text):
        start = len(text[: word.start()].encode())
        end = start + len(word[0].encode())
        total += 1
        if not any(a < end and start < b for a, b in known):
            missing.append(word[0])
    return total, missing


def main(arguments: list[str]) -> None:
    report = {}
    for argument in arguments:
        name, file = argument.split("=", 1)
        texts = [line for line in Path(file).read_text(encoding="utf-8").splitlines() if line.strip()]
        groups = list(host.batches(texts))
        full, answers = costs(texts, groups, host.OUTPUT / f"metrics-{name}-full.txt")
        lines = [[at] for at in range(len(texts))]
        single, alone = costs(texts, lines, host.OUTPUT / f"metrics-{name}-single.txt")
        total, missing, refused = 0, Counter(), []
        full["refused"] = sorted({answer["error"] for answer in answers if "error" in answer})
        # Words are counted from the calls with one line, so that a refused full call hides nothing.
        for group, answer in zip(lines, alone):
            if "error" in answer:
                refused.append(answer["error"])
                continue
            for at, piece in zip(group, answer["ok"]["found"]):
                count, words = unknown(texts[at], host.parse(piece))
                total += count
                missing.update(words)
        report[name] = {
            "lines": len(texts),
            "words": total,
            "lines refused": len(refused),
            "found": f"{1 - missing.total() / max(total, 1):.2%}",
            "missing with a capital": sum(n for word, n in missing.items() if word[0].isupper()),
            "missing without": sum(n for word, n in missing.items() if not word[0].isupper()),
            "most often missing": missing.most_common(40),
            "reasons": sorted(set(refused)),
            "full calls": full,
            "one line for each call": single,
        }
    out = host.OUTPUT / "measured-texts.json"
    out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main(sys.argv[1:])
