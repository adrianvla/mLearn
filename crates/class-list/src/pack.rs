//! What words mean, from a dictionary pack (`dictionary-packs/FORMAT.md`).
use crate::{
    Result,
    text::{bare, brackets, fold, has_letters, kin, near, without_number},
};
use flate2::read::ZlibDecoder;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::{
    collections::{BTreeSet, HashMap},
    io::Read,
    path::Path,
};

pub const SCHEMA: &str = "org.mlearn.dictionary-pack";
pub const SCHEMA_VERSION: u32 = 2;
const MAX_VALUE: u64 = 16 * 1024;
/// So many items may share one meaning before the rest is left out.
const MAX_ALIKE: usize = 200;

/// How teachers write meanings in one language, given by the caller as data.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Notation {
    /// Letters that are written in two ways: `["œ", "oe"]`.
    #[serde(default)]
    pub same: Vec<(String, String)>,
    /// After this article a word may have one of these endings more than in the dictionary.
    #[serde(default)]
    pub many: Option<Many>,
    /// What stands at the end of a meaning for somebody or something: `qn`.
    #[serde(default)]
    pub placeholders: Vec<String>,
    /// Abbreviations that teachers write beside a word and that say nothing against it: `Pl`,
    /// without the full stop.
    #[serde(default)]
    pub marks: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Many {
    pub article: String,
    pub endings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Words {
    pub package: String,
    pub release: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    schema: String,
    schema_version: u32,
    id: String,
    version: String,
    language: String,
    meaning_language: String,
    meaning_language_name: String,
    #[serde(default)]
    leading_words: Vec<String>,
    words: Words,
}

#[derive(Deserialize)]
struct Record {
    meanings: Vec<RawMeaning>,
}
#[derive(Deserialize)]
struct RawMeaning {
    anchor: Option<String>,
    name: Option<String>,
    texts: Vec<RawText>,
}
#[derive(Deserialize)]
struct RawText {
    text: String,
    article: Option<String>,
}

#[derive(Debug)]
struct Text {
    article: Option<String>,
    keys: Vec<String>,
}

#[derive(Debug)]
pub struct Meaning {
    /// How the name of a link about it ends, without the `~`. The anchor if it has one, because every
    /// pack that means the same says so.
    pub name: String,
    pub shown: String,
    texts: Vec<Text>,
}

/// What stands beside a word in the list: each meaning of the cell, and the cell as a whole.
#[derive(Debug, Default)]
pub struct Wanted(Vec<Part>);

#[derive(Debug)]
struct Part {
    /// As it was written.
    text: String,
    article: Option<String>,
    keys: Vec<String>,
    /// Without the endings of [`Many`].
    single: Vec<String>,
}

impl Wanted {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The places of its parts: the cell as a whole, then each meaning in it.
    pub fn parts(&self) -> std::ops::Range<usize> {
        0..self.0.len()
    }
    pub fn has_article(&self) -> bool {
        self.0.iter().any(|part| part.article.is_some())
    }
    pub fn text(&self, part: usize) -> &str {
        &self.0[part].text
    }
}

/// How well the meanings of an item fit the cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Fit {
    Not,
    /// One of the two texts is a part of the other.
    Part(usize),
    /// Written nearly the same.
    Near(usize),
    /// `article`: with the same article, or both without one. `missing`: the parts of the cell
    /// that the pack does not give the item.
    Yes {
        meanings: Vec<usize>,
        article: bool,
        missing: Vec<usize>,
    },
}

/// A word of a phrase, beside the meaning of the phrase.
#[derive(Clone, Debug, PartialEq)]
pub struct Spoken {
    pub text: String,
    pub items: Vec<String>,
    /// It is written as a dictionary has it, so its meaning would be too.
    pub is_title: bool,
}

