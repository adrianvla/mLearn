//! The file that comes out. It only points at words: it says nothing about the language and
//! nothing about what a learner knows.
use crate::{
    Result,
    layout::Laid,
    matching::{Candidate, Matcher, Reason, State, Verdict},
    text::fold,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "org.mlearn.class-list";
pub const SCHEMA_VERSION: u32 = 1;

macro_rules! record {
    ($(#[$doc:meta])* $name:ident { $($(#[$attr:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name { $($(#[$attr])* pub $field: $ty),* }
    };
}

record!(
    /// A file whose names are used.
    Origin { id: String, version: String }
);
record!(Source {
    /// The name of the file, without its folder.
    file: String,
    sha256: String,
    /// The line of each entry. It stands apart, because a new line moves all lines after it.
    lines: BTreeMap<String, usize>,
});
record!(
    /// What the teacher chose. It holds as long as the line stays as it is.
    Decision {
        /// Missing: a word of the school's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meaning: Option<String>,
        /// How many equal lines the list had. If that changes, nobody knows which one was meant.
        equal_lines: usize,
    }
);
record!(Entry {
    /// Made from what the line says, so it stays when other lines change.
    id: String,
    word: String,
    /// The word without an article, forms and remarks.
    title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    meaning: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    forms: Vec<String>,
    state: State,
    reason: Reason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    item: Option<String>,
    /// How the names of the links about its meaning end, after the `~`. None: the meaning is
    /// the one of the list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    meanings: Vec<String>,
    /// The name in the layer of the school, for what the package does not have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own: Option<String>,
    /// For each word of a phrase the items it can be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    words: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    candidates: Vec<Candidate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decision: Option<Decision>,
});
record!(Chapter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    entries: Vec<Entry>,
});
record!(Curriculum {
    schema: String,
    schema_version: u32,
    language: String,
    package: Origin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pack: Option<Origin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    school: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    source: Source,
    assumed: Vec<String>,
    chapters: Vec<Chapter>,
});

/// Everything about the result that is not in the lines.
pub struct Frame {
    pub language: String,
    pub package: Origin,
    pub pack: Option<Origin>,
    pub school: Option<String>,
    pub file: String,
    pub sha256: String,
}

impl Curriculum {
    pub fn build(
        frame: Frame,
        laid: Laid,
        matcher: &Matcher,
        previous: Option<&Self>,
    ) -> Result<Self> {
        let mut entries = Vec::new();
        let mut lines = BTreeMap::new();
        let mut seen = BTreeMap::<String, usize>::new();
        let mut chapters = Vec::new();
        for chapter in laid.chapters {
            for placed in &chapter.lines {
                let mut verdict = matcher.verdict(&placed.text)?;
                // With no pair of columns that fits, the first line may be their names.
                if placed.first
                    && verdict.state != State::Unsure
                    && verdict.reason == Reason::OnlyWord
                {
                    let candidates = verdict.item.take().map(|item| Candidate {
                        item,
                        meaning: None,
                        shown: placed.text.word.clone(),
                    });
                    let title = std::mem::take(&mut verdict.title);
                    verdict = Verdict::unsure(Reason::PerhapsHeading);
                    verdict.title = title;
                    verdict.candidates = candidates.into_iter().collect();
                }
                let text = &placed.text;
                let base =
                    id(&[&[text.word.clone(), text.meaning.clone()], &text.forms[..]].concat());
                let turn = seen.entry(base.clone()).or_insert(0);
                *turn += 1;
                let id = if *turn == 1 {
                    base
                } else {
                    format!("{base}-{turn}")
                };
                lines.insert(id.clone(), placed.line);
                let mut entry = Entry {
                    id,
                    word: text.word.clone(),
                    title: verdict.title,
                    meaning: text.meaning.clone(),
                    forms: text
                        .forms
                        .iter()
                        .filter(|form| !form.is_empty())
                        .cloned()
                        .collect(),
                    state: verdict.state,
                    reason: verdict.reason,
                    item: verdict.item,
                    meanings: verdict.meanings,
                    own: None,
                    words: verdict.words,
                    candidates: verdict.candidates,
                    decision: None,
                };
                entry.own = own(&entry, frame.school.as_deref());
                entries.push(entry);
            }
            chapters.push((chapter.title, chapter.date, chapter.lines.len()));
        }
        if matcher.pack.is_none() {
            twice(&mut entries);
        }
        if let Some(previous) = previous {
            let decided = previous
                .entries()
                .filter_map(|e| Some((&e.id, e.decision.as_ref()?)));
            let decided: BTreeMap<_, _> = decided.collect();
            for entry in &mut entries {
                if let Some(decision) = decided.get(&entry.id)
                    && seen.get(base(&entry.id)) == Some(&decision.equal_lines)
                {
                    let gone = match &decision.item {
                        Some(item) => matcher.asked.words(std::slice::from_ref(item))?.is_empty(),
                        None => false,
                    };
                    if gone {
                        entry.state = State::Unsure;
                        entry.reason = Reason::ChoiceGone;
                        (entry.item, entry.meanings, entry.own) = (None, Vec::new(), None);
                    } else {
                        entry.apply((*decision).clone(), frame.school.as_deref());
                    }
                }
            }
        }
        let mut entries = entries.into_iter();
        let chapters = chapters.into_iter().map(|(title, date, count)| Chapter {
            title,
            date,
            entries: entries.by_ref().take(count).collect(),
        });
        Ok(Self {
            schema: SCHEMA.into(),
            schema_version: SCHEMA_VERSION,
            language: frame.language,
            package: frame.package,
            pack: frame.pack,
            school: frame.school,
            title: laid.title,
            chapters: chapters.collect(),
            source: Source {
                file: frame.file,
                sha256: frame.sha256,
                lines,
            },
            assumed: laid.assumed,
        })
    }

    pub fn parse(text: &str) -> Result<Self> {
        let file: Self =
            serde_json::from_str(text).map_err(|_| "This is not a curriculum of this program.")?;
        if file.schema != SCHEMA || file.schema_version != SCHEMA_VERSION {
            return Err("This curriculum needs another version of this program.".into());
        }
        Ok(file)
    }

    pub fn json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("plain data");
        text.push('\n');
        text
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.chapters.iter().flat_map(|chapter| &chapter.entries)
    }

    /// Keeps what the teacher says about a line. `choice` is an item with one of its meanings,
    /// or `None` for a word of the school's own.
    pub fn decide(&mut self, id: &str, choice: Option<(String, Option<String>)>) -> Result<()> {
        let equal_lines = self
            .entries()
            .filter(|entry| base(&entry.id) == base(id))
            .count();
        let school = self.school.clone();
        if choice.is_none() && school.is_none() {
            return Err("An own word needs a school. Read the list again with --school.".into());
        }
        let mut entries = self
            .chapters
            .iter_mut()
            .flat_map(|chapter| &mut chapter.entries);
        let entry = entries.find(|entry| entry.id == id);
        let entry = entry.ok_or_else(|| format!("The curriculum has no entry {id}."))?;
        let (item, meaning) = choice.map_or((None, None), |(item, meaning)| (Some(item), meaning));
        entry.apply(
            Decision {
                item,
                meaning,
                equal_lines,
            },
            school.as_deref(),
        );
        Ok(())
    }
}

