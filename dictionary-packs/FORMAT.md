# Dictionary packs

A language package says how a language works: its words, their forms, gender and sound. A **dictionary pack** says what
those words mean in **one** other language. It is one file with its own version, source and licence. It can be added,
changed or removed without a new language package, and one language can have many packs.

This document is all you need to make a pack. Check it before you pass it on:

```sh
python3 -I -B dictionary-packs/check.py <pack> [--words <lexicon.sqlite>] [--before <older version of the pack>] [--reviewed <list>]
```

Exit code 0 means valid. Exit code 1 comes with one sentence for each fault. `--words` takes the word file of the
language package and also compares the names: an anchor that it does not have is a fault, a word that it does not have is
only counted. **Use `--before` for every new version:** a name that moved to another meaning, or that is gone although its text
is still there, cannot be seen in one file alone, and learners would keep the damage. It also refuses a file that has other content
under the same `version`, and it prints every anchor that moved: read each of them, because an anchor says what a learner already
knows. `--reviewed` names the texts with a semicolon that you have read (see "A text"). The tests of the checker:

```sh
python3 -I -B -m unittest discover -s dictionary-packs/tests
```

## A full example

A pack from German to French with four words. Save it as `make.py`, run `python3 make.py de-fr.sqlite`, then the checker.

```python
import json, sqlite3, sys, zlib

items = {
    # The meaning has an anchor: every other pack with this anchor means exactly the same. Its name stays yours.
    "de:word/Tisch/noun/der": {"meanings": [
        {"name": "table", "anchor": "k7q2mx", "texts": [{"text": "table", "article": "la"}], "source": "me"}]},
    # Two meanings without an anchor: each has a name of its own. The usual one comes first.
    "de:word/Schloss/noun/das": {"meanings": [
        {"name": "chateau", "texts": [{"text": "château", "article": "le"}], "source": "me"},
        {"name": "serrure", "texts": [{"text": "serrure", "article": "la"}], "source": "me",
         "examples": [{"text": "Das Schloss klemmt.", "word": [[4, 11]], "means": "La serrure est bloquée."}]}]},
    # A word that French speakers misread.
    "de:word/Figur/noun/die": {
        "meanings": [
            {"name": "corps", "texts": [{"text": "silhouette", "article": "la"}, {"text": "ligne", "article": "la"}],
             "source": "me", "notes": ["la forme du corps"]}],
        "falseFriends": [{"word": "figure", "means": "visage"}]},
    # Only in Switzerland, and spoken.
    "de:word/Znüni/noun/das": {"meanings": [
        {"name": "pause", "texts": [{"text": "dix-heures", "article": "les", "gender": "m pl"}], "source": "me",
         "labels": ["colloquial"], "regions": ["CH"]}]},
}
metadata = {
    "schema": "org.mlearn.dictionary-pack", "schemaVersion": 2,
    "id": "org.example.de-fr", "version": "1.0", "name": "Allemand – français",
    "language": "de", "meaningLanguage": "fr", "meaningLanguageName": "français",
    "words": {"package": "org.mlearn.german", "release": "1"},
    "license": "CC-BY-SA-4.0", "attribution": "Marie Exemple",
    "sources": [{"id": "me", "name": "Marie Exemple", "license": "CC-BY-SA-4.0", "attribution": "Marie Exemple"}],
    "items": len(items),
}

def value(record):
    plain = json.dumps(record, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    return zlib.compress(plain, 9) if len(plain) > 300 else plain

db = sqlite3.connect(sys.argv[1])
db.execute("CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID")
db.execute("INSERT INTO resource_entries VALUES('metadata', ?)", (json.dumps(metadata, ensure_ascii=False).encode("utf-8"),))
db.execute("INSERT INTO resource_entries VALUES('texts', ?)", (value({"kind.gender": "Genre", "region.CH": "Suisse"}),))
for name, record in items.items():
    db.execute("INSERT INTO resource_entries VALUES(?, ?)", ("item/" + name, value(record)))
db.commit()
db.execute("VACUUM")
db.close()
```

## The file

An SQLite file with this one table and nothing else, no view, trigger or second index:

