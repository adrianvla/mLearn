# German language package

Answers all seven calls of `crates/core/src/package.rs`. What the words mean comes
from dictionary packs (`dictionary-packs/FORMAT.md`), one Wasm for all of them. It runs as a persistent guest;
nothing in the app knows about it yet.

```sh
python3 -I tools/prepare-german.py acquire   # once, online: the files in data-pin.json
python3 -I tools/prepare-german.py build     # offline: lexicon.sqlite, the words
python3 -I tools/prepare-german.py pack      # offline: the packs for French, English and Russian
python3 -I tools/prepare-german.py counts    # offline: whether the numbers are near those in counts.json
python3 -I tools/prepare-german.py release   # keep the names of this build in names/, for the next one
cargo build --locked --manifest-path language-plugins/german/Cargo.toml --target wasm32-unknown-unknown --release --lib
```

The publisher of the Wiktionary extracts replaces them about once a week, so a pin holds only for a while, and `acquire` then says "is
another file now". For a build that is no release, such as one of a test installer, the state of today is good enough:

```sh
python3 -I tools/prepare-german.py acquire --newest   # only what a build needs, and state.json beside it
export MLEARN_GERMAN_PIN="$PWD/.mlearn/german-sources/state.json"
python3 -I tools/prepare-german.py build && python3 -I tools/prepare-german.py pack && python3 -I tools/prepare-german.py counts
```

`counts` takes the place of the hash: it stops if an extract or a pack has much less or more than the state in `counts.json`, or if frequent
words lost their meaning. The day of the newest source stands in the version of each pack, `2.0+20261218`. **A release is built from a pinned
state whose names are in `names/`**, because what a learner knows is kept under them.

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

## Dictionary packs

| File | |
|---|---|
| `lexicon.sqlite` | the words; the only file that must be there |
| `meanings.sqlite` | the pack that the learner chose |
| `meanings-2.sqlite` | a second one, asked only for a word that the first does not have |
| `school.sqlite` | the pack of a school, shown after the others |

- The package looks for the packs once, when it starts. Another choice of packs needs a new start of the guest.
- **What `read` finds never depends on a pack.** The same text gives the same bytes with every pack and with none.
  So a word that only a pack has is not found in a text; it is an item for `links` and `ask`.
- Without a meaning, gender, forms, sound, rules and the questions about them stay, and a fact says that the
  meaning is missing. A pack that is damaged or needs a newer mLearn is named in that fact instead.
- A pack for the words of another package is not used, and that is said too.
- One damaged entry of a pack costs only itself. That is also an entry with two meanings of one name, or with more names than
  `FORMAT.md` allows. What only helps, such as a false friend, a label or a note, is left out alone if it is bad, and so is a meaning
  whose source the pack does not name. The rest is shown, and a fact says that some of it cannot be read. An empty text
  of `texts` is shown in English.
- `links` answers the items in the order they were asked for, and stops before the first one that it cannot answer or that
  no longer fits. `next` names that one. If it is the first, the answer is the reason.
- A meaning from the second pack has its language in the heading: *Meanings (English)*. One of a school has the name
  of its pack there.
- Labels are in the language of the first usable pack, and in English without one.

## What is shown for a word in its sentence

- **The meanings keep the order of the pack.** The sentence decides which word it is (*der See*, *die See*), but not which
  of its meanings. An order made from *sich*, the prepositions and the number was tried and taken out: it won 2 of 150
  sentences. `measure/meaning.py` counts this again for another pack.
- **The form** is what the sentence allows (`src/forms.rs`): article, preposition, subject and the rules found leave out the rest.
  One form is *In this sentence*, several are *Possible in this sentence*. If none fits, nothing is said.
  After a number a noun is plural (*zwei Brötchen*), if it has one there. An infinitive at the end is a request to everybody (*Bitte nicht
  rauchen!*), and a sign without a verb names a thing and a participle (*Betreten verboten!*, *Eintritt verboten!*).
  A name before everything else that could do it is the subject (*Mia hatte Angst*). After it (*Das Bild malte Mia*), or with a verb that has
  a dative and no accusative (*Mia gefällt das Bild*), both forms stay possible.
- **The article** says its form only in the plural. Then a text that the pack marks as plural (`gender`: `pl`) stands first: *les* for *die Karten*.
- ***zu* before an infinitive** shows no meaning, only the name of its rule: *trop* is the *zu* of *zu groß*.
- ***gleich* after *sein*** is the adverb before a place (*Ich bin gleich da*) and the adjective at the end (*Das ist mir gleich*). Before
  anything else (*gleich alt*, *gleich fertig*) only the content tells, and both are named.
