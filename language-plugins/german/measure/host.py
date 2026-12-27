"""Reads texts with the built package in the real language host."""
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
import json
import os
import subprocess
import urllib.parse

ROOT = Path(__file__).resolve().parents[3]
OUTPUT = Path(os.environ.get("MLEARN_GERMAN_OUTPUT", ROOT / ".mlearn/german-output"))
HOST = ROOT / ".mlearn/german-target/debug/examples/calls"
RELEASE_HOST = ROOT / ".mlearn/german-target/release/examples/calls"
MODULE = OUTPUT / "german.wasm"
LEXICON = OUTPUT / "lexicon.sqlite"
FRENCH, ENGLISH, RUSSIAN = (OUTPUT / f"packs/de-{language}.sqlite" for language in ("fr", "en", "ru"))
MAX_PIECES = 16
MAX_BYTES = 3200
HOSTS = 4


@dataclass
class Found:
    """One thing the package found, with its places in UTF-8 bytes. `possible`: it says itself that it is not sure."""

    names: list[str]
    places: list[tuple[int, int]]
    parts: list[int] = field(default_factory=list)
    possible: bool = False

    def words(self) -> list[tuple[str, str, str]]:
        """Basic form, class and mark of every word it can be, the likeliest first."""
        split = [name.split(":", 1)[1].split("/") for name in self.names]
        plain = [[urllib.parse.unquote(part) for part in parts] for parts in split]
        return [(p[1], p[2], "/".join(p[3:])) for p in plain if p[0] == "word" and len(p) > 2]


def packs(first: Path | None = None, second: Path | None = None, school: Path | None = None) -> dict[str, Path]:
    """The dictionary packs for a call, under the names the package knows them by."""
    files = {"meanings.sqlite": first, "meanings-2.sqlite": second, "school.sqlite": school}
    return {name: path for name, path in files.items() if path}


def call(requests: list[dict], metrics: Path | None = None, chosen: dict[str, Path] | None = None) -> list[dict]:
    """Sends the calls to one persistent guest, in order. The French pack is chosen unless others are named."""
    host = RELEASE_HOST if RELEASE_HOST.exists() else HOST
    files = {"lexicon.sqlite": LEXICON, **(packs(FRENCH) if chosen is None else chosen)}
    tables = [f"{name}=table:{path}" for name, path in files.items()]
    command = ["nice", "-n", "10", str(host), str(MODULE), "persistent", *tables]
    lines = "".join(json.dumps(request, ensure_ascii=False) + "\n" for request in requests)
    environment = {**os.environ, **({"MLEARN_PLUGIN_METRICS": "1"} if metrics else {})}
    done = subprocess.run(command, input=lines.encode(), capture_output=True, env=environment)
    if metrics:
        metrics.write_bytes(done.stderr)
    if done.returncode:
        raise RuntimeError(done.stderr.decode()[-2000:])
    answers = [json.loads(line) for line in done.stdout.splitlines()]
    if len(answers) != len(requests):
        raise RuntimeError(f"{len(requests)} calls, {len(answers)} answers")
    return answers


def call_shared(requests: list[dict], chosen: dict[str, Path] | None = None) -> list[dict]:
    """The same answers in the same order, from several hosts at once. Not for measuring speed."""
    size = max(1, -(-len(requests) // HOSTS))
    shares = [requests[at : at + size] for at in range(0, len(requests), size)]
    with ThreadPoolExecutor(HOSTS) as pool:
        done = pool.map(lambda share: call(share, chosen=chosen), shares)
        return [answer for answers in done for answer in answers]


def request(texts: list[str]) -> dict:
    return {"call": "read", "input": {"content": [{"ch": "text", "v": text} for text in texts]}}


def batches(texts: list[str]):
    batch, size = [], 0
    for at, text in enumerate(texts):
        length = len(text.encode())
        if batch and (len(batch) == MAX_PIECES or size + length > MAX_BYTES):
            yield batch
            batch, size = [], 0
        batch.append(at)
        size += length
    if batch:
        yield batch


def parse(piece: list[dict]) -> list[Found]:
    return [
        Found(
            [item["item"] for item in found["items"]],
            [(start, end) for start, end in found["places"]],
            found.get("of", []),
            any(hint.startswith("possible/") for item in found["items"] for hint in item.get("hints", [])),
        )
        for found in piece
    ]


def read(texts: list[str]) -> tuple[list[list[Found] | None], list[str]]:
    """What was found in each text. `None` for a text the package refused, with the reasons."""
    out: list[list[Found] | None] = [None] * len(texts)
    groups = list(batches(texts))
    refused = []
    for group, answer in zip(groups, call_shared([request([texts[at] for at in group]) for group in groups])):
        if "ok" in answer:
            for at, piece in zip(group, answer["ok"]["found"]):
                out[at] = parse(piece)
        else:
            refused += group
    errors = []
    for at, answer in zip(refused, call_shared([request([texts[at]]) for at in refused])):
        if "ok" in answer:
            out[at] = parse(answer["ok"]["found"][0])
        else:
            errors.append(f"{answer['error']}: {texts[at][:80]}")
    return out, errors