```sql
CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID;
```

- Not in WAL mode, text in UTF-8. Both are what SQLite does by default.
- Every value is stored as a **BLOB**, never as text. In Python that means `bytes`, not `str`.
- Every text is UTF-8, composed (Unicode NFC), without line breaks or other control characters, and without blanks
  around it.

| Key | Value | |
|---|---|---|
| `metadata` | the object below, plain JSON, never packed | needed |
| `item/<name of an item>` | what this item means | one for each item |
| `texts` | labels and rule texts in the language of the meanings | optional |
| `form/<form in small letters>` | list of names of the pack's own words | only for own words |
| `older/<older name of an own word>` | list with the one name it has now | only for own words that were renamed |

Any other key is a fault. A value other than `metadata` may be packed with zlib. A reader knows it by its first byte,
`x` (0x78), which every zlib library writes by default. Pack only what is longer than about 300 bytes: unpacking costs
more than reading.

**JSON:** each field once, no `NaN`, and no field that this document does not name. A field that is empty is left out.

| Limit | |
|---|---|
| the file | 64 MiB (67,108,864 bytes) |
| entries | 1,000,000 |
| a key | 256 bytes, so the name of an item has at most 251 |
| a stored value | 64 KiB |
| a value once it is unpacked | 16 KiB (16,384 bytes) |
| the names of an item | 128: every meaning and each of its older names, times the word and each of its older names |

**The length of a text is counted in bytes of UTF-8**, here and below. A letter of French has 1 or 2 bytes, one of Russian 2, one of Japanese 3, and none has more than 4.

**The names of an item** are counted because a learner's history is looked for under all of them, and one call has a limit.
A word with 24 meanings can have 104 older names of meanings. An own word with 3 older names and 2 meanings can have 30, because (1 + 3) x (2 + 30) = 128.

## `metadata`

Every field but `leadingWords` is needed.

| Field | |
|---|---|
| `schema` | `org.mlearn.dictionary-pack` |
| `schemaVersion` | `2`, a whole number: not `2.0`, not `true` |
| `id` | the pack's own name for ever: 3 to 64 small letters, digits, dots and hyphens, with a letter or digit at both ends. Begin with a domain or a name that is yours |
| `version` | 1 to 64 letters, digits and `. _ + -`; another one for every file with other content that you pass on, so that a teacher can tell which one a learner has |
| `name` | what a learner sees when choosing, at most 800 bytes |
| `language` | the language of the words, as a tag: `de`, `ja` |
| `meaningLanguage` | the language of the meanings: `fr`. Not the same as `language` |
| `meaningLanguageName` | that language in its own words: `français`, at most 240 bytes |
| `leadingWords` | words that can lead a meaning and say nothing, such as articles: `["l'", "le", "la", "un", "une", "se"]`. A learner's own card that says *table* then fits *la table*. At most 32, in small letters; one that is written together with the next word ends in `'` |
| `words` | `{"package": ..., "release": ...}`: the language package whose names you used, and the release of its names. Another package does not use the pack |
| `license` | the licence of the whole pack, if possible as an SPDX name: `CC-BY-SA-4.0` |
| `attribution` | whom to name for the whole pack, at most 2000 bytes |
| `sources` | 1 to 16 sources |
| `items` | how many keys begin with `item/`. A file that lost some is found out by it |

**A source** has `id` (1 to 16 small letters, digits, hyphens), `name`, `license` and `attribution`, and if you know them
`url`, `retrieved` (a date, `2026-12-27`) and `sha256` (of the file it came from).

A text written by a language model is not a source. Such a meaning does not belong in a pack.

## An item: `item/<name>`

The name is the one that the language package gives, whole and unchanged, such as `de:word/Tisch/noun/der`,
`de:expression/es gibt` or `jmdict:1311110`. You never build a name: take it from the word file of the package (see
"What a language package gives"). Its general shape is a short word in small letters, a colon and a rest, without `>` and `#`.
Where such a sign is part of a word it is written `%3E`, `%23`, `%2F` for `/` and `%25` for `%`.

The value is an object:

