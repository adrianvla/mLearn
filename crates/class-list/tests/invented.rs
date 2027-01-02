//! Lists in an invented language. Its small word `ka` or `ko` stands before a word, its forms
//! end in `-na` or `-mi`, and like a real package it names only the likeliest word for a text.
//! `nu` says that something is not so.
use mlearn_class_list::{
    Result,
    curriculum::{Curriculum, Entry, Frame, Origin},
    language::{Language, Piece, Word},
    layout::{HowToLayOut, lay_out},
    matching::{Matcher, Reason, State},
    pack::{Notation, Pack},
    school,
    table::{HowToRead, table},
};
use mlearn_language_sdk::packs::{PackFiles, PackItem, Packs, Reader, Slot};
use serde_json::{Value, json};

/// Item, title, listed texts, and the texts that are read as it.
const WORDS: [(&str, &str, &[&str], &[&str]); 12] = [
    (
        "inv:tolu/ka",
        "tolu",
        &["ka", "toluna"],
        &["tolu", "toluna"],
    ),
    ("inv:tolu/ko", "tolu", &["ko", "tolumi"], &["tolumi"]),
    (
        "inv:mirade",
        "mirade",
        &["ka", "miradena"],
        &["mirade", "miradena"],
    ),
    ("inv:plank", "dorabe", &["ka"], &["dorabe"]),
    ("inv:sen", "sen", &["sanu"], &["sen", "sanu"]),
    ("inv:seed", "Sen", &[], &["Sen"]),
    ("inv:english", "ingala", &[], &["ingala"]),
    ("inv:small", "ka", &[], &["ka", "ko"]),
    ("inv:not", "nu", &[], &["nu"]),
    // Two words that are equal only if their letters are folded.
    ("inv:mass", "gasse", &["ka"], &["gasse"]),
    ("inv:measure", "gaß", &["ka", "gaße"], &["gaß", "gaße"]),
    // `ko` before a form that it does not belong to.
    ("inv:that", "ko", &[], &[]),
];

const SMALL: [&str; 3] = ["inv:small", "inv:not", "inv:that"];

struct Invented;

fn word(item: &str) -> Option<Word> {
    let (item, title, listed, _) = WORDS.iter().find(|word| word.0 == item)?;
    let listed = listed.iter().map(|one| (*one).to_owned()).collect();
    Some(Word {
        item: (*item).into(),
        title: (*title).into(),
        listed,
    })
}

impl Language for Invented {
    fn read(&self, text: &str) -> Result<Vec<Piece>> {
        let words = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty());
        let piece = |word: &str| {
            let from = word.as_ptr() as usize - text.as_ptr() as usize;
            let mut known = WORDS.iter().find(|one| one.3.contains(&word)).or_else(|| {
                WORDS
                    .iter()
                    .find(|one| one.3.contains(&word.to_lowercase().as_str()))
            });
            if text[from..].starts_with("ko miradena") {
                known = WORDS.last();
            }
            Piece {
                places: vec![(from, from + word.len())],
                items: known.iter().map(|one| one.0.to_owned()).collect(),
                content: known.is_some_and(|one| !SMALL.contains(&one.0)),
                of: Vec::new(),
            }
        };
        Ok(words.map(piece).collect())
    }
    fn words(&self, items: &[String]) -> Result<Vec<Word>> {
        Ok(items.iter().filter_map(|item| word(item)).collect())
    }
    fn around(&self, item: &str) -> Result<Vec<Word>> {
        let other = match item {
            "inv:tolu/ka" => word("inv:tolu/ko"),
            "inv:tolu/ko" => word("inv:tolu/ka"),
            _ => None,
        };
        Ok(other.into_iter().collect())
    }
}

