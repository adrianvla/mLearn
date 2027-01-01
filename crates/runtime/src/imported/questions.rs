//! What recognition only guesses, as one question after the other about one real row each.
use super::layouts::{self, Kinds, Layout, Layouts, Samples, field, refused, set, shown};
use super::recognize::{Group, Readers, next_free};
use crate::execution::Failure;
use mlearn_core::{
    Cell, ColumnFinding, ColumnPart, ColumnReason, ImportQuestion, ImportSetup, ImportedSetState,
};
use mlearn_storage::{KeptLayout, LayoutKey};

/// Whether somebody can answer by looking at a row of text. Which of several recordings or pictures is
/// the right one cannot be read there, and does no harm to a card.
const fn is_asked(part: ColumnPart) -> bool {
    match part {
        ColumnPart::Language
        | ColumnPart::Word
        | ColumnPart::Reading
        | ColumnPart::Meaning
        | ColumnPart::Sentence => true,
        ColumnPart::Sound | ColumnPart::Picture => false,
    }
}

/// What is open about some rows, the most important first. Everything else depends on the language.
fn open(layout: &Layout) -> Vec<ColumnFinding> {
    let unsure = layout.findings.iter().filter(|one| !one.sure);
    let mut open: Vec<_> = unsure.filter(|one| is_asked(one.part)).cloned().collect();
    if let Some(language) = open.iter().find(|one| one.part == ColumnPart::Language) {
        return vec![language.clone()];
    }
    open.retain(|one| matches!(field(&layout.setup, one.part), Some(Some(_))));
    open
}

/// The row that shows best what is asked: the one that raised the doubt, or one that says much.
fn row(samples: &Samples, keys: &[LayoutKey], at: Option<usize>, one: &ColumnFinding) -> Vec<Cell> {
    if let (Some(at), ColumnReason::HoldsMore) = (at, one.reason) {
        let marked = keys.iter().find_map(|key| {
            let marked = samples.0.get(&(key.kind, key.deck))?.markup.get(&at)?;
            (marked.markup > one.part.understands()).then(|| marked.row.clone())
        });
        if let Some(row) = marked {
            return row;
        }
    }
    let says = |row: &Vec<Cell>| {
        let is_there = at.is_none_or(|at| row.get(at).is_some_and(|cell| !cell.text.is_empty()));
        (is_there, row.iter().filter(|cell| cell.filled).count())
    };
    let (_, rows) = samples.of(keys);
    rows.into_iter().rev().max_by_key(says).unwrap_or_default()
}

/// The next question about staged rows, and how many are open. The most rows come first.
pub(crate) fn next(
    readers: &Readers,
    source: &Kinds,
    samples: &Samples,
    layouts: &Layouts,
) -> (Option<ImportQuestion>, u32) {
    let sets = layouts::rows(samples, layouts).into_iter().map(|keys| {
        let layout = &layouts[&keys[0]];
        let open = match layout.state(readers) {
            ImportedSetState::Unsure => open(layout),
            ImportedSetState::Ready | ImportedSetState::Waiting | ImportedSetState::LeftOut => {
                Vec::new()
            }
        };
        (samples.of(&keys).0, keys, open)
    });
    let mut sets: Vec<_> = sets.filter(|(_, _, open)| !open.is_empty()).collect();
    sets.sort_by_key(|(rows, keys, _)| (std::cmp::Reverse(*rows), keys[0]));
    let count = sets.iter().map(|(_, _, open)| open.len() as u32).sum();
    let question = sets.first().map(|(rows, keys, open)| {
        let (layout, one) = (&layouts[&keys[0]], &open[0]);
        let names = layouts::column_names(&source.get(keys[0].kind), samples.width(keys));
        let place = |part| {
            let column = field(&layout.setup, part)?.as_ref()?;
            names.iter().position(|name| name == column)
        };
        let word = place(ColumnPart::Word).or_else(|| place(ColumnPart::Sentence));
        let about = match one.part {
            ColumnPart::Language => word,
            part => place(part),
        };
        let row = row(samples, keys, about, one);
        let text = |at: usize| row.get(at).map(shown).unwrap_or_default();
        ImportQuestion {
            kind: keys[0].kind.to_string(),
            groups: keys.iter().map(|key| key.deck.to_string()).collect(),
            rows: *rows,
            part: one.part,
            reason: one.reason,
            language: layout.setup.language.clone(),
            value: about.map(text).unwrap_or_default(),
            word: word.filter(|at| Some(*at) != about).map(text),
            card: row
                .iter()
                .map(shown)
                .filter(|text| !text.is_empty())
                .collect(),
        }
    });
    (question, count)
}

