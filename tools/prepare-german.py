"""Prepares the German package: its sources, its words and its dictionary packs. Offline by default, no learner data.

`acquire` fetches the sources named in `data-pin.json`, and `acquire --newest` the state that is published today (see `extracts.py`). `build`
and `pack` take the `state.json` of the latter as MLEARN_GERMAN_PIN. `counts` then compares what came out with
language-plugins/german/counts.json; `counts --pin` writes that file. A release is never built from the newest state: its names have to be in
language-plugins/german/names. MLEARN_GERMAN_PIN and MLEARN_GERMAN_SOURCES name another pin file and folder, for a second version.

`build` turns the pinned sources into lexicon.sqlite and its report, offline. `pack [fr en ru]` then makes the dictionary
packs. `release` keeps the names that both gave in language-plugins/german/names, where the next build reads them.
Their parts are the modules in language-plugins/german/prepare.
"""
from pathlib import Path
import os
import sys

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

from extracts import Sources  # noqa: E402

PIN_PATH = Path(os.environ.get("MLEARN_GERMAN_PIN", ROOT / "language-plugins/german/data-pin.json"))
CACHE = Path(os.environ.get("MLEARN_GERMAN_SOURCES", ROOT / ".mlearn/german-sources"))


def main(arguments: list[str]) -> None:
    if arguments[:1] in (["build"], ["pack"], ["release"], ["counts"]):
        sys.path.insert(0, str(ROOT / "language-plugins/german/prepare"))
        import counts
        import lexicon
        import pack

        {"build": lexicon.main, "pack": pack.main, "release": pack.release, "counts": counts.main}[arguments[0]](arguments[1:])
    elif arguments[:1] == ["acquire"]:
        Sources(PIN_PATH, CACHE, "de").command(arguments[1:])
    else:
        raise SystemExit("usage: prepare-german.py acquire [--pin] [FILE ...] | acquire --newest | build | pack [fr en ru] | counts [--pin] | release")


if __name__ == "__main__":
    main(sys.argv[1:])