fn pack() -> Pack {
    let metadata = json!({"schema": "org.mlearn.dictionary-pack", "schemaVersion": 2, "id": "org.example.inv-en",
        "version": "1", "language": "inv", "meaningLanguage": "en", "meaningLanguageName": "English",
        "leadingWords": ["the", "a", "to"],
        "words": {"package": "org.example.invented", "release": "1"}});
    let text = |article: Option<&str>, text: &str| match article {
        Some(article) => json!({"text": text, "article": article}),
        None => json!({"text": text}),
    };
    let item = |texts: &[Value]| {
        let all = texts.iter().enumerate();
        let meanings: Vec<_> = all
            .map(|(at, one)| json!({"name": format!("m{at}"), "texts": [one]}))
            .collect();
        json!({"meanings": meanings})
    };
    let entries = [
        ("metadata", metadata),
        ("item/inv:tolu/ka", item(&[text(Some("the"), "lake")])),
        ("item/inv:tolu/ko", item(&[text(Some("the"), "ocean")])),
        (
            "item/inv:mirade",
            item(&[
                text(Some("the"), "table"),
                text(Some("the"), "wooden board"),
            ]),
        ),
        // It shares one meaning with the word before.
        (
            "item/inv:plank",
            item(&[
                text(Some("the"), "wooden board"),
                text(Some("the"), "plank"),
            ]),
        ),
        ("item/inv:sen", item(&[text(None, "go")])),
        ("item/inv:seed", item(&[text(Some("the"), "seed")])),
        ("item/inv:english", item(&[text(None, "English")])),
        ("item/inv:not", item(&[text(None, "not")])),
        ("item/inv:mass", item(&[text(Some("the"), "bulk")])),
        ("item/inv:measure", item(&[text(Some("the"), "size")])),
    ];
    let bytes = entries.map(|(key, value)| (key.to_owned(), value.to_string().into_bytes()));
    Pack::new(bytes.to_vec(), Notation::default()).unwrap()
}

fn read(list: &str, pack: Option<&Pack>, previous: Option<&Curriculum>) -> Curriculum {
    read_as(list, pack, previous, &HowToLayOut::default())
}

fn read_as(
    list: &str,
    pack: Option<&Pack>,
    previous: Option<&Curriculum>,
    how: &HowToLayOut,
) -> Curriculum {
    let matcher = Matcher::new(&Invented, pack);
    let table = table(list.as_bytes(), &HowToRead::default()).unwrap();
    let laid = lay_out(table, &matcher, how).unwrap();
    let origin = || Origin {
        id: "org.example.invented".into(),
        version: "1".into(),
    };
    let frame = Frame {
        language: "inv".into(),
        package: origin(),
        pack: pack.map(|_| origin()),
        school: Some("ch.example.2a".into()),
        file: "list.csv".into(),
        sha256: String::new(),
    };
    Curriculum::build(frame, laid, &matcher, previous).unwrap()
}

const LIST: &str = "Unit 1;;
ka tolu;the lake;ka tolu sen mirade
ko tolu;the ocean;sen ka mirade
sen;go;tolu sen mirade

Unit 2;;
ka mirade;the table;sen mirade
tolu;;tolu sen
ka zuzu, -na;the thing;
";

fn entry<'a>(list: &'a Curriculum, word: &str) -> &'a Entry {
    list.entries().find(|entry| entry.word == word).unwrap()
}