- **The time of day** (`src/clock.rs`) is said in figures at each of its words: *halb acht* is 7:30. The rule knows *halb*, *Viertel* and
  *drei viertel*, with *vor*, *nach* and the Swiss *ab*, and *fünf* or *zehn* before or after *halb*. *kein … mehr* is said at both its words.
  A number in digits is no word, so the word after it says it: *16:45* at *Uhr* in *16.45 Uhr*, *15. Juni* at *Juni*.
- **A comparative with an adverb of its own** (*später, früher, lieber, besser*) is that adverb. Before a noun, a name or after *sein* the
  adjective can stand first or alone (*ein später Zug, lieber Paul*). *lauter* is the one exception, by hand. *am liebsten* is *gern*.
- **The plural** is the usual one. One that English Wiktionary marks as colloquial, regional, dated or rare (*Mädchens*) is still found in a
  text, but not taught, unless it is the only one. The names of words are made with all plurals, so a mark never changes a name.
- **A contraction** says what it is made of (*in + das*); *zum* before a date is only *zu + dem*. Without a meaning of its own it shows those of its preposition.
- **An expression without a meaning** has words that have theirs. If it is only a verb with *sich* or a preposition
  (*sich auf etwas freuen*, *nach etwas schmecken*), it shows the meanings of the verb, first those the pack marks as going with *sich*. Any
  other says what it is made of (*an + der + Ecke*) and that its meaning is missing.
- **An expression whose words can also mean what they say** (*ein Auge zudrücken*: a verb and a noun with an article, a preposition or a
  describing word) stands after the words, is *Possible in this sentence*, and `read` does not call it content. Grammar cannot tell the two apart.
- **A separable verb** without a meaning says what it is made of (*mit + gehen*).
- What is borrowed has the word it comes from as its heading, and no link: it is known under the name of that word.

## Names of people and places

*Berlin*, *Lukas* and *Frau Klein* are found as `de:name/<name>/<sort>`; the sort is `person`, `place` or `other`. Such an item says that it is a
name and of what. It has no link and no entry, so nobody is asked about it, it is in no list and it counts for nothing.

Where a name is also a word, the sentence decides (`src/proper.rs`):

- After a title or a first name it is only the name: *Herr Koch*, *Paul Koch*. After *Herr* an office stays beside it: *Herr Richter*.
  With an article before the title, a noun stays beside the name (*die Frau Koch*) or alone, if it is hardly ever a name (*meine Familie Zeit*).
- After an article, an adjective or a number it is only the word: *der Koch*, *5 Mark*. A place that has an article of its own is the exception: *die Elbe*.
- After *in, nach, aus, bei*, after *heißen*, and beside the verb of one person (*Rose hat …*) both are named, the name first.
- Elsewhere the name comes first only if it is the more usual one; otherwise the word stands alone. So a surname that is also a word is
  missed without its title: *Koch sagte*.

Which is more usual comes from the treebank and from the number of translations, never from a list. Lists by hand are only the titles, the
offices and the words for amounts (*Millionen*).

## Names

**A word** is `de:word/<lemma>/<class>[/<mark>]`. The mark is what tells two words of one spelling apart: the gender
of a noun (`de:word/See/noun/der`), `sep` or `insep` of a verb with a prefix (`de:word/umfahren/verb/sep`). If
words are still the same, the plural is added to each of them (`de:word/Bank/noun/die/Bänke`). If that is the same
too, or the class has no such mark, each gets `~` and six signs made from its first definition
(`de:word/Gericht/noun/das/~z7ewum`). This is only for words that a dictionary lists apart because of their
origin, never for two meanings of one word. Rules are `de:rule/<name>`, fixed expressions
`de:expression/<words>`. A word that a pack adds is `pack:<id of the pack>/<word>`.

**A link** about a meaning ends in the name that the pack gives the meaning. The others need no pack:

```text
de:written/Tisch/noun/der/~k7q2mx                      an anchor, the same in every pack
de:written/See/noun/der/org.example.de-fr~lac          a name of this pack alone
de:gender/Tisch%2Fnoun%2Fder                           no meaning; the word is one part of the name
de:asks/warten%2Fverb/auf+acc                          a code and not a text
de:lookalike/en/gift/org.mlearn.de-en/Gift/noun/das    the English word that *Gift* is mistaken for
```