#[derive(Debug)]
pub struct Pack {
    pub id: String,
    pub version: String,
    pub language: String,
    pub meaning_language: String,
    pub meaning_language_name: String,
    /// Words that lead a meaning in this language and say nothing. Empty: nobody has listed them.
    pub leading_words: Vec<String>,
    pub words: Words,
    notation: Notation,
    /// Every article that the pack itself uses, the longest first.
    articles: Vec<String>,
    items: HashMap<String, Vec<Meaning>>,
    by_text: HashMap<String, BTreeSet<String>>,
}

impl Pack {
    pub fn open(path: &Path, notation: Notation) -> Result<Self> {
        let cannot = |_| format!("{} is not a dictionary pack.", path.display());
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(path, flags).map_err(cannot)?;
        let select =
            "SELECT key, value FROM resource_entries WHERE key='metadata' OR key LIKE 'item/%'";
        let mut query = db.prepare(select).map_err(cannot)?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        let entries = rows
            .and_then(Iterator::collect::<rusqlite::Result<Vec<(String, Vec<u8>)>>>)
            .map_err(cannot)?;
        Self::new(entries, notation)
    }

    pub fn new(entries: Vec<(String, Vec<u8>)>, notation: Notation) -> Result<Self> {
        let metadata = entries.iter().find(|(key, _)| key == "metadata");
        let metadata = metadata.and_then(|(_, value)| serde_json::from_slice(value).ok());
        let metadata: Metadata = metadata.ok_or("The dictionary pack does not say what it is.")?;
        if metadata.schema != SCHEMA {
            return Err("The file is not a dictionary pack.".into());
        }
        match metadata.schema_version.cmp(&SCHEMA_VERSION) {
            std::cmp::Ordering::Equal => {}
            std::cmp::Ordering::Greater => {
                return Err("The dictionary pack needs a newer version of this program.".into());
            }
            std::cmp::Ordering::Less => {
                return Err("The dictionary pack has an older format. Build it again.".into());
            }
        }
        // A damaged entry costs only itself.
        let records: Vec<(String, Record)> = entries
            .iter()
            .filter_map(|(key, value)| {
                let record = serde_json::from_slice(&unpacked(value)?).ok()?;
                Some((key.strip_prefix("item/")?.to_owned(), record))
            })
            .collect();
        let texts = records
            .iter()
            .flat_map(|(_, r)| &r.meanings)
            .flat_map(|m| &m.texts);
        let articles: BTreeSet<String> = texts
            .filter_map(|text| text.article.as_deref().map(fold))
            .collect();
        let mut articles: Vec<String> = articles.into_iter().collect();
        articles.sort_by_key(|article| std::cmp::Reverse(article.len()));
        let mut pack = Self {
            id: metadata.id,
            version: metadata.version,
            language: metadata.language,
            meaning_language: metadata.meaning_language,
            meaning_language_name: metadata.meaning_language_name,
            leading_words: metadata.leading_words,
            words: metadata.words,
            notation,
            articles,
            items: HashMap::new(),
            by_text: HashMap::new(),
        };
        for (item, record) in records {
            let meanings = record.meanings.into_iter();
            let meanings: Vec<Meaning> = meanings.filter_map(|one| pack.meaning(one)).collect();
            for key in meanings.iter().flat_map(|m| &m.texts).flat_map(|t| &t.keys) {
                pack.by_text
                    .entry(key.clone())
                    .or_default()
                    .insert(item.clone());
            }
            pack.items.insert(item, meanings);
        }
        Ok(pack)
    }

    fn meaning(&self, raw: RawMeaning) -> Option<Meaning> {
        let name = match (raw.anchor, raw.name) {
            (Some(anchor), _) => anchor,
            (None, name) => format!("{}~{}", self.id, name?),
        };
        let shown = raw.texts.iter().map(|text| match &text.article {
            Some(article) if article.ends_with(['\'', '’']) => format!("{article}{}", text.text),
            Some(article) => format!("{article} {}", text.text),
            None => text.text.clone(),
        });
        let shown: Vec<_> = shown.take(3).collect();
        let texts = raw.texts.iter().map(|text| Text {
            article: text.article.as_deref().map(fold),
            keys: self.keys(&text.text).1,
        });
        Some(Meaning {
            name,
            shown: shown.join(", "),
            texts: texts.collect(),
        })
    }

