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
use std::collections::{BTreeMap, BTreeSet};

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
    /// What the teacher chose. It holds as long as the line stays as it is, in its chapter.
    Decision {
        /// Missing: a word of the school's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        item: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meaning: Option<String>,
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
    /// Beside `meanings`: the parts of the cell that only the list has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    own_meanings: Vec<String>,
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
        let mut titles = Vec::new();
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
                    own_meanings: verdict.own_meanings,
                    own: None,
                    words: verdict.words,
                    candidates: verdict.candidates,
                    decision: None,
                };
                entry.own = own(&entry, frame.school.as_deref());
                entries.push(entry);
                titles.push(chapter.title.clone());
            }
            chapters.push((chapter.title, chapter.date, chapter.lines.len()));
        }
        if matcher.pack.is_none() {
            twice(&mut entries);
        }
        if let Some(previous) = previous {
            keep_decisions(
                &mut entries,
                &titles,
                previous,
                matcher,
                frame.school.as_deref(),
            )?;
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
        entry.apply(Decision { item, meaning }, school.as_deref());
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
        self.own_meanings.clear();
        self.decision = Some(decision);
        self.own = own(self, school);
    }

    /// Takes back what is certain and offers it instead.
    fn ask(&mut self, reason: Reason) {
        if let Some(item) = self.item.take() {
            let meanings = std::mem::take(&mut self.meanings).into_iter().map(Some);
            let meanings: Vec<_> = meanings.collect();
            let meanings = if meanings.is_empty() {
                vec![None]
            } else {
                meanings
            };
            let offer = |meaning| Candidate {
                item: item.clone(),
                meaning,
                shown: format!("{}: {}", self.title, self.meaning),
            };
            self.candidates = meanings.into_iter().map(offer).collect();
        }
        self.own_meanings.clear();
        self.own = None;
        self.state = State::Unsure;
        self.reason = reason;
    }

    /// Whether its meaning, or a part of it, is only in the list.
    pub fn has_own_meaning(&self) -> bool {
        self.state != State::Unsure
            && !self.meaning.is_empty()
            && (self.meanings.is_empty() || !self.own_meanings.is_empty())
    }
}

/// The entries with the same cells in the chapters with one title.
type Equal<'a> = BTreeMap<(&'a str, Option<&'a str>), Vec<usize>>;

fn equal<'a>(lines: &[(&'a str, Option<&'a str>)]) -> Equal<'a> {
    let mut all = Equal::new();
    for (at, line) in lines.iter().enumerate() {
        all.entry(*line).or_default().push(at);
    }
    all
}

/// A decision belongs to its line in its chapter. If it is not clear which line that is now, or
/// if what was chosen no longer exists, the line is asked again.
fn keep_decisions(
    entries: &mut [Entry],
    titles: &[Option<String>],
    previous: &Curriculum,
    matcher: &Matcher,
    school: Option<&str>,
) -> Result<()> {
    let old: Vec<(&Entry, Option<&str>)> = previous
        .chapters
        .iter()
        .flat_map(|c| c.entries.iter().map(|entry| (entry, c.title.as_deref())))
        .collect();
    let ids: Vec<String> = entries.iter().map(|e| base(&e.id).to_owned()).collect();
    let titles = titles.iter().map(Option::as_deref);
    let new_lines: Vec<_> = ids.iter().map(String::as_str).zip(titles).collect();
    let old_lines: Vec<_> = old.iter().map(|(e, title)| (base(&e.id), *title)).collect();
    let (new_equal, old_equal) = (equal(&new_lines), equal(&old_lines));
    let chapter = |lines: &[(&str, Option<&str>)], title| -> Vec<String> {
        let inside = lines.iter().filter(|line| line.1 == title);
        inside.map(|line| line.0.to_owned()).collect()
    };
    let mut kept = BTreeSet::<usize>::new();
    let mut open = Vec::<usize>::new();
    for (line, places) in &new_equal {
        let before = old_equal.get(line).map_or(&[][..], Vec::as_slice);
        // Equal lines in one chapter are told apart only by their order.
        let clear = before.len() == places.len()
            && (places.len() == 1 || chapter(&new_lines, line.1) == chapter(&old_lines, line.1));
        if !clear {
            open.extend(places);
            continue;
        }
        kept.extend(before);
        for (&at, &from) in places.iter().zip(before) {
            let Some(decision) = &old[from].0.decision else {
                continue;
            };
            if exists(decision, matcher)? {
                entries[at].apply(decision.clone(), school);
            } else {
                entries[at].ask(Reason::ChoiceGone);
            }
        }
    }
    let lost: BTreeSet<&str> = (0..old.len())
        .filter(|at| !kept.contains(at) && old[*at].0.decision.is_some())
        .map(|at| old_lines[at].0)
        .collect();
    for at in open {
        if lost.contains(ids[at].as_str()) {
            entries[at].ask(Reason::ChoiceUnclear);
        }
    }
    Ok(())
}

fn exists(decision: &Decision, matcher: &Matcher) -> Result<bool> {
    let Some(item) = &decision.item else {
        return Ok(true);
    };
    if matcher.asked.words(std::slice::from_ref(item))?.is_empty() {
        return Ok(false);
    }
    Ok(decision.meaning.as_ref().is_none_or(|name| {
        let meanings = matcher.pack.map_or(&[][..], |pack| pack.meanings(item));
        meanings.iter().any(|meaning| meaning.name == *name)
    }))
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