**Older names.** `older/<old name>` leads from an older name of a word to the names of today. `links` answers under both.

- `same_as` holds every older name of a link: each older name of the word with each older name of the meaning. It
  counts fully, for ever, so it is given only where it is certain.
- If a word was divided, its old links are `split_from`, except a meaning whose anchor the entry lists: an anchor is
  one meaning for ever.
- A name that a word or a link has today is never the older name of another, and a name that two links claim is given
  to neither as `same_as`.
- An own word of a pack has an older name only if the pack says it twice, in `was` and under `older/`, and has no such word any more.
- The word that a false friend looks like was once named without the German word and the pack. Two could share that name, so it is
  only `split_from`.
- Older names of a word are found among those of the same lemma (`older/de:word/<lemma>/`). A word whose lemma
  itself changes is still found under its old name, but its links do not name their older ones.

## Texts for the learner

Everything a learner reads, except German itself, has a name. The English text is in `src/texts.rs`; a dictionary
pack gives the same in its language under `texts`. A text that the pack lacks is shown in English. `{}` stands for a
word, a source or the name of a pack and must stay in the text.

| Name | English |
|---|---|
| `ability.asks` | What it asks for |
| `ability.auxiliary` | Auxiliary |
| `ability.gender` | Gender |
| `ability.grammar` | Using the rule |
| `ability.listening` | Listening |
| `ability.meaning` | Meaning |
| `ability.participle` | Participle |
| `ability.past` | Past form |
| `ability.plural` | Plural |
| `ability.present` | Present form |
| `ability.reading` | Reading aloud |
| `ability.speaking` | Speaking |
| `ability.spelling` | Spelling |
| `bridge.false-friend` | Looks like another word |
| `bridge.part-of` | Part of |
| `bridge.same-base` | Same base word |
| `bridge.same-form` | Written the same |
| `bridge.same-sound` | Sounds the same |
| `case.acc` | accusative |
| `case.dat` | dative |
| `case.gen` | genitive |
| `case.nom` | nominative |
| `channel.sound` | Sound |
| `channel.text` | Text |
| `class.abbreviation` | Abbreviation |
| `class.adjective` | Adjective |
| `class.adverb` | Adverb |
| `class.article` | Article |
| `class.conjunction` | Conjunction |
| `class.contraction` | Contraction |
| `class.determiner` | Determiner |
| `class.expression` | Fixed expression |
| `class.interjection` | Interjection |
| `class.name-other` | Name |
| `class.name-person` | Name of a person |
| `class.name-place` | Name of a place |
| `class.noun` | Noun |
| `class.numeral` | Numeral |
| `class.own-word` | Added word |
| `class.particle` | Particle |
| `class.prefix` | Prefix |
| `class.preposition` | Preposition |
| `class.pronoun` | Pronoun |
| `class.rule` | Grammar rule |
| `class.suffix` | Suffix |
| `class.verb` | Verb |
| `end.auxiliary` | Auxiliary |
| `end.form` | Written form |
| `end.gender` | Gender |
| `end.participle` | Participle |
| `end.past` | Past form |
| `end.pattern` | Pattern |
| `end.plural` | Plural |
| `end.present` | Present form |
| `end.sense` | Meaning |
| `end.sound` | Sound |
| `end.use` | What it does |
| `end.word` | Word |
| `fact.entry` | Dictionary entry |
| `fact.false-friend` | Do not confuse with |
| `fact.in-sentence` | In this sentence |
| `fact.made-of` | Made of |
| `fact.meaning` | Meaning |
| `fact.pack` | Dictionary |
| `fact.possible-in-sentence` | Possible in this sentence |
| `fact.used-in` | Used in |
| `fact.variant-of` | Variant of |
| `form.imp` | imperative |
| `form.inf` | infinitive |
| `form.izu` | infinitive with zu |
| `form.pp` | participle |
| `form.ppr` | present participle |
| `group.meanings` | Meanings |
| `group.other` | Other |
| `kind.asks` | What it asks for |
| `kind.auxiliary` | Perfect with sein |
| `kind.gender` | Gender |
| `kind.heard` | Sound and meaning |
| `kind.participle` | Participle |
| `kind.past` | Past form |
| `kind.plural` | Plural |
| `kind.present` | Present form |
| `kind.reading` | Written form and sound |
| `kind.rule` | Using a rule |
| `kind.written` | Written form and meaning |
| `label.archaic` | archaic |
| `label.childish` | childish |
| `label.colloquial` | colloquial |
| `label.dated` | dated |
| `label.derogatory` | derogatory |
| `label.dialectal` | dialectal |
| `label.euphemistic` | euphemistic |
| `label.figurative` | figurative |
| `label.formal` | formal |
| `label.historical` | historical |
| `label.humorous` | humorous |
| `label.idiomatic` | idiomatic |
| `label.impersonal` | impersonal |
| `label.intransitive` | intransitive |
| `label.ironic` | ironic |
| `label.jargon` | jargon |
| `label.literary` | literary |
| `label.nonstandard` | nonstandard |
| `label.obsolete` | obsolete |
| `label.plural-only` | plural only |
| `label.rare` | rare |
| `label.reflexive` | reflexive |
| `label.regional` | regional |
| `label.singular-only` | singular only |
| `label.slang` | slang |
| `label.transitive` | transitive |
| `label.uncountable` | uncountable |
| `label.vulgar` | vulgar |
| `language.de` | German |
| `number.p` | plural |
| `number.s` | singular |
| `person.1p` | 1. person plural |
| `person.1s` | 1. person singular |
| `person.2p` | 2. person plural |
| `person.2s` | 2. person singular |
| `person.3p` | 3. person plural |
| `person.3s` | 3. person singular |
| `reason.ending` | ending {} |
| `reason.like` | like {} |
| `region.AT` | Austria |
| `region.BE` | Belgium |
| `region.CH` | Switzerland |
| `region.DE` | Germany |
| `region.DE-N` | Northern Germany |
| `region.DE-S` | Southern Germany |
| `region.IT` | South Tyrol |
| `region.IT-BZ` | South Tyrol |
| `region.LI` | Liechtenstein |
| `region.LU` | Luxembourg |
| `rule.accusative.does` | whom or what something is done to |
| `rule.accusative.name` | Accusative |
| `rule.accusative.pattern` | den, einen + noun |
| `rule.dative.does` | to or for whom; after mit, von, bei |
| `rule.dative.name` | Dative |
| `rule.dative.pattern` | dem, einem + noun |
| `rule.future.does` | what will happen |
| `rule.future.name` | Future |
| `rule.future.pattern` | werden + infinitive |
| `rule.genitive.does` | whose; of someone or something |
| `rule.genitive.name` | Genitive |
| `rule.genitive.pattern` | des, eines + noun |
| `rule.je-desto.does` | the more …, the more … |
| `rule.je-desto.name` | je … desto |
| `rule.je-desto.pattern` | je + comparative …, desto + comparative |
| `rule.nominative.does` | who or what does something |
| `rule.nominative.name` | Nominative |
| `rule.nominative.pattern` | der, ein + noun |
| `rule.passive.does` | what is done to someone or something |
| `rule.passive.name` | Passive |
| `rule.passive.pattern` | werden + participle |
| `rule.perfect.does` | what has happened |
| `rule.perfect.name` | Perfect |
| `rule.perfect.pattern` | haben / sein + participle |
| `rule.state-passive.does` | how something is after it was done |
| `rule.state-passive.name` | State after an action |
| `rule.state-passive.pattern` | sein + participle |
| `rule.zu-infinitive.does` | to do something |
| `rule.zu-infinitive.name` | zu with infinitive |
| `rule.zu-infinitive.pattern` | zu + infinitive |
| `situation.listen` | Listen |
| `situation.read` | Read |
| `situation.read-aloud` | Read aloud |
| `situation.say-noun-phrase` | Say a noun with its article |
| `situation.say-past` | Say what happened |
| `situation.speak` | Speak |
| `situation.write` | Write |
| `source.all` | Wiktionary (English and German editions, kaikki.org extracts); FrequencyWords by Hermit Dave (OpenSubtitles 2018); UD German GSD; all CC BY-SA 4.0. Rules: mLearn |
| `source.meanings` | Meanings: {} |
| `source.own-card` | Your own card |
| `source.parts` | A part can help; it is not the meaning |
| `source.read` | Read by mLearn |
| `source.rules` | Grammar rules written for mLearn |
| `source.wiktionary` | Wiktionary (English and German editions, kaikki.org extracts), CC BY-SA 4.0 |
| `source.word` | Word: {} |
| `source.worked-out` | Worked out by mLearn |
| `tense.pi` | present |
| `tense.pk` | Konjunktiv I |
| `tense.ti` | past |
| `tense.tk` | Konjunktiv II |
| `value.entry-damaged` | Some of it cannot be read |
| `value.missing` | Not in the dictionaries |
| `value.no-pack` | No dictionary is chosen |
| `value.pack-damaged` | A chosen dictionary cannot be read |
| `value.pack-item-damaged` | The entry in {} cannot be read |
| `value.pack-new` | A chosen dictionary needs a newer version of mLearn |
| `value.pack-other` | A chosen dictionary is made for other words |
| `variant.old` | old |
| `variant.other` | other |
| `variant.spoken` | spoken |
| `variant.swiss` | swiss |

