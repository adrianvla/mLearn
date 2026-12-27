//! Lists in an invented language. Its small word `ka` or `ko` stands before a word, its forms
//! end in `-na` or `-mi`, and like a real package it names only the likeliest word for a text.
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
use serde_json::{Value, json};

/// Item, title, listed texts, and the texts that are read as it.
const WORDS: [(&str, &str, &[&str], &[&str]); 8] = [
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
];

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
            let known = WORDS.iter().find(|one| one.3.contains(&word)).or_else(|| {
                WORDS
                    .iter()
                    .find(|one| one.3.contains(&word.to_lowercase().as_str()))
            });
            Piece {
                places: vec![(from, from + word.len())],
                items: known.iter().map(|one| one.0.to_owned()).collect(),
                content: known.is_some_and(|one| one.0 != "inv:small"),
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
    let metadata = json!({"schema": "org.mlearn.dictionary-pack", "schemaVersion": 1, "id": "org.example.inv-en",
        "version": "1", "language": "inv", "meaningLanguage": "en", "meaningLanguageName": "English",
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
    ];
    let bytes = entries.map(|(key, value)| (key.to_owned(), value.to_string().into_bytes()));
    Pack::new(bytes.to_vec(), Notation::default()).unwrap()
}

fn read(list: &str, pack: Option<&Pack>, previous: Option<&Curriculum>) -> Curriculum {
    let matcher = Matcher::new(&Invented, pack);
    let table = table(list.as_bytes(), &HowToRead::default()).unwrap();
    let laid = lay_out(table, &matcher, &HowToLayOut::default()).unwrap();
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
    let cases: [(&str, &str, State, Reason, Option<&str>); 17] = [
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
            "move the table",
            State::Certain,
            Reason::Phrase,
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
fn a_chosen_word_that_is_gone_is_asked_again() {
    let pack = pack();
    let mut old = read(LIST, Some(&pack), None);
    let id = entry(&old, "tolu").id.clone();
    old.decide(&id, Some(("inv:gone".into(), None))).unwrap();
    let new = read(LIST, Some(&pack), Some(&old));
    let entry = entry(&new, "tolu");
    assert_eq!(
        (entry.state, entry.reason, &entry.item),
        (State::Unsure, Reason::ChoiceGone, &None)
    );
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
    assert!(school::check_id("Ch 2a").is_err());
}