| Field | |
|---|---|
| `meanings` | needed: 1 to 24 meanings, **in the order a learner should see them**. The most usual one is first |
| `falseFriends` | 1 to 8 of `{"word": ..., "means": ...}`: a word of the meaning language that looks like this one, and what it means there, also said in the meaning language. The word has at most 100 bytes, where each sign `/ % > #` counts as three; what it means has at most 800 |
| `word`, `was` | only for the pack's own words, see below |

False friends belong to a pair of languages, so they stand in the pack: *Figur* misleads a French speaker, *Gift* an
English one.

### A meaning

| Field | |
|---|---|
| `name` | what your pack calls this meaning: 1 to 32 small letters `a` to `z`, digits and hyphens. Without it, the meaning is called by its anchor |
| `anchor` | the place in the language package that means exactly the same, in the same signs. One of the two is needed |
| `texts` | needed: 1 to 12 words that say this one meaning, the best first |
| `source` | needed: the `id` of the source it comes from. A meaning whose source `metadata` does not have is not shown |
| `labels` | how it is used, from the list below |
| `regions` | where it is said, if not everywhere: `CH`, `AT`, or a part of a country such as `DE-S`. Two capital letters, and if needed a hyphen and 1 to 3 capital letters or digits |
| `asks` | the patterns in which the word has this meaning: 1 to 8 codes from the README of the language package, such as `auf+acc`. Codes and not words, because a learner sees them in the language of the pack |
| `examples` | 1 to 4 sentences that show the word in this meaning, see below |
| `notes` | 1 to 4 short texts of at most 1200 bytes that keep it apart from the others |
| `was`, `splitFrom` | older names of this meaning, see "Names stay" |

**A text** is an object, so that a list a teacher wrote can be compared with the bare word:

| Field | |
|---|---|
| `text` | needed: `table`, at most 800 bytes, without article |
| `article` | if the source tells it: `la`, `l'`; at most 64 bytes, as `gender` |
| `gender` | if the article does not show it: `f`, in the usual short form of the meaning language. With `pl` as one of its words (`pl`, `f pl`) it is a plural; an article in the plural shows such a text first |

It is shown as *la table* and *l'école (f)*: no blank after an apostrophe.

**One text says one thing.** Sources often write several things into one: *peanuts; a low, minuscule price*, or a translation with its
example behind it. Take that apart when you build the pack: two words are two texts, an explanation is a note, a sentence is an
example. The checker refuses a text with a semicolon, unless it stands inside brackets, where it is part of a remark. If one is a single text all the same, put it on a list, on each line the item, a
tab and the text, and give that list with `--reviewed`.

**An example** is a sentence in the language that is learned:

| Field | |
|---|---|
| `text` | needed: the sentence, at most 800 bytes, without quotation marks around it |
| `word` | needed: where the word stands in it, as `[[from, to]]` in bytes of UTF-8, 1 to 8 places, one after the other. `to` is the first byte behind it |
| `means` | the sentence in the language of the meanings, at most 800 bytes |
| `by` | who wrote it, at most 240 bytes |

An example in which you cannot find the word does not belong in the pack.

**Labels:** `colloquial` `slang` `vulgar` `derogatory` `humorous` `ironic` `euphemistic` `childish` `formal` `literary`
`jargon` `dated` `archaic` `obsolete` `historical` `rare` `regional` `dialectal` `nonstandard` `figurative` `idiomatic`,
and for grammar `transitive` `intransitive` `reflexive` `impersonal` `singular-only` `plural-only` `uncountable`.
They are codes; the learner sees them in words. Put anything else in `notes`.

## Names and anchors

What a learner knows is kept under the name that your pack gives a meaning. An anchor says that it means the same as a meaning in
another pack, and decides what happens when the learner changes packs.

- **An anchor** is a place that the language package owns: one numbered meaning of a word, without a text in another
  language. Two packs that name the same anchor say that they mean the same thing, and *known* in one is *known* in the other.
- **Without an anchor** the meaning belongs to your pack alone. In any other pack it is untracked.

