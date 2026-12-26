# German language package

Answers `describe`, `links`, `read`, `ask` and `check` (`crates/core/src/package.rs`). Meanings are in
English. It runs as a persistent guest; nothing in the app knows about it yet.

```sh
python3 -I tools/prepare-german.py acquire   # once, online: the files in data-pin.json
python3 -I tools/prepare-german.py build     # offline: the resource files
cargo build --locked --manifest-path language-plugins/german/Cargo.toml --target wasm32-unknown-unknown --release --lib
```

## What is known about a word

Something is a link of its own only if a learner can get it wrong while getting the rest right.

| Kind of link | Ends | Which words have it |
|---|---|---|
| `written` | form, sense | every word |
| `heard` | sound, sense | every word with a known sound |
| `reading` | form, sound | the same; the sound carries the stress |
| `gender` | form, gender | nouns whose gender cannot be worked out |
| `plural` | form, plural | nouns whose plural cannot be worked out |
| `past`, `participle`, `present` | form, form | verbs, only the forms that cannot be worked out |
| `auxiliary` | form, auxiliary | verbs with *sein*, or with both |
| `asks` | form, pattern | verbs, adjectives and nouns with a fixed case or preposition |

What can be worked out is a fact with its reason, never a link: *Handschuh* is *der* because of *Schuh*,
*Zeitung* is *die* because of *-ung*, *aufgestanden* comes from *stehen*. A rule of grammar is an item
of its own. When a form needs a word and a rule, such as *den Tisch*, both are named.

## Names

`de:word/<lemma>/<class>[/<mark>]`. The mark is what tells two words of one spelling apart: the gender of
a noun (`de:word/See/noun/der`), `sep` or `insep` of a verb with a prefix
(`de:word/umfahren/verb/sep`). If words are still the same, the plural is added to each of them
(`de:word/Bank/noun/die/Bänke`). If the plural is the same too, or the class has no such mark, an equals
sign and the first English meaning are added to each instead (`de:word/Gericht/noun/das/=court` and
`/=dish`). This is only for words that a dictionary lists apart because of their origin, never for two
meanings of one word. Never a number, because the order of a dictionary changes. Rules are
`de:rule/<name>`, fixed expressions `de:expression/<words>`.

A noun or verb with a prefix always has its mark, so a second word with another gender or prefix does not
rename the first. **Not solved yet:** a second word with the same mark, or a changed first meaning after `=`,
gives a new name, and nothing leads from the old one. Before a second dictionary is released, the build must
read the names of the last one, keep those that still exist, and give the others as `same_as`.

## Resource `lexicon.sqlite`

A key-value table as the host wants it. Text is UTF-8. Below, `id` is the name without `de:word/`.

| Key | Value |
|---|---|
| `metadata` | JSON: `schema` = `org.mlearn.german.lexicon`, `schemaVersion` = 1, `entries`, `sources` |
| `entry/<id>` | JSON, packed with zlib if that is shorter (packed data starts with `x`) |
| `form/<folded>` | plain text, one line for each analysis, the most usual first |
| `joins/<lemma of a verb>` | plain text, one line for each prefix: `<prefix>\t<id>` |
| `expression/<folded lemma of its rarest word>` | JSON: the fixed expressions with that word |

**Folded** is lower case with *ß* as *ss*. Umlauts stay; *ae* for *ä* is tried by the reader when a form is
missing. Every line has the true spelling, so *Masse* and *Maße* stay apart.

**A line of `form/`** is `<id>\t<spelling>\t<codes>\t<weight>`. The weight is a whole number, larger for more
usual. The codes are separated by blanks:

- noun: case and number, `ns gs ds as np gp dp ap`
- adjective: `pos`, `cmp` or `sup`, and the ending `-`, `e`, `er`, `es`, `en`, `em`, such as `cmp-en`
- verb: `inf`, `izu` (*aufzustehen*), `pp`, `ppr` (*stehend*), `imp-s`, `imp-p`, or tense, mood, person and
  number: `pi3s` (present indicative), `ti1p` (past indicative), `pk3s` (Konjunktiv I), `tk3s` (II). A form
  of a verb with a separable prefix that is written together only at the end of a clause ends in `+`,
  such as `pi3s+` for *umfährt* of *um·fahren*. It is never listed in two words, except where the verb
  without its prefix is no word: *strengt* has the line of `anstrengen/verb/sep` with `pi3s-`. A code that
  ends in `-` counts only if the prefix stands at the end of the clause; without it the line is dropped.
- The forms of a variant spelling (*muessen*, *reisst*) have the id of the usual word, so no word is named
  twice. Only verbs that others are built on, such as *kucken* in *wegkucken*, keep their own.
- pronoun, article: person or gender, case, number, such as `3ms-dat`, `f-ns`; other words: `-`

**An entry**, fields left out when empty:

```json
{"lemma":"Handschuh","class":"noun","gender":["der"],"genderFrom":"Schuh/noun/der",
 "plural":["Handschuhe"],"pluralFrom":"Schuh/noun/der","ipa":["ˈhantˌʃuː"],
 "parts":[{"text":"Hand","id":"Hand/noun/die"},{"text":"schuh","id":"Schuh/noun/der"}],
 "senses":[{"glosses":["glove"],"tags":[],"region":[],"source":"en"}],"weight":812}
```

Verbs have `prefix`, `separable`, `base` (id of the verb without prefix), `past`, `participle`, `present`
(only forms that cannot be worked out), `formsFrom` (id whose irregular forms it follows), `auxiliary`
(`haben`, `sein`) and `asks` (`{"case":"dat"}` or `{"preposition":"auf","case":"acc"}`, with
`"reflexive":true` if the verb has *sich* there). Other fields:
`region` (`AT`, `CH`, `DE-S`, ...), `variantOf` (id) with `variant` (`old`, `spoken`, `swiss`, `other`), and
`resembles` (`{"word":"gift","means":"present"}`), the English word a false friend is mistaken for.
`genderFrom` and `pluralFrom` are an id or an ending such as `-ung`. A `contraction` has `contracts`, the
words it is made of: a list of alternatives, each a list of `{"id":...,"text":...,"codes":...}`. The class `abbreviation` is for *z. B.*
and *ca.*

**A value of `expression/`** is a list of `{"name":...,"words":[{"id":...,"lemma":...,"text":...}],"senses":[...]}`,
written without blanks: the reader takes other layouts too, but they cost it more.

A meaning comes from English Wiktionary (`"source":"en"`), or else from the English translations in German
Wiktionary (`"source":"de"`). An entry without either has no senses, and the package says so.

## Sources

`data-pin.json` names every file with its checksum and licence. The text of HDT may only be passed on for
academic use, so HDT measures the package and nothing in the package is made from it.
