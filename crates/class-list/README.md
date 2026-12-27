# Class lists

`class-list` reads the word list of a class and writes a curriculum: chapters, their order, and for each line the
word of the language package that is meant. The curriculum only points at words. It says nothing about the language and
nothing about what a learner knows.

The crate knows no language. It asks the package through the real host (`describe`, `read`, `links`), and it takes the
meanings from a dictionary pack (`dictionary-packs/FORMAT.md`). It is outside the workspace and has its own lock file:

```sh
cargo build --release --locked --manifest-path crates/class-list/Cargo.toml
```

## A full example

`klasse-2a.csv`:

```text
Kapitel 1 – Unterwegs (ab 11.01.);;
der Zug, ¨-e;le train;Der Zug fährt um acht.
die Bank, -en;la banque;Die Bank ist zu.
umfahren (umfuhr, hat umfahren);contourner;Wir umfahren die Stadt.
das Handy;le natel;Wo ist mein Handy?
die Schulle;l'école;Die Schule beginnt.
der Ausflugsbatzen;l'argent de la course;Bring ihn mit.
```

```sh
class-list read klasse-2a.csv --out klasse-2a.json --year 2027 \
  --manifest language-plugins/german/plugin.json --module german.wasm \
  --resource lexicon.sqlite=lexicon.sqlite --pack meanings.sqlite=de-fr.sqlite \
  --notation crates/class-list/notation/fr.json \
  --school ch.example.2a --school-pack school.sqlite --school-name "Classe 2a"
```

```text
Assumed: The columns are separated by ";".
Assumed: Column 1 has the words.
Assumed: Column 2 has the meanings.
Assumed: Column 3 is not used, such as examples or numbers.
Assumed: Chapters: "Kapitel 1 – Unterwegs (ab 11.01.)".

Line 6, unsure [362c1d223a54]: die Schulle | l'école
  The word is written almost like one in the dictionary.
  1. Schule (Schulen, die): l'école

Line 7, not found [807ff3a49bab]: der Ausflugsbatzen | l'argent de la course
  The dictionary does not have this word.

4 certain (1 of them with the meaning of the list), 1 unsure, 1 not found.
With the meaning of the list: the dictionary has this meaning at no other word, or at one that shares a meaning with this word. It cannot say whether the meaning is right.
The pack of the school has 2 words.
```

The teacher looks only at lines 6 and 7, and decides line 6:

```sh
class-list decide klasse-2a.json 362c1d223a54 --candidate 1
```

Later the list is corrected and read again. Decisions about lines that are still the same stay:

```sh
class-list read klasse-2a.csv --out klasse-2a.json --previous klasse-2a.json ...
```

## What goes in

CSV, TSV, `.xlsx` or lines as people paste them (`-` reads them from the standard input), in UTF-8, UTF-16 or
Windows-1252. The program finds the separator, the columns, the names of the columns and the chapters, and says
what it assumed. Each assumption has an option (`class-list read --help`).

- **Columns.** Two columns belong together if the package finds a word in the one and the pack has the other as its meaning.
  Other columns are articles and forms, or they are not used, such as examples.
- **Chapters** are lines with a counted word (*Kapitel 1*, *Kapitel 2*), or lines with one cell after an empty line. A date
  in the heading becomes the date of the chapter: `11.01.2027`, `2027-01-11`, or `11.01.` with `--year`.
- **A line** can have small words, forms and remarks: *der Tisch, -e*, *das Haus (¨-er)*, *aufstehen (stand auf, ist
  aufgestanden)*. A dash stands for the word, and a lone mark goes on one of its letters.
- **`--notation`** is a small file about how the lists are written, such as `notation/fr.json`: letters that are written in
  two ways, the endings after the article for many things, what stands for *somebody*, and `marks`, the abbreviations
  beside a word that say nothing against it, such as *Pl.* or *jdm.* It is data, and the program works without it, with more
  unsure lines.
- **Columns that you name** with an option are used, whatever their first lines look like. A column that is not used is said,
  even if it begins late.

**Limits.** 8 MB, 5,000 lines, 32 columns, 1,000 characters in a cell. An `.xlsx` may have 500 parts, unpack to 32 MB in
all, and each part to 150 times its size; the texts of its cells may have 8 MB together. Cells with a formula are left out,
and the program says so. Links are not followed. A file that defines its own entities, a sheet that does not end, and a table
with a quotation mark that is not closed are refused. A cell in quotes that goes over several lines is said. A refusal is one
sentence, and nothing is written: the curriculum and the pack of the school are replaced together or not at all.

## What becomes of a line

| State | |
|---|---|
| `certain` | nobody needs to look: every word of the line is accounted for, the forms agree, and each part of the meaning is in the pack or is marked as the teacher's own |
| `unsure` | something does not agree; `candidates` has the words to choose from |
| `notFound` | the package does not have the word |

The meaning beside the word chooses. Everything else in the line must agree with it: article, plural, verb forms. If two
words are left, or the only one does not fit, the line is unsure. The package has to account for each word of the line:

- A small word beside the word must be one that the package lists for it, such as *der* or *sich*. *nicht schlafen* = dormir is
  unsure, because the package connects *nicht* with no verb. A word that it cannot read makes the line unsure as well.
- Before a form such as a plural, the package must read the article as it does before the title. So *die Äpfel* is
  certain, and *das Äpfel* is not.
- A form or a remark in brackets must be a form of this word, or a mark. *die Maus (Hunde)* is unsure, and so is *die Bank (Geld)*:
  nothing tells a remark from a wrong form.