Use an anchor **only** if the source itself says which meaning it translates, as the translations in German Wiktionary
do, or if a person compared the two. These are not enough, and such a meaning gets no anchor:

- the word has only one anchor and you have only one meaning,
- a text looks alike in both, when more than one anchor has that text,
- your meaning is wider or narrower than the anchor, or covers two of them.

A missing match costs the learner one more tap. A wrong one says *known* about something the learner never saw.

**A wrong match is taken back** with the next version of your pack: the meaning keeps its name and loses the anchor, or gets the right
one. If it had no name of its own, its name was the anchor, so `{"anchor": "k7q2mx"}` becomes `{"name": "k7q2mx"}`. What the learner
said about your meaning stays; what only the match made known goes.

You choose the names, such as `chateau`. A short word is easier to keep than a number, because numbers move.

## Names stay

1. **A name is given once.** Correct a spelling, add a text, change the order: the name stays.
2. **Never use a name again** for another meaning, not even after the first one is gone.
3. **Renamed:** the meaning gets the new name, and `"was": ["old"]`. The learner's history counts fully. An anchor that is added,
   changed or taken away renames nothing, if the name stays.
4. **Divided:** each part gets a new name and `"splitFrom": ["old"]`. The parts start untracked, and the old one keeps
   its history. The same goes for a meaning whose sense really changed.
5. **Joined:** the new, wider meaning gets a new name and `splitFrom` with all the old ones. Never `was`, because who knew
   one half does not know both.

`was` and `splitFrom` hold 1 to 16 names that this pack once gave **under the same item**. One old name can stand in the `was` of only
one meaning, and never in `splitFrom` as well. You cannot give the names of other packs there. Keep
the entries in every later version. Start each version from the one before it, not from the source, so that no name is lost.

## Texts and labels: `texts`

One object from the name of a text to the text: `{"rule.dative.name": "datif", "region.CH": "Suisse"}`. It holds what
mLearn says **about** the words: names of links, cases, rules and regions. Every text has 1 to 1200 bytes. All of
them together have at most 16 KiB.

- `label.<label>` and `region.<region>` for the labels and regions above.
- The other names come from the language package, which lists them in its README with their English text.

A name has at least two parts of letters, digits and hyphens, joined by dots, and begins with a small letter. A text that is missing is shown in
English. An unknown name does no harm. A new language needs no program: whoever makes the pack translates this one object.

## Words that the language package does not have

**An item that the package does not know** is no fault. Nobody will see it, and the checker counts it. It can stay: a
later language package may have the word.

**Own words.** A pack can also bring words of its own. This is for the list of a school, not for a big dictionary.

- The item is named `pack:<id of this pack>/<word>`, such as `pack:ch.school.2a/Znüni`.
- It has `"word": {"title": "Znüni", "facts": [{"label": "Pluriel", "value": "Znüni"}]}`. `title` is needed and has at
  most 400 bytes, where each sign `/ % > #` counts as three; there are 1 to 8 `facts`, whose `label` has at most 240 bytes and whose `value` 800. They are
  shown and never asked.
- `form/<form>` lists the names of the own words that are written like this: `form/znüni` has `["pack:ch.school.2a/Znüni"]`, at most 16 names. The
  form is in small letters. If the language package folds more than that, such as *ß* to *ss*, its README says so.
  Every own word needs at least one form, and every form only names own words. Only single words are found in a text, not phrases.
- If an own word is renamed, `"was": ["pack:ch.school.2a/Znueni"]` stands beside `meanings`, 1 to 16 names, and the key `older/pack:ch.school.2a/Znueni` has
  `["pack:ch.school.2a/Znüni"]`. The two must agree, and so the app can see with one look that no second word claims the old name.
  An older name is an own word of this pack, it is no word of the pack any more, and it leads to one word only.
  If a word was divided, its parts have no `was`: who knew it does not know each of them.

A school's file is an ordinary pack: its own words, and beside them ordinary items such as `de:word/Tisch/noun/der`
where the teacher's French is not in the big pack. It has its own `id`, and its `source` is the list. It has a place of its own (see below), so the
big pack can be changed without it.

## What the app does with a pack

