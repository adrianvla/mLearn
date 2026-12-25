"""Where the 48 numbers in language-plugins/japanese/src/frequency.rs come from.

JMdict only gives a class, nf01 to nf48. The classes were made from a list with counts, so the median
count of the spellings in a class says what that class is worth. No build runs this. It downloads the
list, needs JMdict in .mlearn/package-sources, prints the numbers and fails if the source has others.
"""
from collections import Counter, defaultdict
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import re
from statistics import median
import urllib.request
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location("prepare_japanese", ROOT / "tools/prepare-japanese.py")
RECIPE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RECIPE)
JMDICT = RECIPE.PIN["jmdict"]
# Words of the Mainichi Shimbun with their counts, by Alexandre Girardi, 1998. Public domain, see
# wordfreq.README there.
LIST = "https://raw.githubusercontent.com/stephenmk/wordfreq/240fd0553f59887b185e54a77bc868ba9ec65a6f/utf8/"
FILES = {
    "wordfreq": (6374476, "172c1adea5cab5407202be7db3a50d675d9279ea304eeccb8c7ec7cd6bac450e"),
    "wordtype": (21807, "c3150c444143d21689ae8bfee7442b55f17aeca073e557617a156f707948fcf2"),
}


def fetched(name: str) -> list[str]:
    size, sha256 = FILES[name]
    with urllib.request.urlopen(LIST + name, timeout=120) as response:
        data = response.read(size + 1)
    if len(data) != size or hashlib.sha256(data).hexdigest() != sha256:
        raise SystemExit(f"{name} is not the pinned file")
    return data.decode(errors="replace").splitlines()


def counted() -> tuple[Counter, int]:
    """How often each spelling is in the newspaper, and how many words it has without its symbols."""
    types = {number: names[0] for number, *names in (line.split("\t") for line in fetched("wordtype"))}
    counts, words = Counter(), 0
    for line in fetched("wordfreq"):
        # Each line is a word, "+", its type, a tab and its count. The first line gives a total.
        word, tab, count = line.rpartition("\t")
        parts = word.split("+")
        if not tab or not count.isdigit() or len(parts) < 2:
            continue
        counts[parts[0]] += int(count)
        if types.get(parts[-1]) != "記号" and not word.startswith("<"):
            words += int(count)
    return counts, words


def spellings() -> dict[int, list[str]]:
    """The spellings in each class, of the words the class is used for."""
    archive = ROOT / f".mlearn/package-sources/JMdict_e-{JMDICT['sha256']}.gz"
    if hashlib.sha256(archive.read_bytes()).hexdigest() != JMDICT["sha256"]:
        raise SystemExit("JMdict is not the pinned file")
    classes = defaultdict(list)
    with gzip.open(archive) as xml:
        for _, entry in ET.iterparse(xml):
            if entry.tag != "entry":
                continue
            senses, pos = [], []
            for sense in entry.findall("sense"):
                pos = [p.text for p in sense.findall("pos")] or pos
                senses.append({"pos": pos, "kana": RECIPE.KANA_ONLY in [m.text for m in sense.findall("misc")]})
            if RECIPE.news_class(entry, senses):
                for form in entry.findall("k_ele"):
                    for mark in form.findall("ke_pri"):
                        if mark.text.startswith("nf"):
                            classes[int(mark.text[2:])].append(form.findtext("keb"))
            entry.clear()
    return classes


counts, words = counted()
found = []
for number, forms in sorted(spellings().items()):
    times = sorted(counts[form] / words * 1_000_000 for form in forms)
    middle = float(f"{round(median(times), 2):.3g}")
    low, high = (times[int(share * (len(times) - 1))] for share in (0.1, 0.9))
    found.append(middle)
    print(f"nf{number:02} {len(forms)} spellings, median {middle}, eight of ten from {low:.2f} to {high:.2f}")
source = (ROOT / "language-plugins/japanese/src/frequency.rs").read_text()
table = re.search(r"PER_MILLION: \[f64; 48\] = \[(.*?)\]", source, re.S)
if [float(number) for number in re.findall(r"[\d.]+", table[1])] != found:
    raise SystemExit("frequency.rs has other numbers")
print(f"{words} words without symbols. frequency.rs has the same {len(found)} numbers.")
