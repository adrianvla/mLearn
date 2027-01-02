"""Bounded offline recipe regression: restrictions, inherited POS, stable IDs.

The small records use public JMdict vocabulary; structure is deliberately
authored to exercise every restriction without depending on a network snapshot.
"""
import gzip
import importlib.util
import json
from pathlib import Path
import sqlite3
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
spec = importlib.util.spec_from_file_location("prepare_japanese", ROOT / "tools/prepare-japanese.py")
recipe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recipe)

XML = """<?xml version="1.0"?>
<JMdict>
<entry><ent_seq>1379430</ent_seq><k_ele><keb>生物</keb></k_ele>
<k_ele><keb>生き物</keb></k_ele>
<r_ele><reb>せいぶつ</reb><re_restr>生物</re_restr></r_ele>
<r_ele><reb>いきもの</reb><re_restr>生き物</re_restr></r_ele>
<sense><stagk>生物</stagk><stagr>せいぶつ</stagr><pos>noun (common) (futsuumeishi)</pos><gloss>living thing</gloss></sense>
<sense><stagk>生き物</stagk><stagr>いきもの</stagr><gloss>creature</gloss></sense>
</entry>
<entry><ent_seq>1379440</ent_seq><k_ele><keb>生物</keb></k_ele>
<r_ele><reb>なまもの</reb></r_ele>
<sense><pos>noun (common) (futsuumeishi)</pos><gloss>raw food</gloss></sense>
</entry>
<entry><ent_seq>1198180</ent_seq><k_ele><keb>会う</keb></k_ele><k_ele><keb>遭う</keb></k_ele>
<k_ele><keb>遇う</keb><ke_inf>rarely used kanji form</ke_inf></k_ele>
<r_ele><reb>あう</reb></r_ele>
<sense><pos>Godan verb with 'u' ending</pos><gloss>to meet</gloss></sense>
<sense><misc>word usually written using kana alone</misc><misc>colloquial</misc>
<s_inf>esp. 遭う when in kanji</s_inf><gloss>to have an accident</gloss></sense>
</entry>
<entry><ent_seq>1579110</ent_seq><k_ele><keb>今日</keb></k_ele>
<r_ele><reb>きょう</reb><re_inf>gikun (meaning as reading) or jukujikun (special kanji reading)</re_inf></r_ele>
<sense><pos>noun (common) (futsuumeishi)</pos><lsource xml:lang="por">hoje</lsource><gloss>today</gloss></sense>
</entry>
<entry><ent_seq>1259290</ent_seq><k_ele><keb>見る</keb><ke_pri>ichi1</ke_pri></k_ele>
<r_ele><reb>みる</reb><re_pri>ichi1</re_pri></r_ele>
<sense><pos>Ichidan verb</pos><gloss>to see</gloss></sense>
</entry>
<entry><ent_seq>1365450</ent_seq><k_ele><keb>診る</keb><ke_pri>ichi1</ke_pri></k_ele>
<r_ele><reb>みる</reb><re_pri>ichi1</re_pri></r_ele>
<sense><pos>Ichidan verb</pos><gloss>to examine (medically)</gloss></sense>
</entry>
<entry><ent_seq>1392570</ent_seq><k_ele><keb>前</keb><ke_pri>ichi1</ke_pri></k_ele>
<r_ele><reb>ぜん</reb><re_pri>ichi1</re_pri></r_ele>
<sense><pos>prefix</pos><gloss>former</gloss></sense>
<sense><pos>noun (common) (futsuumeishi)</pos><gloss>before</gloss></sense>
</entry>
<entry><ent_seq>1392580</ent_seq><k_ele><keb>前</keb><ke_pri>ichi1</ke_pri></k_ele>
<r_ele><reb>まえ</reb><re_pri>ichi1</re_pri></r_ele>
<sense><pos>noun (common) (futsuumeishi)</pos><gloss>in front (of)</gloss></sense>
</entry></JMdict>"""
ASSETS = ROOT / "language-plugins/japanese/assets"
CHARACTERS = (ASSETS / recipe.PIN["kanjidic2"]["artifactPath"], ASSETS / recipe.PIN["kradfile"]["artifactPath"])

# A newspaper of 300 words and 40 signs, in the format of the pinned list.
NEWSPAPER = (
    ["##  a line without a word", "会っ+会う+270\t30", "遭う+271\t10", "生物+1\t20", "今日+1\t10", "見+見る+102\t40", "見る+103\t10",
     "診る+103\t2", "みる+103\t8", "前+22\t20", "前+1\t49", "まえ+1\t1", "の+419\t100", "。+468\t40"],
    ["1\t名詞", "22\t名詞\t接頭", "102\t動詞\t一段\t連用形", "103\t動詞\t一段\t見出し形", "270\t動詞\t五段・ワ行\t連用タ接続",
     "271\t動詞\t五段・ワ行\t見出し形", "419\t助詞\t格助詞", "468\t記号\t句点"],
)