#[test]
fn each_line_is_certain_only_if_everything_in_it_agrees() {
    let pack = pack();
    let cases: [(&str, &str, State, Reason, Option<&str>); 18] = [
        (
            "ka tolu",
            "the lake",
            State::Certain,
            Reason::WordAndMeaning,
            Some("inv:tolu/ka"),
        ),
        // The package itself names only the other word.
        (
            "tolu",
            "the ocean",
            State::Certain,
            Reason::WordAndMeaning,
            Some("inv:tolu/ko"),
        ),
        (
            "tolu, -mi",
            "the wet place",
            State::Certain,
            Reason::OnlyWord,
            Some("inv:tolu/ko"),
        ),
        (
            "ka mirade (miradena)",
            "the desk",
            State::Certain,
            Reason::OnlyWord,
            Some("inv:mirade"),
        ),
        (
            "ka mirade",
            "the table, the desk",
            State::Certain,
            Reason::SomeMeanings,
            Some("inv:mirade"),
        ),
        // Written exactly like another word: then the meaning may be the mistake.
        ("Sen", "go", State::Unsure, Reason::SeveralWords, None),
        (
            "sen mirade",
            "go to the table",
            State::Certain,
            Reason::Phrase,
            None,
        ),
        // The dictionary has a meaning for each of the two words, and one is not there.
        (
            "sen mirade",
            "move the table",
            State::Unsure,
            Reason::PhraseOpen,
            None,
        ),
        (
            "sen",
            "",
            State::Certain,
            Reason::OnlyMeaning,
            Some("inv:sen"),
        ),
        ("tolu", "", State::Unsure, Reason::SeveralWords, None),
        (
            "tolu",
            "the wet place",
            State::Unsure,
            Reason::SeveralWords,
            None,
        ),
        (
            "ka mirade",
            "",
            State::Unsure,
            Reason::SeveralMeanings,
            None,
        ),
        (
            "ko tolu",
            "the lake",
            State::Unsure,
            Reason::FormDiffers,
            None,
        ),
        (
            "ka mirade, -mi",
            "the table",
            State::Unsure,
            Reason::FormDiffers,
            None,
        ),
        (
            "ka mirade",
            "the tabel",
            State::Unsure,
            Reason::MeaningSpelling,
            None,
        ),
        (
            "ka miradde",
            "the table",
            State::Unsure,
            Reason::WordSpelling,
            None,
        ),
        (
            "tolu, -mi",
            "the lake",
            State::Unsure,
            Reason::FormDiffers,
            None,
        ),
        (
            "zuzu",
            "the thing",
            State::NotFound,
            Reason::NotInPackage,
            None,
        ),
    ];
    let matcher = Matcher::new(&Invented, Some(&pack));
    for (word, meaning, state, reason, item) in cases {
        let line = mlearn_class_list::matching::Line {
            word: word.into(),
            meaning: meaning.into(),
            forms: vec![],
        };
        let verdict = matcher.verdict(&line).unwrap();
        let found = (verdict.state, verdict.reason, verdict.item.as_deref());
        assert_eq!(found, (state, reason, item), "{word} | {meaning}");
        if state == State::Unsure {
            assert!(
                !verdict.candidates.is_empty(),
                "{word} | {meaning} has nothing to choose"
            );
        }
    }
}

fn judged(word: &str, meaning: &str) -> (State, Reason, Vec<String>) {
    let pack = pack();
    let line = mlearn_class_list::matching::Line {
        word: word.into(),
        meaning: meaning.into(),
        forms: vec![],
    };
    let verdict = Matcher::new(&Invented, Some(&pack)).verdict(&line).unwrap();
    if verdict.state == State::Unsure {
        assert!(!verdict.candidates.is_empty(), "{word} | {meaning}");
    }
    (verdict.state, verdict.reason, verdict.own_meanings)
}

fn assert_asked(cases: &[(&str, &str, Reason)]) {
    for (word, meaning, reason) in cases {
        let expected = (State::Unsure, *reason, vec![]);
        assert_eq!(judged(word, meaning), expected, "{word} | {meaning}");
    }
}

#[test]
fn a_word_that_the_package_does_not_connect_is_asked() {
    assert_asked(&[
        ("nu sen", "go", Reason::NotUnderstood),
        ("ka mirade nu", "the table", Reason::NotUnderstood),
        ("sen (nu)", "go", Reason::NotUnderstood),
        ("mirade zuzu", "the table", Reason::NotUnderstood),
        ("zuzu mirade", "the table", Reason::NotUnderstood),
        ("nu sen", "stay", Reason::PhraseOpen),
        ("ka mirade sen", "a chair can go", Reason::PhraseOpen),
    ]);
}

#[test]
fn an_article_or_a_form_of_another_word_is_asked() {
    assert_eq!(judged("ka miradena", "the table").0, State::Certain);
    assert_asked(&[
        ("ko miradena", "the table", Reason::FormDiffers),
        ("ka mirade (sanu)", "the table", Reason::FormDiffers),
        (
            "ka mirade (miradena, sanu)",
            "the table",
            Reason::FormDiffers,
        ),
    ]);
}

#[test]
fn a_title_that_fits_only_after_folding_is_asked() {
    assert_eq!(judged("gasse", "the bulk").0, State::Certain);
    assert_eq!(judged("gaße", "the size").0, State::Certain);
    assert_asked(&[("gaße", "the bulk", Reason::WordSpelling)]);
}