impl Entry {
    fn apply(&mut self, decision: Decision, school: Option<&str>) {
        self.state = if decision.item.is_some() {
            State::Certain
        } else {
            State::NotFound
        };
        self.reason = Reason::Teacher;
        self.item = decision.item.clone();
        self.meanings = decision.meaning.iter().cloned().collect();
        self.decision = Some(decision);
        self.own = own(self, school);
    }

    /// Whether its meaning is only in the list.
    pub fn has_own_meaning(&self) -> bool {
        self.state != State::Unsure && self.meanings.is_empty() && !self.meaning.is_empty()
    }
}

/// Lines with the same word and another meaning, which only a pack could tell apart.
fn twice(entries: &mut [Entry]) {
    let mut meanings = BTreeMap::<String, Vec<String>>::new();
    for entry in entries.iter() {
        let all = meanings.entry(fold(&entry.title)).or_default();
        let meaning = fold(&entry.meaning);
        if !all.contains(&meaning) {
            all.push(meaning);
        }
    }
    for entry in entries
        .iter_mut()
        .filter(|entry| entry.state == State::Certain)
    {
        if meanings[&fold(&entry.title)].len() > 1 && entry.item.is_some() {
            let item = entry.item.take().expect("an item");
            entry.state = State::Unsure;
            entry.reason = Reason::SameWordTwice;
            entry.candidates = vec![Candidate {
                item,
                meaning: None,
                shown: entry.word.clone(),
            }];
        }
    }
}

/// `pack:<school>/<word>`: a package never gives a name that begins like this.
fn own(entry: &Entry, school: Option<&str>) -> Option<String> {
    let is_own =
        entry.state == State::NotFound || entry.state == State::Certain && entry.item.is_none();
    let school = school.filter(|_| is_own)?;
    let mut name = format!("pack:{school}/");
    for c in entry.title.chars() {
        match c {
            '%' | '/' | '>' | '#' => name.push_str(&format!("%{:02X}", u32::from(c))),
            _ => name.push(c),
        }
    }
    Some(name)
}

fn id(cells: &[String]) -> String {
    let digest = Sha256::digest(cells.join("\u{1f}"));
    digest[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn base(id: &str) -> &str {
    id.split('-').next().unwrap_or(id)
}