from japanese_alike import Word, alike  # noqa: E402


def word(written: str, reading: str, gloss: str) -> Word:
    return Word({"headword": written, "senses": [{"glosses": [gloss]}], "variants": [
        {"written": written, "reading": reading}, {"written": reading, "reading": reading}]})


LIKELY = alike(
    {"company": word("会社", "かいしゃ", "company"), "society": word("社会", "しゃかい", "society"), "meeting": word("会議", "かいぎ", "meeting"),
     "firm": word("商社", "しょうしゃ", "company"), "wait": word("待つ", "まつ", "to wait"), "hold": word("持つ", "もつ", "to hold"),
     "bridge": word("橋", "はし", "bridge"), "chopsticks": word("箸", "はし", "chopsticks"), "read": word("読む", "よむ", "to read"),
     "aunt": word("おばさん", "おばさん", "aunt"), "grandmother": word("おばあさん", "おばあさん", "grandmother")},
    {"meeting": 900, "society": 10},
    {"待": {"寸", "土", "彳"}, "持": {"寸", "土", "扎"}},
)
others = lambda name, kind: [other for other, _ in LIKELY.get(name, {}).get(kind, [])]
# The same characters come before one shared character, however often that word is met, and the same meaning never.
assert others("company", "looks") == ["society", "meeting"], LIKELY["company"]
assert (others("wait", "looks"), others("bridge", "sounds"), others("bridge", "looks")) == (["hold"], ["chopsticks"], [])
assert others("aunt", "looks") == others("aunt", "sounds") == ["grandmother"]
assert "read" not in LIKELY and all(0 < value < 0.5 for found in LIKELY.values() for pairs in found.values() for _, value in pairs)

ENRICHMENT = {"pitch": [["会う", "あう", [{"position": 1, "tags": []}]]], "levels": []}

assert "連体詞" in recipe.classes([["noun or verb acting prenominally"]])
assert "連体詞" not in recipe.classes([["adverb (fukushi)"]])
assert "形容詞" in recipe.classes([["adjective (keiyoushi) - yoi/ii class"]])
assert "形容詞" not in recipe.classes([["'taru' adjective", "adverb taking the 'to' particle"]])
assert "助詞" not in recipe.classes([["nouns which may take the genitive case particle 'no'"]])
assert recipe.classes([["particle", "conjunction"]]) == ["助詞", "接続詞", "接続助詞"]
assert recipe.classes([["particle"], ["conjunction"]]) == ["助詞", "接続詞"]

def said(pack, item):
    with sqlite3.connect(pack) as db:
        return recipe.opened(db.execute("SELECT value FROM resource_entries WHERE key=?", ("item/" + item,)).fetchone()[0])["meanings"]