#[test]
fn a_part_of_the_meaning_is_asked_or_openly_the_teachers() {
    assert_asked(&[
        (
            "ka mirade",
            "the table / the lake",
            Reason::MeaningElsewhere,
        ),
        // Another word shares a meaning with this one, but the pack knows what this one means.
        (
            "ka mirade",
            "the table, the plank",
            Reason::MeaningElsewhere,
        ),
        (
            "ka mirade",
            "the table, the wooden bord",
            Reason::MeaningSpelling,
        ),
        ("sen mirade", "ten things", Reason::PhraseOpen),
    ]);
    let own = vec!["the desk".to_owned()];
    let certain = (State::Certain, Reason::SomeMeanings, own);
    assert_eq!(judged("ka mirade", "the table, the desk"), certain);
}

#[test]
fn a_meaning_of_an_unrelated_word_is_asked() {
    let pack = pack();
    let matcher = Matcher::new(&Invented, Some(&pack));
    let verdict = |word: &str, meaning: &str| {
        let line = mlearn_class_list::matching::Line {
            word: word.into(),
            meaning: meaning.into(),
            forms: vec![],
        };
        matcher.verdict(&line).unwrap()
    };

    let asked = verdict("ka mirade", "the lake");
    assert_eq!(
        (asked.state, asked.reason, asked.item),
        (State::Unsure, Reason::MeaningElsewhere, None)
    );
    // The word with everything it means, and the word that has the meaning.
    let offered: Vec<_> = asked
        .candidates
        .iter()
        .map(|one| (one.item.as_str(), one.meaning.as_deref().unwrap()))
        .collect();
    assert_eq!(
        offered,
        [
            ("inv:mirade", "org.example.inv-en~m0"),
            ("inv:mirade", "org.example.inv-en~m1"),
            ("inv:tolu/ka", "org.example.inv-en~m0"),
        ]
    );

    // The other word means the same in part, so the list may well be right.
    let kept = verdict("ka mirade", "the plank");
    assert_eq!(
        (kept.state, kept.reason, kept.item.as_deref()),
        (State::Certain, Reason::OnlyWord, Some("inv:mirade"))
    );
}

#[test]
fn chapters_columns_and_the_heading_are_found() {
    let pack = pack();
    let list = read(LIST, Some(&pack), None);
    let titles: Vec<_> = list
        .chapters
        .iter()
        .map(|c| c.title.as_deref().unwrap())
        .collect();
    assert_eq!(titles, ["Unit 1", "Unit 2"]);
    assert_eq!(list.source.lines[&entry(&list, "ka zuzu, -na").id], 9);
    assert!(
        list.assumed
            .contains(&"Column 3 is not used, such as examples or numbers.".into())
    );

    let turned = "Meaning\tIngala\tMark\nthe lake\ttolu\tka\nthe table\tmirade\tka\ngo\tsen\t\n";
    let list = read(turned, Some(&pack), None);
    assert!(
        list.assumed
            .contains(&"Line 1 has the names of the columns.".into()),
        "{:?}",
        list.assumed
    );
    assert_eq!(entry(&list, "tolu").item.as_deref(), Some("inv:tolu/ka"));
    assert_eq!(entry(&list, "tolu").forms, ["ka"]);
}

#[test]
fn a_corrected_list_changes_only_what_was_corrected() {
    let pack = pack();
    let mut old = read(LIST, Some(&pack), None);
    assert_eq!(
        old.json(),
        read(LIST, Some(&pack), None).json(),
        "the same bytes"
    );
    assert_eq!(Curriculum::parse(&old.json()).unwrap(), old);

    let id = entry(&old, "tolu").id.clone();
    old.decide(
        &id,
        Some(("inv:tolu/ko".into(), Some("org.example.inv-en~m0".into()))),
    )
    .unwrap();
    assert_eq!(
        read(LIST, Some(&pack), Some(&old)).json(),
        old.json(),
        "a decision survives"
    );

    let corrected = LIST
        .replace("sen;go", "sanu;go\nmirade;the board")
        .replace("ka zuzu, -na;the thing;\n", "");
    let new = read(&corrected, Some(&pack), Some(&old));
    let kept = |one: &Curriculum, other: &Curriculum| {
        let inside = |entry: &&Entry| other.entries().any(|same| same.id == entry.id);
        one.entries().filter(inside).cloned().collect::<Vec<_>>()
    };
    assert_eq!(kept(&old, &new), kept(&new, &old));
    assert_eq!(kept(&old, &new).len(), old.entries().count() - 2);

    // Two equal lines: nobody knows which of them the decision was about.
    let twice = LIST.replace("tolu;;tolu sen", "tolu;;tolu sen\ntolu;;sen");
    let new = read(&twice, Some(&pack), Some(&old));
    assert!(
        new.entries()
            .filter(|e| e.word == "tolu")
            .all(|e| e.state == State::Unsure)
    );
}