A language package reads up to three files with these names. Each may be missing.

| File | |
|---|---|
| `meanings.sqlite` | the pack that the learner chose |
| `meanings-2.sqlite` | a second chosen pack, for words that the first does not have |
| `school.sqlite` | a school's own pack, at most 8 MiB |

**Which meanings are shown.** Those of the first pack. If it does not have the item: those of the second, marked with
their language. If neither has it: mLearn says that the meaning is missing, and gender, forms and sound work as
always. The two are never mixed within one word. A language that was not chosen is never shown. The meanings of the school's
pack come after them, marked with its `name`; if it is the only one that has the word, they stand alone.

**Under which name knowledge is kept.** The name of a link ends in `<id of the pack>~<name of the meaning>`. An anchor adds that this
link is the same as `~<anchor>`:

```text
de:written/Tisch/noun/der/org.example.de-fr~table     the same as de:written/Tisch/noun/der/~k7q2mx
de:written/Schloss/noun/das/org.example.de-fr~serrure
```

**Changing packs, step by step.** A learner with the French pack knows the gender of *Schloss*, *la table* (anchor
`k7q2mx`) and *la serrure* (no anchor).

| | Gender of *Schloss* | *Tisch*, anchor `k7q2mx` | *Schloss*, `…de-fr~serrure` |
|---|---|---|---|
| 1. French pack | Known | Known | Known |
| 2. changes to English | Known | Known: *table* is the same anchor | *lock* is untracked |
| 3. answers *lock* wrongly | Known | Known | *lock* is Unknown, *la serrure* is as it was |
| 4. takes the French pack back | Known | Known | Known again |
| 5. removes every pack | Known | kept, not shown | kept, not shown |

Nothing is copied, converted or deleted at any step. The names in the pack decide alone what is shown.

**Files that do not fit.**

| | |
|---|---|
| `schemaVersion` is higher than the reader knows | the pack is not used, as if it were not there, and mLearn says that it needs a newer version |
| the file is no pack, is for another language, or is damaged | not used, and mLearn says so. The language works on without it |
| made for the words of another language package | not used, and mLearn says so |
| one value is damaged, or breaks a rule about names | this word counts as missing in this pack, and mLearn says that its entry cannot be read |
| a false friend, a label, a region, a note, a fact or an article breaks a rule | only this part is left out, and mLearn says that some of the entry cannot be read |
| a meaning names no source, or one that `metadata` does not have | the same: this meaning is left out |
| made for another release of the word names | used. The language package knows the older names of its words and anchors |
| an anchor that the package does not know | shown, but it can match only a pack with the same anchor |

A change of this format that an old reader would misunderstand raises `schemaVersion`.

## What a language package gives

A pack needs names, so a language package publishes two things.

**1. Its word file**, which `--words` takes. It has the same table, and in it:

- `metadata` with `package`, its own id, `release`, the release of its names, and `itemKeys`, which says where the items are:
  `{"de:word/": "entry/"}` means that `de:word/Tisch/noun/der` is described under `entry/Tisch/noun/der`. There the
  escaped signs of a name are written as themselves.
- In the description of an item `anchors`, the list of its anchors: `["k7q2mx", "p3ndw8"]`. If each meaning is described there with a
  `name` of its own, the metadata says in which list instead: `"anchorsIn": {"jmdict:": "senses"}`.
- `older/<old name of an item>`: a list of the names it has now. Two or more if the word was divided.

**2. A list of names** for people and for its own next build: each item, each anchor, and the definition of that anchor in
the language itself, so that you can see what `k7q2mx` stands for. A name that is in it is never given to something else.

**For German** the list is `language-plugins/german/names/words.tsv.xz`. This shows the anchors of *Tisch*, each with its
definition:

```sh
xz -dc language-plugins/german/names/words.tsv.xz | grep '^item.Tisch/noun/der'
```

The word file is not in the repository, because it has 98 MB. `python3 -I tools/prepare-german.py acquire` fetches the pinned
sources, and `python3 -I tools/prepare-german.py build` makes it. Without it the checker still checks everything but the
names of words and anchors.
