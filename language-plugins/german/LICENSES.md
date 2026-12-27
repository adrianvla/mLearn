# Licences of the German data

`lexicon.sqlite`, the word file, is made by `python3 -I tools/prepare-german.py build`, and the dictionary packs
`de-fr.sqlite`, `de-en.sqlite` and `de-ru.sqlite` by `python3 -I tools/prepare-german.py pack`, from the sources below. Each
source is pinned to one file with its checksum in `data-pin.json`. Because the Wiktionary and subtitle data are
CC BY-SA 4.0, all four files and the lists in `names/` are shared under the same licence, CC BY-SA 4.0, with the
attributions below. All were changed: selected, cut, ordered and joined. Every meaning in a pack names its source.

| Source | In the word file | In the packs |
|---|---|---|
| German Wiktionary | yes | all three |
| English Wiktionary | yes | meanings in `de-en`; the order in all three |
| French Wiktionary | no | meanings in `de-fr`; the order in all three |
| Russian Wiktionary | no | meanings in `de-ru`; the order in all three |
| FrequencyWords, UD German GSD | weights | which words are usual enough for a false friend |

## English Wiktionary

- Content: Wiktionary contributors, <https://en.wiktionary.org>, licensed under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) and the GNU Free Documentation License.
- Extracted by Wiktextract, <https://kaikki.org/dictionary/rawdata.html> (dump of 1 October 2026). Kaikki asks
  to cite: Tatu Ylonen, *Wiktextract: Wiktionary as Machine-Readable Structured Data*, Proceedings of the 13th
  Conference on Language Resources and Evaluation (LREC), pp. 1317-1325, Marseille, 2022.
- Used for: English meanings, gender and plural, inflection tables, etymology parts, labels of what a word
  asks for, variants, contractions and fixed expressions.

## German Wiktionary

- Content: Wiktionary contributors, <https://de.wiktionary.org>, licensed under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) and the GNU Free Documentation License.
- Extracted by Wiktextract, <https://kaikki.org/dewiktionary/rawdata.html> (dump of 1 December 2026); the same
  citation applies.
- Used for: gender, plural, inflection tables, form-of pages, pronunciation, regions, old spellings and etymology
  parts; the numbered definitions behind the names of meanings, whose first words are kept in `names/`; and its French,
  English and Russian translations, which lead the packs.

## French Wiktionary

- Content: Wiktionnaire contributors, <https://fr.wiktionary.org>, licensed under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) and the GNU Free Documentation License.
- Extracted by Wiktextract, <https://kaikki.org/frwiktionary/rawdata.html> (dump of 1 December 2026); the same
  citation applies.
- Used for: French meanings from its pages of German words and, turned round, from the German translations of its French
  words; the gender of French nouns; how it explains a false friend.

## Russian Wiktionary

- Content: Викисловарь contributors, <https://ru.wiktionary.org>, licensed under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) and the GNU Free Documentation License.
- Extracted by Wiktextract, <https://kaikki.org/ruwiktionary/rawdata.html> (dump of 2 December 2026); the same
  citation applies.
- Used for: Russian meanings, in the same two ways, and how it explains a false friend.

## FrequencyWords (subtitle counts)

- Hermit Dave, FrequencyWords, <https://github.com/hermitdave/FrequencyWords>, revision 525f9b5, content
  licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- Made from the OpenSubtitles 2018 corpus of OPUS, <https://opus.nlpl.eu/OpenSubtitles2018.php>, from
  <https://www.opensubtitles.org>. P. Lison and J. Tiedemann, *OpenSubtitles2016: Extracting Large Parallel
  Corpora from Movie and TV Subtitles*, LREC 2016.
- Used for: the weight of every form and entry. No subtitle text is in the file, only counts.

## Universal Dependencies German GSD

- UD German GSD, release 2.19, <https://github.com/UniversalDependencies/UD_German-GSD>, revision 81d8c36,
  licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- Used for: dividing the subtitle count of a spelling over its analyses. Only the train part is
  read; the dev and test parts measure the package. No treebank sentence is in the file, only weights.

## Not used for the files

- UD German HDT (text from heise.de, for academic use only) is only for measuring and is never read by the
  build.
- FreeDict German-French and German-Russian and the v2.9 pack `de-fr` are pinned for comparing only. They come from
  Wiktionary too, and no meaning is taken from them.

## Written by hand

- The closed classes in `prepare/smallwords.py` (articles, pronouns, determiners, contractions, spoken forms,
  particles) and the few fixed expressions in `prepare/expressions.py` are written for this package. Their English
  meanings are in `de-en` only where no source has one, with the source `mlearn`.
- The texts, the order and the false friends in `dictionary-packs/german`. They never add a meaning of a German word.
- All of it is released under the same CC BY-SA 4.0 licence.