#[test]
fn a_chosen_word_or_meaning_that_is_gone_is_asked_again() {
    let pack = pack();
    let gone = "org.example.inv-en~m9".to_owned();
    for choice in [("inv:gone", None), ("inv:tolu/ko", Some(gone))] {
        let mut old = read(LIST, Some(&pack), None);
        let id = entry(&old, "tolu").id.clone();
        old.decide(&id, Some((choice.0.into(), choice.1))).unwrap();
        let new = read(LIST, Some(&pack), Some(&old));
        let entry = entry(&new, "tolu");
        assert_eq!(
            (entry.state, entry.reason, &entry.item),
            (State::Unsure, Reason::ChoiceGone, &None)
        );
    }
}

#[test]
fn a_decision_stays_in_its_chapter() {
    let pack = pack();
    let (lake, sea) = ("Unit 1 Lake;\ntolu;\nsen;go\n", "Unit 2 Sea;\ntolu;\n");
    let mut old = read(&format!("{lake}{sea}"), Some(&pack), None);
    let id = old.chapters[0].entries[0].id.clone();
    old.decide(&id, Some(("inv:tolu/ka".into(), None))).unwrap();
    // A word that would be certain without the teacher.
    let id = old.chapters[0].entries[1].id.clone();
    old.decide(&id, Some(("inv:seed".into(), None))).unwrap();

    let turned = read(&format!("{sea}{lake}"), Some(&pack), Some(&old));
    let titles: Vec<_> = turned.chapters.iter().map(|c| c.title.as_deref()).collect();
    assert_eq!(titles, [Some("Unit 2 Sea"), Some("Unit 1 Lake")]);
    let items = |list: &Curriculum, at: usize| -> Vec<Option<String>> {
        let entries = list.chapters[at].entries.iter();
        entries.map(|entry| entry.item.clone()).collect()
    };
    assert_eq!(items(&turned, 0), [None]);
    assert_eq!(items(&turned, 1), items(&old, 0));

    // In another chapter nobody knows whether the decision still holds.
    let moved = "Unit 1 Lake;\nmirade;the table\nUnit 2 Sea;\ntolu;\nsen;go\n";
    let moved = read(moved, Some(&pack), Some(&old));
    let sen = entry(&moved, "sen");
    assert_eq!(
        (sen.state, sen.reason),
        (State::Unsure, Reason::ChoiceUnclear)
    );
    assert_eq!(sen.candidates[0].item, "inv:sen");
}

#[test]
fn a_column_with_forms_is_used_however_late_it_begins() {
    let pack = pack();
    let list = format!("{}ka mirade;the table;sanu\n", "sen;go;\n".repeat(61));
    let how = HowToLayOut {
        form_columns: Some(vec![3]),
        ..HowToLayOut::default()
    };
    let told = read_as(&list, Some(&pack), None, &how);
    let last = entry(&told, "ka mirade");
    assert_eq!(
        (last.reason, &last.forms[..]),
        (Reason::FormDiffers, &["sanu".to_owned()][..])
    );
    let found = read(&list, Some(&pack), None);
    let unused = "Column 3 is not used, such as examples or numbers.".to_owned();
    assert!(found.assumed.contains(&unused), "{:?}", found.assumed);
}

#[test]
fn without_a_pack_two_meanings_of_one_word_are_not_certain() {
    let list = read("mirade;table\nsen;go\nsen;sleep\n", None, None);
    let states: Vec<_> = list
        .entries()
        .map(|entry| (entry.state, entry.reason))
        .collect();
    let twice = (State::Unsure, Reason::SameWordTwice);
    // Nothing says whether the first line is a word or the names of the columns.
    let first = (State::Unsure, Reason::PerhapsHeading);
    assert_eq!(states, [first, twice, twice]);
}

