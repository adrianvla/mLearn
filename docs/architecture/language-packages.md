# Language packages: SDK conformance

A language package is a WebAssembly module plus declared data that implements every language-specific behaviour (analysis, dictionary entries, graphs, collections, learning tasks, OCR post-processing). Core code has no language branches; it executes whatever capabilities a package declares. This guide states what a third-party or private package must satisfy. Everything below is enforced by `crates/runtime/src/catalog.rs` (`Manifest::validate`) and `crates/language-host` unless marked otherwise.

## Building a package

- Write the package in Rust against `crates/language-sdk` and build for `wasm32-unknown-unknown`. `language-plugins/hello` is the minimal example; `language-plugins/english` and `language-plugins/japanese` are complete analyzers.
- Export the entry points with `mlearn_language_sdk::export_plugin!(handler)` or `export_plugin!(handler, initialize)`. The macro exports `mlearn_abi_version` (ABI `5`), `mlearn_alloc`/`mlearn_dealloc` and the batch entry point. The handler receives `Call { capability, input }` and returns a JSON value or an error. `NoAnswer` is for what a learner can act on: the text is in another language (`OtherLanguage`), or the dictionary in use has no such word (`NoEntry`). The app words both. Any other error is a sentence for the log and is never shown; it must not quote what the learner read or wrote.
- Messages are JSON and at most `MAX_MESSAGE_BYTES` (256 KiB). The guest has no filesystem, network, clock or database access; it reads only its declared data through `read_asset`, `read_resource`, `resource_get` and `resource_keys`.

## Manifest (`plugin.json` plus catalog artifacts)

| Field | Rule |
|---|---|
| `id` | 1–128 chars, ASCII letters, digits, `.`, `_`, `-`; stable across releases (it keys learner data). |
| `displayName` | Optional, 1–256 chars, no control characters. Shown to learners. |
| `writing` | The writing of its texts and of `displayName`, as a language tag of at most 35 bytes in its usual capitals (`ja`, `zh-Hant`). The app draws them in the letter shapes of that writing and saves in which shapes a text was shown. `describe` must name the same one. A package without written texts names none in either place. |
| `letters` | 1–64 sample letters of that writing, no spaces. Required with `writing`, refused without it. Desktop systems count as having a font only if it has all of them, so choose letters that fonts of related languages lack or draw differently. |
| `version` | 1–128 chars. Learners see the part before `-`/`+`; build metadata after it is not shown. |
| `abiVersion` | Must be `9`. |
| `capabilities` | 1–64 ids, each 1–256 chars. |
| `assets` | At most 32 artifacts, each `{path, sha256, byteLength}`; checked on download and on every load. |
| `resources` | At most 8; each names an asset and a kind: `bytes-v1` (random-access bytes) `key-value-sqlite-v1` (read-only key/value index) or `dictionary-pack-v1` (the same index, for a pack as `dictionary-packs/FORMAT.md` describes). |
| `execution` | `fresh` (default: a new 64 MiB instance per batch) or `persistent-v1` (a reused instance with a larger memory budget for large dictionaries). |

Budgets: code ≤ 4 MiB. With `fresh`, each asset ≤ 8 MiB, each SQLite resource ≤ 32 MiB and all assets ≤ 40 MiB. With `persistent-v1`, each resource ≤ 128 MiB and all assets ≤ 256 MiB; dictionary packs are counted apart, each ≤ 64 MiB and all ≤ 136 MiB. Guest execution is fuel- and memory-bounded and cancellable; exceeding a bound fails that call, not the application.

## Calls

A package answers eight calls. The types are in `crates/core/src/package.rs`, helpers for package authors in `crates/language-sdk/src/links.rs`, and what the app keeps of an answer is in [learner-history.md](learner-history.md). The app checks every reply and refuses one that breaks a rule.

| Call | Question | Answer |
|---|---|---|
| `describe` | What is this language made of? | Its channels (text, sound, ...), kinds of link with their ends, abilities, situations, level scales and lists. The first ability colours content |
| `links` | What can be known about these items, what is near this one, or what is on the next page of the list? | Items with their links. Each end says what it means in this release |
| `read` | What is in this content? | Each thing found, with its places. Several places are scattered, a place with no length is invisible. If the package is unsure, all candidates, the likeliest first |
| `ask` | How can these links be tested? | Questions with their cue, answer and kind of response, and what each question and each help gives away. Links it cannot test are listed |
| `check` | Was this answer right? | A result for each part |
| `sample` | What could these values be? They come from one field of somebody else's notes | How many can be read as words, as sounds and as running text in this language, and how many of them hardly any other language would write like that |
| `match` | Which item is each of these notes about? | The one item if that is certain, the meanings that fit, and whether the form, the sound and the meaning are known. If it is not certain, no item |
| `typed` | Which words could somebody have meant by this text? | Every item the whole text is a form of, or at most three it may be a slip of. Never both |

`language-plugins/tide` is a small invented language without writing that answers the first five. A package without `sample` and `match` works, but notes from another program are not recognised as its language. Without `typed`, what a learner types about a mix-up is kept as it is. Packages for text recognition also declare the `image.ocr.*.v1` calls (profile, geometry, recognition, post-processing).

