# Licences of the German data

`lexicon.sqlite` is made from the sources below by `python3 -I tools/prepare-german.py build`. Each source is
pinned to one file with its checksum in `data-pin.json`. Because the Wiktionary and subtitle data are
CC BY-SA 4.0, the file is shared under the same licence, CC BY-SA 4.0, with the attributions below. Every
meaning in the file names its source (`"source": "en"`, `"de"` or `"hand"`).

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
- Extracted by Wiktextract, <https://kaikki.org/dewiktionary/rawdata.html>; the same citation applies.
- Used for: gender, plural, inflection tables, form-of pages, pronunciation, the English translations used as
  meanings where English Wiktionary has none, regions, old spellings and etymology parts.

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

## Not used for the file

- UD German HDT (text from heise.de, for academic use only) is only for measuring and is never read by the
  build.

## Written by hand

- The closed classes in `prepare/smallwords.py` (articles, pronouns, determiners, contractions, spoken forms,
  particles) and the few fixed expressions in `prepare/expressions.py` are written for this package; their
  meanings carry `"source": "hand"`. They are released under the same CC BY-SA 4.0 licence.