with tempfile.TemporaryDirectory(prefix="japanese-preparation-") as temporary:
    root = Path(temporary)
    source = root / "fixture.gz"
    with gzip.open(source, "wb") as output:
        output.write(XML.encode())
    first = root / "first.sqlite"
    recipe.prepare_index(source, first, ENRICHMENT, names=recipe.MeaningNames(root / "none"), english=root / "ja-en.sqlite", character_archives=CHARACTERS, newspaper=NEWSPAPER)
    with sqlite3.connect(first) as db:
        def value(key):
            data = db.execute("SELECT value FROM resource_entries WHERE key=?", (key,)).fetchone()[0]
            return recipe.opened(data)
        assert {c["id"] for c in value("form/生物")} == {"jmdict:1379430", "jmdict:1379440"}
        assert {c["reading"] for c in value("form/生物")} == {"せいぶつ", "なまもの"}
        restricted = value("form/生き物")
        assert len(restricted) == 1 and restricted[0]["reading"] == "いきもの"
        assert restricted[0]["classes"] == ["名詞"]
        # A spelling without a pitch or level of its own names the ones that have it.
        assert value("form/あう")[0]["others"] == ["会う"]
        assert value("form/遭う")[0]["others"] == ["会う"]
        assert "others" not in value("form/会う")[0]
        assert value("entry/1379430")["targetId"] == "jmdict:1379430"
        assert value("metadata")["schema"] == "org.mlearn.japanese.lexicon"
        assert value("metadata")["linguisticSchema"] == {"id": "org.mlearn.japanese.linguistic", "version": 1}
        variants = {(v["written"], v["reading"]) for v in value("entry/1379430")["variants"]}
        assert ("生物", "せいぶつ") in variants and ("生き物", "いきもの") in variants
        assert ("生物", "いきもの") not in variants and ("生き物", "せいぶつ") not in variants
        # What JMdict says about use reaches the package; what it does not say is left out.
        meet = value("entry/1198180")
        assert meet["rare"] == ["遇う"]
        assert value("entry/1259290")["common"] and "common" not in value("entry/1379430")
        assert meet["perMillion"] == 133000, "every form and spelling of a word counts"
        assert value("entry/1579110")["perMillion"] == 33300
        for ambiguous in ("1379430", "1379440"):
            assert "perMillion" not in value("entry/" + ambiguous), "生物 can be either, so it is neither"
        seen, examined = (value("entry/" + seq)["perMillion"] for seq in ("1259290", "1365450"))
        assert (seen, examined) == (193000, 6670), "みる goes to the word that is far more frequent"
        for shared in ("1392570", "1392580"):
            assert "perMillion" not in value("entry/" + shared), "前 is まえ or ぜん, and nothing says which"
        assert set(meet["senses"][0]) == {"name", "pos"}
        assert value("entry/1379430")["senses"][0]["forms"] == ["生物"]
        accident = meet["senses"][1]
        assert (accident["kana"], accident["usage"], accident["only"]) == (True, ["colloquial"], "遭う")
        # What it means stands in the pack, under the name the dictionary gives.
        english = said(root / "ja-en.sqlite", "jmdict:1198180")
        assert [one["anchor"] for one in english] == [sense["name"] for sense in meet["senses"]]
        assert english[1]["notes"] == ["esp. 遭う when in kanji"]
        assert all("meanings" not in group for group in value("character/6a4b")["groups"])
        today = value("entry/1579110")
        assert "rare" not in today, "a special reading is not a rare one"
        assert today["senses"][0]["origin"] == [["por", "hoje"]]
    second = root / "second.sqlite"
    recipe.prepare_index(source, second, ENRICHMENT, names=recipe.MeaningNames(root / "none"), english=root / "ja-en.sqlite", character_archives=CHARACTERS, newspaper=NEWSPAPER)
    assert recipe.digest(first) == recipe.digest(second), "Identical pin/recipe must rebuild byte-identically"
    with sqlite3.connect(root / "linguistic.sqlite") as db:
        db.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY,value BLOB NOT NULL) WITHOUT ROWID")
        recipe.prepare_enrichment(db, {"pitch": [
            ["生物", "せいぶつ", [{"position": 0, "tags": ["n"]}]],
            ["生物", "セイブツ", [{"position": 2, "tags": ["n"]}]],
            ["生き物", "いきもの", [{"position": 0, "tags": ["n"]}]],
        ], "levels": [["生き物", "いきもの", 3]]})
        def linguistic(written, reading):
            data = db.execute("SELECT value FROM resource_entries WHERE key=?", (recipe.reading_key(written, reading),)).fetchone()[0]
            return recipe.opened(data)
        assert {p["drop"] for p in linguistic("生物", "せいぶつ")["accent"]} == {0, 2}
        assert linguistic("生物", "せいぶつ")["jlpt"] == []
        assert linguistic("生き物", "いきもの")["jlpt"] == [3]
        assert all(set(accent) == {"drop", "pos"} for accent in linguistic("生物", "せいぶつ")["accent"])
        assert db.execute("SELECT value FROM resource_entries WHERE key=?", (recipe.reading_key("生物", "いきもの"),)).fetchone() is None
    for value in [{"text": "short"}, {"text": "long " * 200}]:
        assert recipe.opened(recipe.stored(value)) == value
    try:
        recipe.stored({"value": "x" * 65536})
        raise AssertionError("The codec must bound decompressed values, not just compressed bytes")
    except RuntimeError:
        pass
    print("JAPANESE_ENRICHMENT_PREPARATION_PROOF variants/reading-restrictions/codec PASS")
    # A gloss edit changes display content, never the entry's learner identity.
    reordered = XML.replace(
        "<sense><stagk>生物</stagk><stagr>せいぶつ</stagr><pos>noun (common) (futsuumeishi)</pos><gloss>living thing</gloss></sense>",
        "<sense><stagk>生物</stagk><stagr>せいぶつ</stagr><pos>noun (common) (futsuumeishi)</pos><gloss>organism</gloss></sense>",
    )
    with gzip.open(source, "wb") as output:
        output.write(reordered.encode())
    recipe.prepare_index(source, second, ENRICHMENT, names=recipe.MeaningNames(root / "none"), english=root / "ja-en.sqlite", character_archives=CHARACTERS, newspaper=NEWSPAPER)
    with sqlite3.connect(second) as db:
        entry = recipe.opened(db.execute("SELECT value FROM resource_entries WHERE key='entry/1379430'").fetchone()[0])
        assert entry["targetId"] == "jmdict:1379430"
        assert [one["text"] for one in said(root / "ja-en.sqlite", "jmdict:1379430")[0]["texts"]] == ["organism"]
print("JAPANESE_PREPARATION_PROOF restrictions/inherited-POS/reproducibility/entry-identity PASS")