**Codes for `asks`.** What a word asks for, in this order, joined by `+`: `sich`, the preposition as it is written, the
case `acc`, `dat` or `gen`. So `dat`, `auf+acc`, `sich+gen`, `sich+auf+acc`, `zu`. The learner sees *sich auf + accusative*.

## Resource `lexicon.sqlite`

A key-value table as the host wants it. Text is UTF-8. Below, `id` is the name without `de:word/`.

| Key | Value |
|---|---|
| `metadata` | JSON: `schema` = `org.mlearn.german.lexicon`, `schemaVersion` = 1, `package`, `release` (of the names), `itemKeys`, `entries`, `sources` |
| `entry/<id>` | JSON, packed with zlib if that is shorter (packed data starts with `x`) |
| `form/<folded>` | plain text, one line for each analysis, the most usual first |
| `joins/<lemma of a verb>` | plain text, one line for each prefix: `<prefix>\t<id>` |
| `expression/<folded lemma of its rarest word>` | JSON: the fixed expressions with that word |
| `older/<old name of an item>` | JSON: the list of its names of today, two or more if the word was divided |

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

Two kinds of lines are about no word of the text by themselves and stand after the others:

- **A name**, `<name>/name/<sort>`, with weight 0. A name of several words stands under its last one, once for each form: `Schwarze Meer` under
  `form/meer`. Codes: `first` and `family` for a person, `article` for a place with *der* or *die*, `known` for a place that is better known than the
  person of that name. Beside a word of the same spelling: `mostly`, `alone`, `there`, `one` (`beside_a_word` in `prepare/proper.py`), and `starts`
  beside a word in small letters.
