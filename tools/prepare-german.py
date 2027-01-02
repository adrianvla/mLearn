"""Pinned sources of the German package. Offline by default, no learner data.

`acquire` fetches the sources named in `data-pin.json`. The Wiktionary extracts are far too large
to keep, so they are read as a stream and only their German lines are written, and with `translatedFrom`
also the lines of that language with a German translation. A source that is not the pinned one is
refused, also when it is already there. `acquire --pin` records the identity of a source that has none yet.

The publisher of the Wiktionary extracts replaces them, so a pin holds only for a while. `acquire --newest` takes the extracts that are there
now, without the sources that only measure or compare, and writes what they were into `state.json` beside them. `build` and `pack` take that
file as MLEARN_GERMAN_PIN. `counts` then compares what came out with language-plugins/german/counts.json, which says more than a hash could;
`counts --pin` writes that file. A release is never built like this: its names have to be in language-plugins/german/names.
MLEARN_GERMAN_PIN and MLEARN_GERMAN_SOURCES name another pin file and folder, for a second version.

`build` turns the pinned sources into lexicon.sqlite and its report, offline. `pack [fr en ru]` then makes the dictionary
packs. `release` keeps the names that both gave in language-plugins/german/names, where the next build reads them.
Their parts are the modules in language-plugins/german/prepare.
"""
from pathlib import Path
import datetime
import email.utils
import gzip
import hashlib
import io
import json
import os
import sys
import time
import urllib.error
import urllib.request
import zlib

ROOT = Path(__file__).resolve().parent.parent
PIN_PATH = Path(os.environ.get("MLEARN_GERMAN_PIN", ROOT / "language-plugins/german/data-pin.json"))
CACHE = Path(os.environ.get("MLEARN_GERMAN_SOURCES", ROOT / ".mlearn/german-sources"))
CHUNK = 1024 * 1024
MAX_LINE = 64 * 1024 * 1024
MAX_UNPACKED = 64 * 1024 * 1024 * 1024
# A connection may drop during a long download. This many drops in a row without a new byte end it.
MAX_DROPS = 5
GERMAN = b'"lang_code": "de"'
# An extract may have so much less or more German than the pinned one.
LEAST, MOST = 0.95, 1.25


class Download(io.RawIOBase):
    """One exact remote file as a stream. It goes on where a dropped connection stopped."""

    def __init__(self, url: str, etag: str | None):
        self.url, self.etag = url, etag
        self.offset, self.drops = 0, 0
        self.hash = hashlib.sha256()
        self.response = None
        self.length = None

    def readable(self) -> bool:
        return True

    def open(self) -> None:
        headers = {"User-Agent": "mlearn-prepare-german", "Accept-Encoding": "identity"}
        if self.offset:
            headers["Range"] = f"bytes={self.offset}-"
        request = urllib.request.Request(self.url, headers=headers)
        self.response = urllib.request.urlopen(request, timeout=60)
        if self.offset and self.response.status != 206:
            raise RuntimeError(f"{self.url} cannot be continued")
        etag = self.response.headers.get("ETag")
        if self.etag is None:
            self.etag = etag
        if etag != self.etag:
            raise RuntimeError(f"{self.url} is another file now: {etag} instead of {self.etag}")
        if self.length is None:
            self.length = int(self.response.headers["Content-Length"])

    def readinto(self, buffer) -> int:
        while self.length is None or self.offset < self.length:
            try:
                if self.response is None:
                    self.open()
                count = self.response.readinto(buffer)
            except OSError as error:
                if isinstance(error, urllib.error.HTTPError) and error.code < 500:
                    raise
                count = 0
            if count:
                self.drops = 0
                self.offset += count
                self.hash.update(memoryview(buffer)[:count])
                return count
            self.response = None
            self.drops += 1
            if self.drops > MAX_DROPS:
                raise RuntimeError(f"{self.url} stopped at byte {self.offset}")
            print(f"continuing at byte {self.offset}", flush=True)
            time.sleep(2**self.drops)
        return 0


def is_needed(entry: dict, translated_from: str | None) -> bool:
    if entry.get("lang_code") == "de":
        return True
    return (translated_from is not None and entry.get("lang_code") == translated_from
            and any(t.get("lang_code") == "de" and t.get("word") for t in entry.get("translations", ())))


def german_lines(stream, out, translated_from: str | None) -> dict:
    """Writes the lines whose own language is German, and those of `translated_from` with a German translation.
    The marker stands in both."""
    digest = hashlib.sha256()
    unpacked = lines = seen = 0
    while line := stream.readline(MAX_LINE + 1):
        if len(line) > MAX_LINE:
            raise RuntimeError("A line of the extract is too long")
        unpacked += len(line)
        if unpacked > MAX_UNPACKED:
            raise RuntimeError("The extract is larger than expected")
        seen += 1
        if seen % 1_000_000 == 0:
            print(f"{seen} lines read, {lines} kept", flush=True)
        if GERMAN in line and is_needed(json.loads(line), translated_from):
            out.write(line)
            digest.update(line)
            lines += 1
    return {"lines": lines, "sha256": digest.hexdigest()}


def whole(stream, out) -> None:
    while chunk := stream.read(CHUNK):
        out.write(chunk)