What a package has to keep to:
- **A name never changes its meaning and is never used again.** The learner's history is stored under the names of links. They must not depend on array order, labels or the build. If exactly the same thing gets a new name, the new link lists the old one, and its history counts fully.
- **One link is one ability.** Reading a word, hearing it, its melody and writing it are separate links, and so is each spelling and each meaning.
- **A list entry names its main links without explaining them.** It leaves `links` empty, except for a link with an older name, which the app has to learn. The full entry explains all of them.
- **A list says what cannot be asked.** `listed.unasked` names the abilities that `ask` would leave out, for example when a word stands in its own meaning. Word Sync, assessments and practice from a list pass over them. The helper `unasked` uses the same rule as `ask`.
- **A package says what is no word to study.** `notStudied` on an item, such as a particle or an ending. The app then leaves it out of every list, count, goal, draw and bulk capture. It stays in the text, opens in the Inspector, and what was met is saved.
- **How often an item is met has one unit.** `perMillion` is times per million words of running text. A package that only has ranks or classes turns them into this unit and says how in its source. Without data the field is missing; a package never guesses.
- **A question explains its links.** `links` gives each link it asks about in the words of the package, also when the card shows the learner's own. The app keeps them with the answer and never erases them, so for the learner's own card they hold only its name (`without_text`).
- **An option says what it stands for.** `standsFor` names the link of each option of a question, and `links` explains it. The app saves it with the answer, because a wrong option shows what the learner takes for each other. An option that belongs to no link, such as a sentence that is only wrong, is left out. The screen never gets these links: they would tell which option is right.
- **A word may be gone in the next release.** A saved card about it is then asked as the learner's own.
- **A form is not another word.** A card saved as an inflected form is asked about the word it belongs to and keeps showing its own form.
- **A text says whether it is in the language.** `Shown.writing` names the writing of a cue, an option or the end of a link. In the Rust SDK, `written` builds such a text and `shown` builds one that claims nothing, such as a meaning in English. A text of the language built with `shown` still looks right on most screens, but the history does not know in which shapes it was shown. Nothing warns about this.
- **A channel says what a voice can do with it.** `heard` is `written` for the usual writing, `reading` for how something sounds in a writing that a voice can read aloud, such as kana, `notation` for signs that are only for the eye, such as IPA, and `sound` for the sound itself, when the package has nothing written for it. Choose `sound` if somebody who hears a film in this language hears what stands on the channel, as in English, whose dictionary has no pronunciations. A film that is played with its sound on gives away the ends on a `reading`, `notation` or `sound` channel. A voice is given the reading, and without one the usual writing. On a channel without `heard` nothing is about sound, so a package that names it nowhere, such as Tide, is offered no voice. A reading above a word, such as furigana, gives away the ends of its links that stand on a `reading` or `notation` channel, and the history keeps that.
- **`typed` never chooses in silence.** If a text fits two words, both are in `exact`; the app takes a word only if it is alone there, and one press undoes that. A word nobody would think of can be left out: the German package drops one that is met fifty times less than the likeliest, so that *haus* is *Haus* and not also *der Hau*. What only stands for another spelling (*Strasse*, *schoen*, *Tur*, ラーメン in the other kana) is always `close`. `slips` in the Rust SDK finds what is one sign away, except in the first sign. If a search has to end before it found anything, the call fails: that is not the same as nothing being close.
- Names, level scales, readings and labels come from the package, so the app itself uses neutral names, for example "level marks".
- Unknown namespaced fields are preserved through storage and export but carry no authority.
- A package that cannot provide something returns an error for that call. It never invents a result.

## Licensing and attribution

Every dictionary or corpus a package ships must have its licence file beside the package source (`language-plugins/english/WordNet-LICENSE.txt`, `language-plugins/japanese/JMdict-LICENSE.md`), and pinned data sources are recorded (`data-pin.json`, `archive-pin.json`, `enrichment-pin.json`). Every item must include an `attribution` string, which the Inspector shows. The runtime does not check licence content; the publisher signing the catalog is responsible for it.

## Distribution

**Desktop** downloads packages from an authenticated catalog and never embeds executable language modules. The catalog is an Ed25519-signed envelope `{payload, signature}` whose payload lists manifests and carries `expiresAt`. The desktop trusts exactly one catalog, fixed at build time by `MLEARN_CATALOG_TRUST` (`{"url": …, "publicKey": …}`). `tools/prepare-plugins.mjs` builds the first-party packages and signs a local development catalog with the development key in `.mlearn/dev-publisher.pem`; that catalog expires after two days. Production publishers sign with their own key. Learners cannot yet add institutional or private catalogs: that needs a decision on trust and privacy (FEATURES OPS-07, logged as open).

**Mobile** (iOS and Android) bundles executable packages into the app build (`BundledPackage`) and downloads only language data, never replacement code. Adding a package to a mobile release means adding it to the bundle at build time.

## Checking a package

- `cargo test -p mlearn-runtime --test catalog` exercises installation, replay, update, removal and refusal of invalid manifests against a real signed catalog.
- `npm run build:plugin` builds and signs the first-party packages; `npm run check:contracts` confirms the shared protocol types.