- **A first part of a compound**, code `first`, with the number of compounds in the dictionary as its weight: `Strafe/noun/die`, `straf`, `first`, `40`.

**An entry**, fields left out when empty:

```json
{"lemma":"Handschuh","class":"noun","gender":["der"],"genderFrom":"Schuh/noun/der",
 "plural":["Handschuhe"],"pluralFrom":"Schuh/noun/der","ipa":["ˈhantˌʃuː"],
 "parts":[{"text":"Hand","id":"Hand/noun/die"},{"text":"schuh","id":"Schuh/noun/der"}],
 "hasMeaning":true,"anchors":["q3v7ka"],"weight":812}
```

Verbs have `prefix`, `separable`, `base` (id of the verb without prefix), `past`, `participle`, `present`
(only forms that cannot be worked out), `formsFrom` (id whose irregular forms it follows), `auxiliary`
(`haben`, `sein`) and `asks` (`{"case":"dat"}` or `{"preposition":"auf","case":"acc"}`, with
`"reflexive":true` if the verb has *sich* there). Other fields:
`region` (`AT`, `CH`, `DE-S`, ...), `variantOf` (id) with `variant` (`old`, `spoken`, `swiss`, `other`),
`hasMeaning` (English or German Wiktionary gives it a meaning, or it is a word of the closed list), `anchors` (the names of
its numbered meanings), and `splitFrom` (`{"<anchor>":["<older anchor>"]}`) for a meaning that came out of an older one.
`parts` follows German Wiktionary first, which says whether a first part is a verb (*Kühlschrank*: *kühlen*).
A word that has left the sources keeps its entry, with only what its name says, and one line in `form/` with weight 0.
`genderFrom` and `pluralFrom` are an id or an ending such as `-ung`. A `contraction` has `contracts`, the
words it is made of: a list of alternatives, each a list of `{"id":...,"text":...,"codes":...}`. The class `abbreviation` is for *z. B.*
and *ca.*