    /// The article in front, and the text without it: once without what stands in brackets,
    /// once with it.
    fn keys(&self, text: &str) -> (Option<String>, Vec<String>) {
        let (outside, _) = brackets(text);
        let mut article = None;
        let mut keys = Vec::new();
        for form in [outside, text.replace(['(', ')', '[', ']'], " ")] {
            let mut folded = fold(&form);
            for (one, other) in &self.notation.same {
                folded = folded.replace(one.as_str(), other);
            }
            let folded = bare(&folded);
            let split = self.articles.iter().find_map(|one| {
                let rest = folded.strip_prefix(one.as_str())?;
                let rest = if one.ends_with('\'') {
                    rest
                } else {
                    rest.strip_prefix(' ')?
                };
                Some((one, rest))
            });
            let key = split.map_or(folded, |(_, rest)| rest).to_owned();
            article = article.or(split.map(|(one, _)| one.clone()));
            let shorter = self.notation.placeholders.iter();
            let shorter = shorter.filter_map(|one| key.strip_suffix(one)?.strip_suffix(' '));
            let all: Vec<_> = shorter.map(str::to_owned).collect();
            for key in std::iter::once(key).chain(all) {
                if has_letters(&key) && !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        (article, keys)
    }

    pub fn wanted(&self, cell: &str) -> Wanted {
        if !has_letters(&brackets(cell).0) {
            return Wanted::default();
        }
        let mut parts = Vec::<Part>::new();
        for text in std::iter::once(without_number(cell)).chain(split(cell)) {
            let (article, keys) = self.keys(text);
            if keys.is_empty() || parts.iter().any(|part| part.keys == keys) {
                continue;
            }
            let many = self.notation.many.as_ref();
            let many = many.filter(|many| article.as_ref() == Some(&many.article));
            let single = many.map(|many| keys.iter().map(|key| many.without(key)).collect());
            parts.push(Part {
                text: text.to_owned(),
                article,
                keys,
                single: single.unwrap_or_default(),
            });
        }
        Wanted(parts)
    }

    pub fn meanings(&self, item: &str) -> &[Meaning] {
        self.items.get(item).map_or(&[], Vec::as_slice)
    }

    pub fn fit(&self, item: &str, wanted: &Wanted) -> Fit {
        let meanings = self.meanings(item);
        let texts = || {
            let all = meanings.iter().enumerate();
            all.flat_map(|(at, meaning)| meaning.texts.iter().map(move |text| (at, text)))
        };
        let (mut found, mut same_article) = (Vec::new(), false);
        // The first part is the cell as a whole. If that fits, its pieces do not matter.
        let (mut whole, mut missing) = (false, Vec::new());
        for (place, part) in wanted.0.iter().enumerate() {
            let fits = |keys: &[String]| {
                let holds = |text: &Text| text.keys.iter().any(|key| keys.contains(key));
                texts().find(|(_, text)| holds(text))
            };
            if let Some((at, text)) = fits(&part.keys).or_else(|| fits(&part.single)) {
                same_article |= text.article == part.article;
                whole |= place == 0;
                if !found.contains(&at) {
                    found.push(at);
                }
            } else if place > 0 {
                missing.push(place);
            }
        }
        if !found.is_empty() {
            found.sort_unstable();
            if whole {
                missing.clear();
            }
            return Fit::Yes {
                meanings: found,
                article: same_article,
                missing,
            };
        }
        let some = |test: fn(&str, &str) -> bool| {
            texts().find_map(|(at, text)| {
                let mut wanted = wanted.0.iter().flat_map(|part| &part.keys);
                let hit = wanted.any(|one| text.keys.iter().any(|key| test(one, key)));
                hit.then_some(at)
            })
        };
        if let Some(at) = some(near) {
            Fit::Near(at)
        } else if let Some(at) = some(part_of) {
            Fit::Part(at)
        } else {
            Fit::Not
        }
    }

    /// Every item that has one of these meanings.
    pub fn items_with(&self, wanted: &Wanted) -> Vec<String> {
        let items: BTreeSet<_> = wanted
            .0
            .iter()
            .flat_map(|part| self.holders(part))
            .collect();
        items.into_iter().take(MAX_ALIKE).cloned().collect()
    }

    fn holders<'s>(&'s self, part: &'s Part) -> impl Iterator<Item = &'s String> {
        let keys = part.keys.iter().chain(&part.single);
        keys.filter_map(|key| self.by_text.get(key)).flatten()
    }

    /// Whether the pack has this part of the cell, but not at this item.
    pub fn is_only_at_others(&self, item: &str, wanted: &Wanted, part: usize) -> bool {
        let mut holders = self.holders(&wanted.0[part]).peekable();
        holders.peek().is_some() && !holders.any(|other| other == item)
    }

    /// The same, and no word that has it shares a meaning with the item.
    pub fn is_elsewhere(&self, item: &str, wanted: &Wanted, part: usize) -> bool {
        self.is_only_at_others(item, wanted, part)
            && !self
                .holders(&wanted.0[part])
                .any(|other| self.share_a_text(item, other))
    }

    /// Whether this part of the cell is written nearly like a meaning of the item.
    pub fn is_slip(&self, item: &str, wanted: &Wanted, part: usize) -> bool {
        let mut texts = self.meanings(item).iter().flat_map(|m| &m.texts);
        texts.any(|text| {
            let mut keys = wanted.0[part].keys.iter();
            keys.any(|one| text.keys.iter().any(|key| near(one, key)))
        })
    }

    /// Whether a word of the list is only an abbreviation about the word beside it.
    pub fn is_mark(&self, text: &str) -> bool {
        let text = fold(text);
        let text = text.trim_end_matches('.');
        self.notation.marks.iter().any(|mark| fold(mark) == text)
    }

    fn names_article(&self, word: &str) -> bool {
        let mut articles = self.articles.iter();
        articles.any(|one| one.trim_end_matches('\'') == word)
    }

    /// Whether the usual meaning of the first of these items is only an article.
    pub fn is_article(&self, items: &[String]) -> bool {
        let first = items.first().and_then(|item| self.meanings(item).first());
        let key = first.and_then(|meaning| meaning.texts.first()?.keys.first());
        key.is_some_and(|key| self.names_article(key))
    }

    /// Whether the meanings of its words speak for the meaning of a phrase that has no item.
    /// One word may be left without its meaning if something in the meaning is left for it, as
    /// with a verb in another form. A word in its usual form could have been compared.
    pub fn supports(&self, phrase: &[Spoken], meaning: &str) -> bool {
        let mut meaning = fold(meaning);
        for (one, other) in &self.notation.same {
            meaning = meaning.replace(one.as_str(), other);
        }
        let words = |text: &str| -> Vec<String> {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty() && !self.names_article(word))
                .map(str::to_owned)
                .collect()
        };
        let said = words(&meaning);
        let mut explained = BTreeSet::new();
        let (mut supported, mut unknown, mut left) = (0, 0, Vec::new());
        for word in phrase {
            let texts = || {
                let items = word.items.iter();
                items.flat_map(|item| self.meanings(item).iter().flat_map(|m| &m.texts))
            };
            let first = texts().next().and_then(|text| text.keys.first());
            if self.is_article(&word.items) {
                continue;
            }
            let same = fold(&word.text);
            let places = |parts: &[String]| -> Option<Vec<usize>> {
                let place = |part: &String| said.iter().position(|one| kin(one, part));
                parts.iter().map(place).collect()
            };
            let keys = texts().flat_map(|text| &text.keys).map(|key| words(key));
            let found: Vec<usize> = keys
                .chain([vec![same]])
                .filter(|parts| !parts.is_empty())
                .filter_map(|parts| places(&parts))
                .flatten()
                .collect();
            if !found.is_empty() {
                supported += 1;
                explained.extend(found);
            } else if first.is_none() {
                unknown += 1;
            } else {
                left.push(word);
            }
        }
        let room = explained.len() < said.len();
        supported > 0
            && left.len() <= 1
            && unknown <= 1
            && (room || left.is_empty() && unknown == 0)
            && !left.iter().any(|word| word.is_title)
    }

    /// Whether two items have a meaning that is written the same.
    pub fn share_a_text(&self, one: &str, other: &str) -> bool {
        let keys = |item| {
            let texts = self.meanings(item).iter().flat_map(|m| &m.texts);
            texts.flat_map(|text| &text.keys)
        };
        keys(one).any(|key| keys(other).any(|same| same == key))
    }

    /// Whether some word of the pack means the language of the meanings, as the heading of a
    /// column does.
    pub fn names_its_language(&self, item: &str) -> bool {
        let (_, name) = self.keys(&self.meaning_language_name);
        let mut texts = self
            .meanings(item)
            .iter()
            .flat_map(|meaning| &meaning.texts);
        texts.any(|text| text.keys.iter().any(|key| name.contains(key)))
    }

    /// The article and the rest as the teacher wrote them.
    pub fn with_article(&self, text: &str) -> (Option<String>, String) {
        // Folding changes how long a text is, so the article ends where the folded texts are equal.
        let ends = || {
            text.char_indices()
                .map(|(at, letter)| at + letter.len_utf8())
        };
        for article in &self.articles {
            let Some(end) = ends().find(|end| fold(&text[..*end]) == *article) else {
                continue;
            };
            let (start, rest) = text.split_at(end);
            if article.ends_with('\'') || rest.starts_with(' ') {
                return (Some(start.to_owned()), rest.trim().to_owned());
            }
        }
        (None, text.to_owned())
    }
}

impl Many {
    fn without(&self, text: &str) -> String {
        let words = text.split(' ').map(|word| {
            let mut endings = self.endings.iter();
            let shorter = endings.find_map(|ending| word.strip_suffix(ending.as_str()));
            shorter
                .filter(|rest| rest.chars().count() >= 3)
                .unwrap_or(word)
        });
        words.collect::<Vec<_>>().join(" ")
    }
}

/// The meanings in one cell, divided by signs or by numbers, but not inside brackets.
pub fn split(cell: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth) = (Vec::new(), 0, 0);
    for (at, c) in cell.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' | ';' | '/' if depth == 0 => {
                parts.push(&cell[start..at]);
                start = at + 1;
            }
            '0'..='9'
                if depth == 0
                    && cell[..at].ends_with(' ')
                    && without_number(&cell[at..]) != cell[at..].trim() =>
            {
                parts.push(&cell[start..at]);
                start = at;
            }
            _ => {}
        }
    }
    parts.push(&cell[start..]);
    parts
        .into_iter()
        .map(without_number)
        .filter(|part| has_letters(part))
        .collect()
}

/// Whole words of one text stand in the other.
fn part_of(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short.chars().count() >= 4
        && short != long
        && format!(" {long} ").contains(&format!(" {short} "))
}

fn unpacked(value: &[u8]) -> Option<Vec<u8>> {
    if value.first() != Some(&b'x') {
        return Some(value.to_vec());
    }
    let mut plain = Vec::new();
    let read = ZlibDecoder::new(value)
        .take(MAX_VALUE + 1)
        .read_to_end(&mut plain);
    (read.is_ok() && plain.len() as u64 <= MAX_VALUE).then_some(plain)
}
