"""Pinned sources of the German package. Offline by default, no learner data.

`acquire` fetches the sources named in `data-pin.json`. The Wiktionary extracts are far too large
to keep, so they are read as a stream and only their German lines are written. A source that is
not the pinned one is refused. `acquire --pin` records the identity of a source that has none yet.

`build` turns the pinned sources into lexicon.sqlite and its report, offline. Its parts are the modules in
language-plugins/german/prepare.
"""
from pathlib import Path
import gzip
import hashlib
import io
import json
import os
import sys
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
PIN_PATH = ROOT / "language-plugins/german/data-pin.json"
CACHE = Path(os.environ.get("MLEARN_GERMAN_SOURCES", ROOT / ".mlearn/german-sources"))
CHUNK = 1024 * 1024
MAX_LINE = 64 * 1024 * 1024
MAX_UNPACKED = 64 * 1024 * 1024 * 1024
# A connection may drop during a long download. This many drops in a row without a new byte end it.
MAX_DROPS = 5
GERMAN = b'"lang_code": "de"'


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


def german_lines(stream, out) -> dict:
    """Writes the lines whose own language is German. The marker also stands in translations."""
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
            print(f"{seen} lines read, {lines} German", flush=True)
        if GERMAN in line and json.loads(line).get("lang_code") == "de":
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


def acquire(source: dict, may_pin: bool) -> None:
    path = CACHE / source["file"]
    if path.exists():
        print(f"{source['file']} is there")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    download = Download(source["url"], source.get("etag"))
    stream = io.BufferedReader(download, CHUNK)
    with part.open("wb") as raw:
        if source["keep"] == "german-lines":
            with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as out:
                kept = german_lines(io.BufferedReader(gzip.GzipFile(fileobj=stream), CHUNK), out)
            verify(source["file"], source.setdefault("kept", {}), kept, may_pin)
        else:
            whole(stream, raw)
    whole(stream, io.BytesIO())
    found = {"byteLength": download.offset, "sha256": download.hash.hexdigest()}
    verify(source["file"], source, found, may_pin)
    part.rename(path)
    print(f"{source['file']} is complete", flush=True)


def main(arguments: list[str]) -> None:
    if arguments[:1] == ["build"]:
        sys.path.insert(0, str(ROOT / "language-plugins/german/prepare"))
        import lexicon

        lexicon.main(arguments[1:])
        return
    if not arguments or arguments[0] != "acquire":
        raise SystemExit("usage: prepare-german.py acquire [--pin] [FILE ...] | build")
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


if __name__ == "__main__":
    main(sys.argv[1:])
