"""The newest state of the sources, from a small server that replaces its file as the publisher does."""
import contextlib
import gzip
import importlib.util
import io
import json
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import counts  # noqa: E402

spec = importlib.util.spec_from_file_location("prepare_german", Path(__file__).resolve().parents[4] / "tools/prepare-german.py")
german = importlib.util.module_from_spec(spec)
spec.loader.exec_module(german)


def extract(lines: int) -> bytes:
    entries = [{"word": f"w{at}", "lang_code": "de"} for at in range(lines)] + [{"word": "other", "lang_code": "fr"}]
    return gzip.compress("".join(json.dumps(entry) + "\n" for entry in entries).encode())


class Newest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.asked: list[tuple[str, str]] = []
        self.serve(100, '"first"', "Fri, 18 Dec 2026 04:11:57 GMT")
        test = self

        class Publisher(BaseHTTPRequestHandler):
            def answer(self):
                test.asked.append((self.command, self.path))
                self.send_response(200)
                self.send_header("ETag", test.etag)
                self.send_header("Last-Modified", test.changed)
                self.send_header("Content-Length", str(len(test.body)))
                self.end_headers()
                if self.command == "GET":
                    self.wfile.write(test.body)
            do_GET = do_HEAD = answer

            def log_message(self, *_):
                pass
        server = ThreadingHTTPServer(("127.0.0.1", 0), Publisher)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.url = f"http://127.0.0.1:{server.server_port}"
        cache = mock.patch.object(german, "CACHE", self.folder)
        cache.start()
        self.addCleanup(cache.stop)

    def serve(self, lines: int, etag: str, changed: str) -> None:
        self.body, self.etag, self.changed = extract(lines), etag, changed

    def pin(self) -> dict:
        return {"sources": [
            {"file": "de.jsonl.gz", "url": f"{self.url}/de", "etag": '"older"', "keep": "german-lines", "use": "building",
             "kept": {"lines": 100, "sha256": "0" * 64}, "byteLength": 1, "sha256": "1" * 64, "modified": "2026-11-01"},
            {"file": "text.conllu", "url": f"{self.url}/hdt", "keep": "whole", "use": "measuring only", "sha256": "2" * 64}]}

    def take(self) -> dict:
        self.asked.clear()
        with contextlib.redirect_stdout(io.StringIO()):
            german.newest(self.pin(), "2027-01-02")
        return json.loads((self.folder / "state.json").read_text())["sources"][0]

    def test_a_replaced_extract_is_taken_and_says_which_state_it_is(self):
        first = self.take()
        self.assertEqual((first["etag"], first["modified"], first["retrieved"], first["kept"]["lines"]), ('"first"', "2026-12-18", "2027-01-02", 100))
        self.assertEqual(self.asked, [("HEAD", "/de"), ("GET", "/de")])
        self.assertEqual((self.take(), self.asked), (first, [("HEAD", "/de")]))
        self.serve(110, '"second"', "Fri, 25 Dec 2026 04:11:57 GMT")
        second = self.take()
        self.assertEqual((second["etag"], second["modified"], second["kept"]["lines"]), ('"second"', "2026-12-25", 110))
        self.assertNotEqual(second["sha256"], first["sha256"])

    def test_an_extract_that_lost_its_german_is_refused(self):
        for lines in (94, 126):
            with self.subTest(lines):
                self.serve(lines, f'"{lines}"', "Fri, 25 Dec 2026 04:11:57 GMT")
                with self.assertRaisesRegex(SystemExit, f"de.jsonl.gz has {lines} German lines"):
                    self.take()
                # It stays refused when it is tried again.
                with self.assertRaises(SystemExit):
                    self.take()


class Counts(unittest.TestCase):
    def test_each_number_that_growth_does_not_explain_is_named(self):
        pinned = {"words": {"entries": 1000}, "de-fr": {"meanings": 1000, "frequent": 2900}}
        self.assertEqual(counts.outside({"words": {"entries": 950}, "de-fr": {"meanings": 1250, "frequent": 2885}}, pinned), [])
        found = counts.outside({"de-fr": {"meanings": 949, "frequent": 2884, "texts": 1}}, pinned)
        self.assertEqual(len(found), 4)
        for said, words in zip(found, ("words is missing", "meanings is 949 and was 1000", "2884 have a meaning", "Nobody has pinned texts")):
            self.assertIn(words, said)


if __name__ == "__main__":
    unittest.main()
