//! Rows of a source that does not exist. Its sounds are plain file names, and it has no marks of its own.
use crate::{
    Runtime, RuntimeExecutor,
    exchange_source::Issues,
    imported::layouts::{Kind, Kinds, Layouts, Sample, Samples, find, lock},
    imported::recognize::Readers,
    imported::work::{ImportedRow, Worked, Worker},
    learner::tests::compiled_plugin,
};
use mlearn_core::{
    CardSource, Cell, CellFile, ColumnPart, ColumnReason, ImportColumns, ImportedReview,
    history::Shown,
};
use mlearn_language_host::CodePolicy;
use mlearn_storage::LayoutKey;
use std::{collections::BTreeMap, sync::Arc};

const JAPANESE: &str = "org.mlearn.japanese";
const ENGLISH: &str = "org.mlearn.english";
const ANSWERED: i64 = 1_750_000_000_000;

fn text(value: &str) -> Cell {
    Cell {
        text: value.into(),
        filled: !value.is_empty(),
        ..Cell::default()
    }
}

fn sound(at: usize) -> Cell {
    Cell {
        files: vec![CellFile::Sound(format!("track {at}.mp3"))],
        filled: true,
        ..Cell::default()
    }
}

/// Sound, meaning, word and reading: not in the order that anybody would expect.
fn cards() -> Vec<Vec<Cell>> {
    let words = include_str!("../../tests/support/anki_words/ja.txt").lines();
    let rows = words.take(40).enumerate().map(|(at, line)| {
        let parts: Vec<_> = line.split('|').collect();
        vec![sound(at), text(parts[2]), text(parts[0]), text(parts[1])]
    });
    rows.collect()
}

#[test]
fn cards_of_an_unknown_source_are_recognized_and_their_answers_count() {
    let root = tempfile::tempdir().unwrap();
    let plugins = [JAPANESE, ENGLISH].map(compiled_plugin).into();
    let runtime = Runtime::open(root.path(), CodePolicy::MobileBundled, None, plugins);
    let app = RuntimeExecutor::new(runtime.unwrap());
    let (installed, gate) = {
        let runtime = lock(&app.runtime).unwrap();
        (runtime.installed.clone(), Arc::clone(&runtime.guest))
    };
    let readers = Readers::new(&installed, &gate).unwrap();
    let kind = Kind {
        name: "My shelf".into(),
        columns: ["1", "2", "3", "4"].map(str::to_owned).into(),
        front: vec!["3".into()],
        annotated: Vec::new(),
    };
    let key = LayoutKey { kind: 7, deck: 1 };
    let kinds = Kinds {
        from: CardSource::Anki,
        kinds: BTreeMap::from([(key.kind, kind.clone())]),
        groups: BTreeMap::from([(key.deck, "Everything".into())]),
    };
    let cards = cards();
    let sample = Sample {
        count: cards.len() as u32,
        rows: cards.clone(),
        ..Sample::default()
    };
    let samples = BTreeMap::from([((key.kind, key.deck), sample)]);
    let found = find(&readers, &kinds, &Samples(samples), Layouts::new(), None).unwrap();
    let layout = &found[&key];

    let language = layout.setup.language.as_ref().unwrap();
    assert_eq!(language.package_id.as_deref(), Some(JAPANESE));
    let column = |name: &str| Some(name.to_owned());
    assert_eq!(
        layout.setup.columns,
        ImportColumns {
            sound: column("1"),
            meaning: column("2"),
            word: column("3"),
            reading: column("4"),
            ..ImportColumns::default()
        }
    );
    let heard = layout.findings.iter();
    let heard = heard.clone().find(|one| one.part == ColumnPart::Sound);
    assert_eq!(heard.unwrap().reason, ColumnReason::Recordings);
    assert!(layout.findings.iter().all(|one| one.sure), "{layout:?}");

    let rows = cards.into_iter().enumerate().map(|(at, cells)| {
        let front = Shown {
            ch: "text".into(),
            v: cells[2].text.clone(),
            span: None,
            writing: None,
        };
        let review = ImportedReview {
            answered_at_ms: ANSWERED + at as i64,
            rating: 3,
            interval_days: 4,
            duration_ms: 2_000,
            card: None,
            front: Some(vec![front]),
        };
        let origin = format!("shelf:{at}");
        ImportedRow {
            source: CardSource::Anki,
            raw: cells.iter().map(|cell| cell.text.clone()).collect(),
            cells,
            history: vec![(origin.clone(), format!("shelf:answer:{at}"), review)],
            origin,
            modified: 0,
            about: serde_json::json!({}),
            written_from: None,
            membership: None,
        }
    });
    let rows: Vec<_> = rows.collect();
    let worker = Worker::new(&app.runtime, &readers);
    let mut issues = Issues::default();
    let worked = worker.work_out(layout, &kind, &rows, None, &mut issues);
    let Worked::Done(tally) = worked.unwrap() else {
        panic!("the rows were not read");
    };
    assert_eq!(issues.into_list(), []);
    assert_eq!((tally.created, tally.reviews), (40, 40), "{tally:?}");
}