**A value of `expression/`** is a list of `{"name":...,"words":[{"id":...,"lemma":...,"text":...}]}`, with
`"greeting":true` for a greeting, written without blanks: the reader takes other layouts too, but they cost it more.
They come from the pages of both dictionaries. What German Wiktionary only lists on the page of a word is taken if it has a verb, a noun and no
article: *Pech haben* hardly ever means what it says, but *den Kopf waschen* does at the hairdresser. A false expression is worse than a missing one.

**A compound in no dictionary** (`src/compounds.rs`) is divided where its first part begins a compound of the dictionary, or is a word that can
stand there. A first part of three letters needs five such compounds. Prefixes such as *ein* and *mit* stand in a list by hand, because they are a
closed class: *Einwahl*, *mitsteigern*. Otherwise only a last part of eight letters or more is named, or nothing.

## The list of names

Whoever makes a pack needs two files. The word file `lexicon.sqlite` is not in git: `acquire` and `build` make the same
bytes again from the pinned sources. The list of names is in git. `xz -dc names/words.tsv.xz | grep '^item.Tisch/noun/der'`
shows which German definition each anchor of *Tisch* stands for.

`names/words.tsv.xz` has every item, its anchors and the German definition of each. A long definition is cut at 90 letters
and ends in `~` and a hash of the whole, so that two with the same beginning stay apart; `prepare/names.py`
describes the lines (`xz -dc` shows them). `build` reads it, and writes the next list beside `lexicon.sqlite`. `release`
copies that one here, and only then do its names count as given.

- An anchor is SHA-256 of the definition in small letters without signs, in base32, the first 6 letters. It is worked out
  once. Later the list decides: an anchor stays only if the definition has the same words, but for articles. Any other change
  may be another meaning, so it gets a new anchor, with the old one in `splitFrom` if they are alike. The learner taps once more;
  a wrong *Known* could never be taken back.
- A known word keeps its name, whatever else appears beside it. If a source corrects its gender or its prefix, the old name
  leads on in `older/`. If one word becomes two, the more alike one keeps the name and the old name leads to both.
- A name is never given again, not even after its word has left the sources.
- `names/de-<language>.tsv.xz` does the same for the names of the meanings in each pack (`prepare/pack.py`, `Own`). Every meaning has one,
  also where it has an anchor, so a wrong match can be taken back and the name stays. A build without `names/` would give new ones.

## How the packs are made

`prepare/pack.py` writes them from what `build` leaves in `rows.sqlite` and from the French and Russian Wiktionary.

- **Which meanings.** The translations in German Wiktionary lead. The pages of German words in the other Wiktionary
  explain them and add what is missing. Its own words, turned round, only fill a word that has nothing else. A word without a
  meaning takes that of the usual word only where a dictionary itself leads there (*Kopfschmerzen*, *ran*), and says so: →.
- **What is no translation is no text** (`prepare/glosses.py`): remarks such as *sans traduction*, references behind →, German inside, and
  sentences about the word (*indique un mouvement*). Such a sentence can be a note of a translation. A word that has nothing else has no
  meaning in the pack, because a meaning needs a text. A longer phrase that says the same (*se promener sans but précis*) may stand alone.
- **French verbs and nouns.** *se* and *être* come from the tag of the translation or from the French page of the same word. An
  article comes only from the gender of this very word, and is left out where the sources disagree.
- **An anchor** only where the translation names the number and the definition it repeats agrees with that number. In English
  a meaning of English Wiktionary takes the anchor if exactly one numbered meaning and no other English one has its word.
  Two meanings with the same words are shown as one. It has the anchor of the more usual one. If that has none, it takes the other's only if the
  source gives the word at no second definition: *horse*, the animal, is not the anchor of *horse, vaulting horse*.
- **The first meaning** is chosen by several signs: the order in German Wiktionary, how early the English, French and Russian
  pages name it, into how many languages it is translated, and labels such as old, rare or regional.
- `dictionary-packs/german/<language>-order.tsv` (item, meaning, reason) puts another meaning first. It can only choose among
  what the sources give. `<language>-anchors.tsv` takes an anchor back where a reader saw that the source has the word at the wrong
  definition. `<language>-friends.tsv` adds or removes a false friend, `<language>-texts.json` has the texts.

## Sources

`data-pin.json` names every file with its checksum and licence. The text of HDT may only be passed on for
academic use, so HDT measures the package and nothing in the package is made from it.