def verify(name: str, pinned: dict, found: dict, may_pin: bool) -> None:
    for field, value in found.items():
        if pinned.get(field) is None and may_pin:
            pinned[field] = value
        elif pinned.get(field) != value:
            raise RuntimeError(f"{name}: {field} is {value}, pinned is {pinned.get(field)}")


def identity(path: Path, keep: str) -> dict:
    """What a file that is already there is, in the fields of its pin. An extract is known by its kept lines."""
    digest = hashlib.sha256()
    if keep != "german-lines":
        with path.open("rb") as stream:
            while chunk := stream.read(CHUNK):
                digest.update(chunk)
        return {"byteLength": path.stat().st_size, "sha256": digest.hexdigest()}
    lines = 0
    try:
        with gzip.open(path, "rb") as stream:
            while chunk := stream.read(CHUNK):
                lines += chunk.count(b"\n")
                digest.update(chunk)
    except (OSError, EOFError, zlib.error) as error:
        raise RuntimeError(f"{path.name} is damaged: {error}") from error
    return {"lines": lines, "sha256": digest.hexdigest()}


def acquire(source: dict, may_pin: bool) -> None:
    path = CACHE / source["file"]
    if path.exists():
        pinned = source.get("kept", {}) if source["keep"] == "german-lines" else source
        verify(source["file"], pinned, identity(path, source["keep"]), False)
        print(f"{source['file']} is there and matches its pin", flush=True)
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    download = Download(source["url"], source.get("etag"))
    stream = io.BufferedReader(download, CHUNK)
    with part.open("wb") as raw:
        if source["keep"] == "german-lines":
            with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as out:
                kept = german_lines(io.BufferedReader(gzip.GzipFile(fileobj=stream), CHUNK), out,
                                    source.get("translatedFrom"))
            verify(source["file"], source.setdefault("kept", {}), kept, may_pin)
        else:
            whole(stream, raw)
    whole(stream, io.BytesIO())
    found = {"byteLength": download.offset, "sha256": download.hash.hexdigest()}
    verify(source["file"], source, found, may_pin)
    part.rename(path)
    print(f"{source['file']} is complete", flush=True)


def published(url: str) -> dict:
    """Which state of a file the publisher has now, without fetching it."""
    request = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "mlearn-prepare-german"})
    with urllib.request.urlopen(request, timeout=60) as response:
        changed = email.utils.parsedate_to_datetime(response.headers["Last-Modified"])
        return {"etag": response.headers["ETag"], "modified": changed.date().isoformat()}


def check_lines(name: str, found: int, pinned: int) -> None:
    if not LEAST * pinned <= found <= MOST * pinned:
        raise SystemExit(f"{name} has {found} German lines now, and the pinned state has {pinned}. Look at it before you build from it.")


def newest(pin: dict, today: str) -> None:
    """What is there already is fetched again only if the publisher has another state."""
    state_path = CACHE / "state.json"
    last = json.loads(state_path.read_text())["sources"] if state_path.exists() else []
    had = {source["file"]: source for source in [*pin["sources"], *last]}
    sources = []
    for source in pin["sources"]:
        if source["use"].endswith(" only"):
            continue
        if source["keep"] == "german-lines":
            pinned = source["kept"]["lines"]
            now = published(source["url"])
            known = had[source["file"]]
            if known.get("etag") == now["etag"]:
                source = known
            else:
                (CACHE / source["file"]).unlink(missing_ok=True)
                source = {**{k: v for k, v in source.items() if k not in ("kept", "byteLength", "sha256")}, **now, "retrieved": today}
            acquire(source, True)
            check_lines(source["file"], source["kept"]["lines"], pinned)
        else:
            acquire(source, False)
        sources.append(source)
        state_path.write_text(json.dumps({**pin, "sources": sources}, ensure_ascii=False, indent=2) + "\n")
    print(f"the newest state is in {state_path}")


def main(arguments: list[str]) -> None:
    if arguments[:1] in (["build"], ["pack"], ["release"], ["counts"]):
        sys.path.insert(0, str(ROOT / "language-plugins/german/prepare"))
        import counts
        import lexicon
        import pack

        {"build": lexicon.main, "pack": pack.main, "release": pack.release, "counts": counts.main}[arguments[0]](arguments[1:])
        return
    if not arguments or arguments[0] != "acquire":
        raise SystemExit("usage: prepare-german.py acquire [--pin] [FILE ...] | acquire --newest | build | pack [fr en ru] | counts [--pin] | release")
    if "--newest" in arguments:
        if arguments != ["acquire", "--newest"]:
            raise SystemExit("--newest stands alone: it knows which sources are needed")
        newest(json.loads(PIN_PATH.read_text()), datetime.date.today().isoformat())
        return
    may_pin = "--pin" in arguments
    wanted = {name for name in arguments[1:] if name != "--pin"}
    pin = json.loads(PIN_PATH.read_text())
    unknown = wanted - {source["file"] for source in pin["sources"]}
    if unknown:
        raise SystemExit(f"not a pinned source: {', '.join(sorted(unknown))}")
    for source in pin["sources"]:
        if wanted and source["file"] not in wanted:
            continue
        acquire(source, may_pin)
        if may_pin:
            PIN_PATH.write_text(json.dumps(pin, ensure_ascii=False, indent=2) + "\n")
    print("every file matches its pin")


if __name__ == "__main__":
    main(sys.argv[1:])