- A title that is equal only after folding, as *Masse* is to *Maße*, counts only if the package itself names it for this text.

| `reason` | |
|---|---|
| `word-and-meaning` | the word and its meaning are in the dictionary |
| `some-meanings` | the word is certain, but a part of the cell is nowhere in the pack; `ownMeanings` has it as the teacher's own. If the pack has the part at another word, as in *die Katze* = le chat / le camion, the line is unsure |
| `only-word` | only one word is written like this; the pack does not give it this meaning, so it is the one of the list, see below |
| `only-meaning` | no meaning beside it, but the word has only one |
| `phrase` | several words that the package has no entry for; kept as written, with the meaning of the list, see below |
| `phrase-open` | the same, but the meanings of its words do not speak for the meaning beside it |
| `teacher` | the teacher decided |
| `several-words`, `several-meanings` | more than one fits |
| `meaning-spelling`, `word-spelling` | nearly the same as one in the dictionary |
| `form-differs` | another article or form than in the dictionary |
| `meaning-elsewhere` | the pack has this meaning, or one like it, at another word |
| `not-understood`, `meaning-missing`, `word-missing` | a part cannot be read, or is not there |
| `perhaps-heading` | the first line, which may be the names of the columns |
| `same-word-twice` | without a pack: one word with two meanings in the list |
| `choice-gone` | the word or the meaning that the teacher chose no longer exists |
| `choice-unclear` | the teacher decided about a line like this, perhaps in another chapter |
| `not-in-package` | with `notFound` |

**`only-word` means that nothing in the pack speaks against the line, not that the meaning is right.** The word is certain, and
the meaning is shown as the teacher's own words. The pack has this meaning either at no word, or at a word that shares a
meaning with this one: *das Handy* = le natel is certain, because *Handy* and *Natel* share a meaning. If the meaning belongs only
to words that share nothing with this one, as in *der Tisch* = la chaise, the line is unsure with `meaning-elsewhere`, and
`candidates` has the word with its meanings and the words that the meaning belongs to, at most 12 in all. Some good
lines are asked too, such as *die Tablette* = la pilule, because the pack has *pilule* only at *Pille*. A wrong meaning
still gets through if no word of the pack has it, or if the two words share another meaning.

**`phrase` means that the line is a phrase with this meaning in the list, and no more.** It points at no word, and its
meaning is openly the teacher's. An expression that the package has, such as *Guten Morgen* or *zu Hause*, is no `phrase` but an
ordinary word. For the others the meanings of the single words are compared with the meaning of the list: at least one must be in
it, and only one word may be left over, if something in the meaning is left for it too. So *es regnet* = il pleut is certain (*il* is
there, and *pleut* is left for *regnet*), and *fünf plus zwei* = dix is `phrase-open`. A word in its dictionary form may not
be left over, because its meaning could have been found. So good phrases such as *Was kostet das?* = Combien ça coûte ? are
asked. This is a check, not a translation: *Mach die Tür zu!* = Ouvre la porte ! still gets through.

**Without a pack** in the language of the list, nothing can compare the meanings. A word is certain if the package names
only one, and the meaning is the one of the list. Everything else is unsure, phrases as well.

## The curriculum

One JSON file, `schema` `org.mlearn.class-list`, `schemaVersion` 1. The same list with the same package and pack gives the same bytes.

| Field | |
|---|---|
| `language`, `package`, `pack`, `school` | whose names are used |
| `title` | a heading above the first chapter |
| `source` | file name, checksum, and `lines`: the line of each entry |
| `assumed` | what the program assumed |
| `chapters` | in the order of the list, each with `title`, `date` and `entries` |

An entry has `id`, the cells as they were written (`word`, `meaning`, `forms`), `title` (the bare word), `state` and `reason`, and:

| Field | |
|---|---|
| `item` | the stable name of the word in the package |
| `meanings` | how the names of its links end, after the `~`: `tup3gn` for `de:written/Zug/noun/der/~tup3gn`. Missing in a certain entry: the meaning is the one of the list |
| `ownMeanings` | beside `meanings`: the parts of the cell that only the list has |
| `own` | the name in the layer of the school |
| `words` | for each word of a phrase the items it can be |
| `candidates` | what to choose from; `shown` is only for the person who chooses |
| `decision` | what the teacher chose |

- `id` is made from the cells of the line, so other lines do not change it. Equal lines get `-2`, `-3` in the order of the list.
- A decision belongs to its line in its chapter, not to the `id`: chapters may change places. It is asked again if the line is now
  in another chapter, if the chapter has another title, or if the chapter has equal lines and anything in it changed.
- Line numbers stand apart in `source`, because one new line moves all lines after it.

## The layer of the school

With `--school`, words that the package lacks get names that begin with `pack:<school>/`. No package gives such a name.
`--school-pack` writes them, and the teacher's own meanings of other words, as an ordinary dictionary pack
for the place `school.sqlite`. Only single words of it are found in a text.

## Where things are

| `src/` | |
|---|---|
| `table.rs`, `xlsx.rs` | from an untrusted file to cells |
| `layout.rs` | chapters and columns |
| `language.rs` | the questions to the package |
| `pack.rs` | meanings from a pack |
| `matching.rs` | which word a line means |
| `curriculum.rs`, `school.rs` | what is written |
| `staged.rs` | several files that are replaced together or not at all |

The tests use an invented language, so they need no built package.