fn said(part: ColumnPart) -> ColumnFinding {
    ColumnFinding {
        part,
        sure: true,
        reason: ColumnReason::Chosen,
    }
}

/// Makes a column this part, and nothing else: a column is one thing only.
fn give(
    setup: &mut ImportSetup,
    findings: &mut [ColumnFinding],
    finding: ColumnFinding,
    column: Option<String>,
) {
    for one in findings.iter_mut() {
        if one.part == finding.part {
            *one = finding.clone();
        } else if column.is_some() && field(setup, one.part) == Some(&column) {
            set(setup, one.part, None);
            (one.sure, one.reason) = (false, ColumnReason::Close);
        }
    }
    set(setup, finding.part, column);
}

/// What an answer makes of the setup. Whatever the learner said before holds.
pub(crate) fn answer(
    readers: &Readers,
    group: &Group,
    before: &Layout,
    part: ColumnPart,
    is_right: bool,
) -> Result<Layout, Failure> {
    let with = |change: &dyn Fn(&mut KeptLayout)| {
        let mut layout = before.0.clone();
        change(&mut layout);
        Layout(layout)
    };
    let confirm = |layout: &mut KeptLayout| {
        for one in layout.findings.iter_mut().filter(|one| one.part == part) {
            *one = said(part);
        }
    };
    let language = before.setup.language.as_ref();
    let language = language.ok_or_else(|| refused("Name the language first"))?;
    match (part, is_right) {
        (ColumnPart::Language, false) => Err(refused("Name the other language")),
        (ColumnPart::Language, true) => {
            // What was only unsure because of the language is settled with it.
            let (setup, findings) = readers.recognize(group, Some(language))?;
            Ok(with(&|layout| {
                if setup.columns == layout.setup.columns {
                    layout.findings.clone_from(&findings);
                }
                confirm(layout);
            }))
        }
        (_, true) => Ok(with(&confirm)),
        (_, false) => {
            let (mut setup, mut findings) = readers.recognize(group, Some(language))?;
            let recognized = setup.clone();
            let is_said = |one: &&ColumnFinding| one.reason == ColumnReason::Chosen;
            let chosen: Vec<_> = before.findings.iter().filter(is_said).cloned().collect();
            let mut kept = ImportSetup::default();
            for one in chosen {
                let value = field(&before.setup, one.part).cloned().flatten();
                set(&mut kept, one.part, value.clone());
                give(&mut setup, &mut findings, one, value);
            }
            // Only a package can tell a reading or a sentence. Any text can be a word or its meaning. The
            // word goes first: it can have whatever the learner did not give to another part.
            let found = field(&setup, part).cloned().flatten();
            let next = found.or_else(|| match part {
                ColumnPart::Word => next_free(group, part, &kept.columns),
                ColumnPart::Meaning => next_free(group, part, &setup.columns),
                _ => None,
            });
            let mut finding = said(part);
            if next.is_some() {
                // It takes the place of a refused column, so it is asked about, however sure it looks.
                (finding.sure, finding.reason) = (false, ColumnReason::Close);
            }
            give(&mut setup, &mut findings, finding, next);
            // What was open before stays open, whatever this answer makes recognition think of it.
            let proven = if before.is_sure(layouts::learned(&before.setup).0) {
                before.setup.clone()
            } else {
                ImportSetup::default()
            };
            layouts::doubt_learned(&proven, &setup, &mut findings);
            layouts::doubt_beside(&recognized, &setup, &mut findings);
            Ok(with(&|layout| {
                layout.setup.columns.clone_from(&setup.columns);
                layout.findings.clone_from(&findings);
            }))
        }
    }
}
