"""Runs every measurement of the package and saves each output.

Usage: python3 -I language-plugins/german/measure/everything.py development|final PROOF_FOLDER

`development` uses the parts that may be looked at while building. `final` uses the test parts of the
treebanks and the hidden sentences: run it once, at the end, and never tune on what it shows.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import hashlib
import os
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SOURCES = ROOT / ".mlearn/german-sources"
TEXTS = ROOT / ".mlearn/german-texts"
OUTPUT = Path(os.environ.get("MLEARN_GERMAN_OUTPUT", ROOT / ".mlearn/german-output"))


def runs(stage: str, proof: Path) -> dict[str, list[str]]:
    sentences = ["rules", "doubt", "spoken"]
    if stage == "final":
        hidden = [str(proof / "hidden" / f"{name}.jsonl") for name in [*sentences, "compounds"]]
        seen = [str(proof / "seen" / f"{name}.jsonl") for name in sentences]
        return {
            "hdt-test": ["treebank.py", str(SOURCES / "hdt-test.conllu")],
            "gsd-test": ["treebank.py", str(SOURCES / "gsd-test.conllu")],
            "nouns": ["nouns.py", str(proof / "material/nouns.jsonl")],
            "sentences-hidden": ["sentences.py", "hidden", *hidden],
            "sentences-all": ["sentences.py", "all", *hidden, *seen],
        }
    return {
        "hdt-dev": ["treebank.py", str(SOURCES / "hdt-dev.conllu"), "3000"],
        "gsd-dev": ["treebank.py", str(SOURCES / "gsd-dev.conllu")],
        "nouns": ["nouns.py", str(proof / "material/nouns.jsonl")],
        "sentences-seen": ["sentences.py", "seen", *[str(proof / "seen" / f"{n}.jsonl") for n in sentences]],
    }


def run(name: str, arguments: list[str], folder: Path) -> str:
    command = [sys.executable, "-I", "-B", str(HERE / arguments[0]), *arguments[1:]]
    done = subprocess.run(command, capture_output=True, text=True)
    (folder / f"{name}.txt").write_text(done.stdout + done.stderr)
    return f"{name}: exit {done.returncode}"


def main(stage: str, proof: Path) -> None:
    folder = OUTPUT / stage
    folder.mkdir(parents=True, exist_ok=True)
    identity = [
        f"{path.name} {hashlib.sha256(path.read_bytes()).hexdigest()}"
        for path in (OUTPUT / "german.wasm", OUTPUT / "lexicon.sqlite", OUTPUT / "packs/de-fr.sqlite")
    ]
    (folder / "measured-with.txt").write_text("\n".join(identity) + "\n")
    planned = runs(stage, proof)
    # Each script starts four hosts of its own. Two scripts at a time keep an 8-core machine usable.
    with ThreadPoolExecutor(2) as pool:
        for line in pool.map(lambda item: run(*item, folder), planned.items()):
            print(line)
    # Speed is measured alone, so that the other runs do not slow it down.
    texts = [f"{name}={TEXTS / file}" for name, file in
             (("film", "film.txt"), ("book", "book-chapter.txt"), ("news", "news.txt"))]
    print(run("texts", ["texts.py", *texts], folder))
    print(f"outputs in {folder}")


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] not in ("development", "final"):
        raise SystemExit(__doc__)
    main(sys.argv[1], Path(sys.argv[2]))