#[test]
fn an_article_is_found_however_its_apostrophe_is_written() {
    let metadata = json!({"schema": "org.mlearn.dictionary-pack", "schemaVersion": 2, "id": "org.example.inv-fr",
        "version": "1", "language": "inv", "meaningLanguage": "fr", "meaningLanguageName": "français",
        "words": {"package": "org.example.invented", "release": "1"}});
    let item = json!({"meanings": [{"name": "m0", "texts": [{"text": "école", "article": "l'"}]},
        {"name": "m1", "texts": [{"text": "lac", "article": "le"}]}]});
    let entries = [("metadata", metadata), ("item/inv:sen", item)];
    let bytes = entries.map(|(key, value)| (key.to_owned(), value.to_string().into_bytes()));
    let pack = Pack::new(bytes.to_vec(), Notation::default()).unwrap();
    for (text, article, rest) in [
        ("l'école", Some("l'"), "école"),
        ("L’école", Some("L’"), "école"),
        ("l\u{02bc}e\u{301}cole", Some("l\u{02bc}"), "e\u{301}cole"),
        ("Le lac", Some("Le"), "lac"),
        ("leçon", None, "leçon"),
        ("le", None, "le"),
    ] {
        let found = pack.with_article(text);
        assert_eq!(
            (found.0.as_deref(), found.1.as_str()),
            (article, rest),
            "{text}"
        );
    }
}

#[test]
fn own_words_go_into_a_pack_of_the_school() {
    let big = pack();
    let list = read(LIST, Some(&big), None);
    assert_eq!(
        entry(&list, "ka zuzu, -na").own.as_deref(),
        Some("pack:ch.example.2a/zuzu")
    );
    assert_eq!(entry(&list, "sen").own, None);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("school.sqlite");
    let about = school::About {
        name: "Class 2a",
        license: "LicenseRef-School-List",
    };
    assert_eq!(school::write(&path, &list, &big, &about).unwrap(), 1);
    let own = Pack::open(&path, Notation::default()).unwrap();
    assert_eq!(
        own.meanings("pack:ch.example.2a/zuzu")[0].shown,
        "the thing"
    );
    // Of a cell that the pack has in part, only the rest is the teacher's.
    let list = read(
        "ka tolu;the lake\nka mirade;the table, the desk\n",
        Some(&big),
        None,
    );
    let path = folder.path().join("rest.sqlite");
    assert_eq!(school::write(&path, &list, &big, &about).unwrap(), 1);
    let own = Pack::open(&path, Notation::default()).unwrap();
    assert_eq!(own.meanings("inv:mirade")[0].shown, "the desk");
    assert!(school::check_id("Ch 2a").is_err());
}

/// A pack of a school that lies in the app, and nothing else.
struct InTheApp(rusqlite::Connection);

impl PackFiles for InTheApp {
    fn pack_value(&self, slot: Slot, key: &str) -> Result<Option<Vec<u8>>> {
        if slot != Slot::School {
            return Err("no such file".into());
        }
        let select = "SELECT value FROM resource_entries WHERE key=?1";
        let mut query = self.0.prepare(select).unwrap();
        let mut rows = query.query([key]).unwrap();
        Ok(rows.next().unwrap().map(|row| row.get(0).unwrap()))
    }
}

#[test]
fn the_app_reads_the_pack_of_a_school() {
    let big = pack();
    let list = read(
        "ka mirade;\"the table, the  desk\n, the desk\"\nka zuzu;thing\n",
        Some(&big),
        None,
    );
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("school.sqlite");
    let about = school::About {
        name: "Class 2a",
        license: "LicenseRef-School-List",
    };
    school::write(&path, &list, &big, &about).unwrap();
    let files = InTheApp(rusqlite::Connection::open(&path).unwrap());
    let reader = Reader {
        package: "org.example.invented",
        language: "inv",
    };
    let packs = Packs::open(&files, reader);
    let school = packs
        .ready(Slot::School)
        .expect("a pack that the app takes");
    assert_eq!(packs.leading_words(), ["the", "a", "to"]);
    for (item, texts) in [
        ("inv:mirade", vec!["desk"]),
        ("pack:ch.example.2a/zuzu", vec!["thing"]),
    ] {
        let value = files.pack_value(Slot::School, &format!("item/{item}"));
        let found = PackItem::read(&value.unwrap().expect(item), school).expect(item);
        let said = found.meanings.iter().flat_map(|meaning| &meaning.texts);
        assert_eq!(
            said.map(|text| text.text.as_str()).collect::<Vec<_>>(),
            texts
        );
    }
}
