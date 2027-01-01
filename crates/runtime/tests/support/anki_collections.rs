//! Invented Anki collections, as files in both formats and as a running Anki would tell them.
//! Nothing here comes from a real deck. The words stand in `anki_words`, and what a reader should
//! make of the collections was written down there before anything could read them.
use base64::Engine;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
};
use zip::write::SimpleFileOptions;

const MINUTE: i64 = 60_000;
const DAY: i64 = 86_400_000;
/// 1 March 2025, 18:00 UTC.
const START: i64 = 1_740_852_000_000;
/// Every deck of the collections with a filtered deck lists it under this name.
const FILTERED: (i64, &str) = (1_700_000_009_999, "Cram");

pub struct Kind {
    pub id: i64,
    pub name: &'static str,
    pub fields: Vec<&'static str>,
    /// Name, front and back of each card.
    pub cards: Vec<(&'static str, &'static str, &'static str)>,
}

#[derive(Clone)]
pub struct Review {
    pub id: i64,
    pub ease: i64,
    /// Days, or negative seconds while a card is being learned.
    pub interval: i64,
    pub ms: i64,
}

#[derive(Clone)]
pub struct Card {
    pub id: i64,
    pub ord: usize,
    pub deck: i64,
    pub is_filtered: bool,
    pub reviews: Vec<Review>,
}

#[derive(Clone)]
pub struct Note {
    pub id: i64,
    pub kind: i64,
    pub modified: i64,
    pub tags: Vec<&'static str>,
    pub values: Vec<String>,
    pub cards: Vec<Card>,
}

pub struct Collection {
    pub name: &'static str,
    pub kinds: Vec<Kind>,
    pub decks: Vec<(i64, &'static str)>,
    pub notes: Vec<Note>,
    pub media: BTreeMap<String, Vec<u8>>,
}

fn rows(text: &'static str) -> Vec<Vec<&'static str>> {
    text.lines().map(|line| line.split('|').collect()).collect()
}

/// Form, reading, meaning, class and sometimes the meaning in Korean.
pub fn japanese() -> Vec<Vec<&'static str>> {
    rows(include_str!("anki_words/ja.txt"))
}

/// Word, class, definition and the word in Japanese.
pub fn english() -> Vec<Vec<&'static str>> {
    rows(include_str!("anki_words/en.txt"))
}

/// Simplified, traditional, sound and meaning.
pub fn chinese() -> Vec<Vec<&'static str>> {
    rows(include_str!("anki_words/zh.txt"))
}

/// What the collections hold, written by hand before anything could read them.
pub fn expected() -> Value {
    serde_json::from_str(include_str!("anki_words/expected.json")).unwrap()
}

/// A second of a quiet tone in the smallest file every player takes.
fn recording(seed: usize) -> Vec<u8> {
    let samples: Vec<u8> = (0..800)
        .map(|at| 128 + ((at * (seed % 7 + 3)) % 9) as u8)
        .collect();
    let mut file = b"RIFF".to_vec();
    file.extend((36 + samples.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1, 0, 1, 0]);
    file.extend(8_000u32.to_le_bytes());
    file.extend(8_000u32.to_le_bytes());
    file.extend([1, 0, 8, 0]);
    file.extend(b"data");
    file.extend((samples.len() as u32).to_le_bytes());
    file.extend(samples);
    file
}

/// A sentence with the word in it, in marked-up text, or none.
fn japanese_sentence(row: &[&str], at: usize) -> String {
    let word = row[0];
    let sentence = match (row[3], at % 3) {
        ("n", 0) => format!("昨日、<b>{word}</b>を見ました。"),
        ("n", 1) => format!("これは私の<b>{word}</b>ではありません。"),
        ("n", _) => format!("<b>{word}</b>について友達と話した。"),
        ("v", 0) => format!("毎日<b>{word}</b>ことにしている。"),
        ("v", _) => format!("彼は<b>{word}</b>のが好きだ。"),
        ("a", _) => format!("思ったより<b>{word}</b>ですね。"),
        ("na", _) => format!("ここはとても<b>{word}</b>だ。"),
        _ => format!("<b>{word}</b>来てください。"),
    };
    format!("<div>{sentence}</div>")
}

fn english_sentence(row: &[&str], at: usize) -> String {
    let word = row[0];
    match (row[1], at % 2) {
        ("n", 0) => format!("We talked about the <b>{word}</b> all evening."),
        ("n", _) => format!("My brother never saw that <b>{word}</b> again."),
        ("v", _) => format!("They wanted to <b>{word}</b> before it was too late."),
        _ => format!("Her old friend was very <b>{word}</b> that day."),
    }
}

/// The days of one card: learning steps within minutes, then longer and longer pauses.
fn history(seed: usize) -> Vec<(i64, i64, i64, i64)> {
    if seed % 5 == 4 {
        return Vec::new();
    }
    let ms = |at: usize| 1_800 + (seed * 37 + at * 911) as i64 % 9_000;
    let first = i64::from(seed as u32 % 40) * DAY + i64::from(seed as u32 % 50) * MINUTE;
    let mut found = Vec::new();
    // A new card comes back after one minute and after ten, on the same evening.
    if seed.is_multiple_of(3) {
        found.push((first, 1, -60, ms(0)));
    }
    found.push((first + MINUTE, 3, -600, ms(1)));
    found.push((first + 11 * MINUTE, 3, 1, ms(2)));
    let mut at = first + DAY;
    for (step, pause) in [3, 8, 20, 45, 100].into_iter().enumerate() {
        if step > seed % 6 {
            break;
        }
        if (seed + step) % 7 == 3 {
            // A miss, and the same card again ten minutes later.
            found.push((at, 1, -600, ms(step + 3)));
            found.push((at + 10 * MINUTE, 3, 1, ms(step + 4)));
            at += DAY;
        } else {
            found.push((
                at,
                if (seed + step).is_multiple_of(5) { 2 } else { 3 },
                pause,
                ms(step + 3),
            ));
            at += pause * DAY;
        }
    }
    found
}

struct Maker {
    made: Collection,
    used: BTreeSet<i64>,
    next: i64,
}

impl Maker {
    fn new(
        name: &'static str,
        first: i64,
        kinds: Vec<Kind>,
        decks: Vec<(i64, &'static str)>,
    ) -> Self {
        let made = Collection {
            name,
            kinds,
            decks,
            notes: Vec::new(),
            media: BTreeMap::new(),
        };
        Self {
            made,
            used: BTreeSet::new(),
            next: first,
        }
    }

    fn sound(&mut self, name: &str) -> String {
        let at = self.made.media.len();
        let name = format!("{name}-{at}.wav");
        self.made.media.insert(name.clone(), recording(at));
        format!("[sound:{name}]")
    }

    fn note(&mut self, kind: i64, deck: i64, values: Vec<String>, tags: Vec<&'static str>) {
        let (id, at) = (self.next, self.made.notes.len());
        self.next += 1_000;
        let shape = self.made.kinds.iter().find(|one| one.id == kind).unwrap();
        assert_eq!(shape.fields.len(), values.len());
        let count = shape.cards.len();
        let is_crammed = |ord: usize| self.made.decks.contains(&FILTERED) && (at + ord) % 23 == 5;
        let cards = (0..count).map(|ord| {
            let reviews =
                history(at * count + ord)
                    .into_iter()
                    .map(|(after, ease, interval, ms)| {
                        let mut id = START + after + (at * count + ord) as i64 * 11_000;
                        while !self.used.insert(id) {
                            id += 1;
                        }
                        Review {
                            id,
                            ease,
                            interval,
                            ms,
                        }
                    });
            let reviews: Vec<_> = reviews.collect();
            Card {
                id: id + 1 + ord as i64,
                ord,
                deck,
                is_filtered: is_crammed(ord),
                reviews,
            }
        });
        let cards = cards.collect();
        self.made.notes.push(Note {
            id,
            kind,
            modified: 1_740_000_000 + at as i64,
            tags,
            values,
            cards,
        });
    }
}

fn text(value: &str) -> String {
    value.to_owned()
}

/// Whole sentences with their English first. No word is named.
fn sentences() -> Collection {
    let kind = Kind {
        id: 1_700_000_001_001,
        name: "Sentence deck",
        fields: vec!["Translation", "Kana", "Text", "Audio"],
        cards: vec![(
            "Read",
            "<div class=big>{{Text}}</div>",
            "{{FrontSide}}<hr id=answer>{{Kana}}<br>{{Translation}}{{Audio}}",
        )],
    };
    let deck = (1_700_000_001_100, "Japanese::Sentences");
    let mut maker = Maker::new(
        "sentences",
        1_700_100_000_000,
        vec![kind],
        vec![(1, "Default"), deck],
    );
    let times = [
        ("Yesterday", "昨日、", "きのう、"),
        ("This morning", "今朝、", "けさ、"),
        ("Last week", "先週、", "せんしゅう、"),
        ("On Sunday", "日曜日に", "にちようびに"),
        ("In summer", "夏に", "なつに"),
        ("After work", "仕事の後で", "しごとのあとで"),
    ];
    let people = [
        ("my friend", "友達は", "ともだちは"),
        ("my mother", "母は", "ははは"),
        ("the teacher", "先生は", "せんせいは"),
        ("a neighbour", "隣の人は", "となりのひとは"),
        ("my brother", "弟は", "おとうとは"),
    ];
    let acts = [
        (
            "read a thick book",
            "厚い本を読みました。",
            "あついほんをよみました。",
        ),
        (
            "bought a red umbrella",
            "赤い傘を買いました。",
            "あかいかさをかいました。",
        ),
        (
            "cooked fish at home",
            "家で魚を料理しました。",
            "いえでさかなをりょうりしました。",
        ),
        (
            "walked along the river",
            "川に沿って歩きました。",
            "かわにそってあるきました。",
        ),
        (
            "wrote a long letter",
            "長い手紙を書きました。",
            "ながいてがみをかきました。",
        ),
        (
            "went to the library by bicycle",
            "自転車で図書館へ行きました。",
            "じてんしゃでとしょかんへいきました。",
        ),
        (
            "waited at the station for an hour",
            "駅で一時間待ちました。",
            "えきでいちじかんまちました。",
        ),
        (
            "forgot the key in the office",
            "会社に鍵を忘れました。",
            "かいしゃにかぎをわすれました。",
        ),
    ];
    for (at, (time, person, act)) in times
        .iter()
        .flat_map(|time| people.iter().map(move |person| (time, person)))
        .flat_map(|(time, person)| acts.iter().map(move |act| (time, person, act)))
        .enumerate()
    {
        let audio = if at % 4 == 0 {
            String::new()
        } else {
            maker.sound("sentence")
        };
        let kana = if at % 9 == 8 {
            String::new()
        } else {
            format!("{}{}{}", time.2, person.2, act.2)
        };
        let values = vec![
            format!("{} {} {}.", time.0, person.0, act.0),
            kana,
            format!(
                "<span style=\"font-size: 24px\">{}{}{}</span>",
                time.1, person.1, act.1
            ),
            audio,
        ];
        maker.note(1_700_000_001_001, deck.0, values, vec!["sentence"]);
    }
    maker.made
}

/// A running number stands first.
fn numbered() -> Collection {
    let kind = Kind {
        id: 1_700_000_002_001,
        name: "Core",
        fields: vec!["Nr", "Vocab", "Kana", "English", "Audio", "Example"],
        cards: vec![(
            "Card 1",
            "{{Vocab}}",
            "{{FrontSide}}<hr id=answer>{{Kana}}<br>{{English}}<br>{{Audio}}{{Example}}",
        )],
    };
    let deck = (1_700_000_002_100, "Core words");
    let mut maker = Maker::new(
        "numbered",
        1_700_200_000_000,
        vec![kind],
        vec![(1, "Default"), deck],
    );
    for (at, row) in japanese().iter().enumerate() {
        let audio = if at % 5 == 4 {
            String::new()
        } else {
            maker.sound("core")
        };
        let example = if at % 7 == 6 {
            String::new()
        } else {
            japanese_sentence(row, at)
        };
        let meaning = if at % 6 == 0 {
            format!("<div>{}</div>", row[2])
        } else {
            text(row[2])
        };
        let values = vec![
            (at + 1).to_string(),
            text(row[0]),
            text(row[1]),
            meaning,
            audio,
            example,
        ];
        maker.note(1_700_000_002_001, deck.0, values, vec!["core", "part1"]);
    }
    maker.made
}

/// Simplified and traditional side by side, in a language nobody installed a package for.
fn characters() -> Collection {
    let back = "{{FrontSide}}<hr id=answer>{{Pinyin}}<br>{{English}}{{Audio}}";
    let kind = Kind {
        id: 1_700_000_003_001,
        name: "Chinese",
        fields: vec!["Simplified", "Traditional", "Pinyin", "English", "Audio"],
        cards: vec![
            ("Simplified", "{{Simplified}}", back),
            ("Traditional", "{{Traditional}}", back),
        ],
    };
    let deck = (1_700_000_003_100, "Mandarin");
    let mut maker = Maker::new(
        "characters",
        1_700_300_000_000,
        vec![kind],
        vec![(1, "Default"), deck],
    );
    for (at, row) in chinese().iter().enumerate() {
        let audio = if at % 6 == 5 {
            String::new()
        } else {
            maker.sound("cmn")
        };
        let values = vec![
            format!("<font color=\"#cc0000\">{}</font>", row[0]),
            text(row[1]),
            text(row[2]),
            text(row[3]),
            audio,
        ];
        maker.note(1_700_000_003_001, deck.0, values, vec![]);
    }
    maker.made
}

/// Field names in Korean for Japanese words, and in Japanese for English words.
fn named() -> Collection {
    let korean = Kind {
        id: 1_700_000_004_001,
        name: "일본어 단어",
        fields: vec!["단어", "읽기", "뜻", "예문"],
        cards: vec![(
            "카드 1",
            "{{단어}}",
            "{{FrontSide}}<hr id=answer>{{읽기}}<br>{{뜻}}<br>{{예문}}",
        )],
    };
    let japanese_names = Kind {
        id: 1_700_000_004_002,
        name: "英単語",
        fields: vec!["単語", "意味", "例文", "音声"],
        cards: vec![(
            "カード1",
            "{{単語}}",
            "{{FrontSide}}<hr id=answer>{{意味}}<br>{{例文}}{{音声}}",
        )],
    };
    let (first, second) = ((1_700_000_004_100, "일본어"), (1_700_000_004_200, "英語"));
    let mut maker = Maker::new(
        "named",
        1_700_400_000_000,
        vec![korean, japanese_names],
        vec![(1, "Default"), first, second],
    );
    for (at, row) in japanese()
        .iter()
        .filter(|row| !row[4].is_empty())
        .enumerate()
    {
        let example = if at % 8 == 7 {
            String::new()
        } else {
            japanese_sentence(row, at)
        };
        let values = vec![text(row[0]), text(row[1]), text(row[4]), example];
        maker.note(1_700_000_004_001, first.0, values, vec!["단어장"]);
    }
    for (at, row) in english().iter().enumerate() {
        let audio = if at % 3 == 2 {
            String::new()
        } else {
            maker.sound("en")
        };
        let values = vec![text(row[0]), text(row[3]), english_sentence(row, at), audio];
        maker.note(1_700_000_004_002, second.0, values, vec!["英語"]);
    }
    maker.made
}

fn basic_kind(id: i64) -> Kind {
    Kind {
        id,
        name: "Basic",
        fields: vec!["Front", "Back"],
        cards: vec![(
            "Card 1",
            "{{Front}}",
            "{{FrontSide}}\n\n<hr id=answer>\n\n{{Back}}",
        )],
    }
}

/// Only a front and a back, with everything in them.
fn basic() -> Collection {
    let deck = (1_700_000_005_100, "Everything");
    let mut maker = Maker::new(
        "basic",
        1_700_500_000_000,
        vec![basic_kind(1_700_000_005_001)],
        vec![(1, "Default"), deck],
    );
    for (at, row) in japanese().iter().enumerate() {
        let sound = if at % 2 == 0 {
            maker.sound("basic")
        } else {
            String::new()
        };
        let mut back = Vec::new();
        if row[0] != row[1] {
            back.push(text(row[1]));
        }
        back.push(format!("<b>{}</b>", row[2]));
        if at % 3 != 0 {
            back.push(format!("<i>{}</i>", japanese_sentence(row, at)));
        }
        let values = vec![
            format!("<div>{}</div>", row[0]),
            format!("{}{sound}", back.join("<br>")),
        ];
        maker.note(1_700_000_005_001, deck.0, values, vec!["mine"]);
    }
    maker.made
}

/// One note type in two decks for two languages.
fn shared() -> Collection {
    let (first, second) = (
        (1_700_000_006_100, "Languages::Japanese"),
        (1_700_000_006_200, "Languages::English"),
    );
    let decks = vec![
        (1, "Default"),
        (1_700_000_006_000, "Languages"),
        first,
        second,
    ];
    let mut maker = Maker::new(
        "shared",
        1_700_600_000_000,
        vec![basic_kind(1_700_000_006_001)],
        decks,
    );
    let (japanese, english) = (japanese(), english());
    for at in 0..japanese.len().max(english.len()) {
        if let Some(row) = japanese.get(at) {
            maker.note(
                1_700_000_006_001,
                first.0,
                vec![text(row[0]), text(row[2])],
                vec![],
            );
        }
        if let Some(row) = english.get(at) {
            maker.note(
                1_700_000_006_001,
                second.0,
                vec![text(row[0]), text(row[2])],
                vec![],
            );
        }
    }
    maker.made
}

/// Reading, hearing and recalling one note, and a card that gives its reading away.
fn sides() -> Collection {
    let back = "{{FrontSide}}<hr id=answer>{{Expression}}<br>{{Reading}}<br>{{Meaning}}{{Audio}}";
    let kind = Kind {
        id: 1_700_000_007_001,
        name: "Vocabulary",
        fields: vec!["Expression", "Reading", "Meaning", "Audio"],
        cards: vec![
            ("Reading", "<div class=jp>{{Expression}}</div>", back),
            ("Listening", "{{Audio}}", back),
            ("Recall", "{{Meaning}}", back),
            (
                "Hinted",
                "{{Expression}}<br><small>{{Reading}}</small>",
                back,
            ),
        ],
    };
    let deck = (1_700_000_007_100, "Words");
    let mut maker = Maker::new(
        "sides",
        1_700_700_000_000,
        vec![kind],
        vec![(1, "Default"), deck, FILTERED],
    );
    for row in &japanese() {
        let audio = maker.sound("word");
        let values = vec![text(row[0]), text(row[1]), text(row[2]), audio];
        maker.note(1_700_000_007_001, deck.0, values, vec!["vocab"]);
    }
    maker.made
}

/// The seven layouts.
pub fn all() -> Vec<Collection> {
    vec![
        sentences(),
        numbered(),
        characters(),
        named(),
        basic(),
        shared(),
        sides(),
    ]
}

pub fn one(name: &str) -> Collection {
    all().into_iter().find(|made| made.name == name).unwrap()
}

/// As many notes with one card each, and as many reviews between them.
pub fn large(notes: usize, reviews: usize) -> Collection {
    let kind = Kind {
        id: 1_700_000_008_001,
        name: "Large",
        fields: vec!["Expression", "Reading", "Meaning"],
        cards: vec![(
            "Card 1",
            "{{Expression}}",
            "{{FrontSide}}<hr id=answer>{{Reading}}<br>{{Meaning}}",
        )],
    };
    let deck = (1_700_000_008_100, "Large");
    let mut maker = Maker::new(
        "large",
        1_600_000_000_000,
        vec![kind],
        vec![(1, "Default"), deck],
    );
    let words = japanese();
    for at in 0..notes {
        let row = &words[at % words.len()];
        // The first of each word is the word. The others are notes of their own about it.
        let (form, meaning) = match at / words.len() {
            0 => (text(row[0]), text(row[2])),
            round => (
                format!("{}の{round}番目の話", row[0]),
                format!("story {round} about {}", row[2]),
            ),
        };
        maker.note(
            1_700_000_008_001,
            deck.0,
            vec![form, text(row[1]), meaning],
            vec![],
        );
    }
    let each = reviews.div_ceil(notes);
    let mut left = reviews;
    for (at, note) in maker.made.notes.iter_mut().enumerate() {
        let count = each.min(left);
        left -= count;
        note.cards[0].reviews = (0..count)
            .map(|step| Review {
                id: START + (step as i64 * 9 + at as i64 % 9) * DAY + at as i64 * 101,
                ease: if (at + step) % 6 == 0 { 1 } else { 3 },
                interval: step as i64 * 9 + 1,
                ms: 2_000 + (at % 50) as i64 * 100,
            })
            .collect();
    }
    maker.made
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn number_field(number: u64, value: u64, out: &mut Vec<u8>) {
    varint(number << 3, out);
    varint(value, out);
}

fn bytes_field(number: u64, value: &[u8], out: &mut Vec<u8>) {
    varint(number << 3 | 2, out);
    varint(value.len() as u64, out);
    out.extend(value);
}

const TABLES: &str = "
    CREATE TABLE col(id integer primary key,crt integer not null,mod integer not null,scm integer not null,ver integer not null,dty integer not null,usn integer not null,ls integer not null,conf text not null,models text not null,decks text not null,dconf text not null,tags text not null);
    CREATE TABLE notes(id integer primary key,guid text not null,mid integer not null,mod integer not null,usn integer not null,tags text not null,flds text not null,sfld integer not null,csum integer not null,flags integer not null,data text not null);
    CREATE TABLE cards(id integer primary key,nid integer not null,did integer not null,ord integer not null,mod integer not null,usn integer not null,type integer not null,queue integer not null,due integer not null,ivl integer not null,factor integer not null,reps integer not null,lapses integer not null,left integer not null,odue integer not null,odid integer not null,flags integer not null,data text not null);
    CREATE TABLE revlog(id integer primary key,cid integer not null,usn integer not null,ease integer not null,ivl integer not null,lastIvl integer not null,factor integer not null,time integer not null,type integer not null);
    CREATE INDEX ix_cards_nid on cards(nid); CREATE INDEX ix_revlog_cid on revlog(cid);";
/// The tables the newer format adds. Their names sort by an order that SQLite does not have.
const NEWER_TABLES: &str = "
    CREATE TABLE fields(ntid integer not null,ord integer not null,name text not null collate unicase,config blob not null,primary key(ntid,ord)) without rowid;
    CREATE UNIQUE INDEX idx_fields_name_ntid ON fields(name,ntid);
    CREATE TABLE templates(ntid integer not null,ord integer not null,name text not null collate unicase,mtime_secs integer not null,usn integer not null,config blob not null,primary key(ntid,ord)) without rowid;
    CREATE UNIQUE INDEX idx_templates_name_ntid ON templates(name,ntid);
    CREATE TABLE notetypes(id integer not null primary key,name text not null collate unicase,mtime_secs integer not null,usn integer not null,config blob not null);
    CREATE UNIQUE INDEX idx_notetypes_name ON notetypes(name);
    CREATE TABLE decks(id integer primary key not null,name text not null collate unicase,mtime_secs integer not null,usn integer not null,common blob not null,kind blob not null);
    CREATE UNIQUE INDEX idx_decks_name ON decks(name);";

impl Collection {
    pub fn reviews(&self) -> usize {
        let cards = self.notes.iter().flat_map(|note| &note.cards);
        cards.map(|card| card.reviews.len()).sum()
    }

    fn write_rows(&self, db: &mut Connection) {
        let tx = db.transaction().unwrap();
        for note in &self.notes {
            let first = Sha1::digest(note.values[0].as_bytes());
            let sum = u32::from_be_bytes(first[..4].try_into().unwrap());
            tx.prepare_cached("INSERT INTO notes VALUES(?1,?2,?3,?4,-1,?5,?6,?7,?8,0,'')")
                .unwrap()
                .execute(params![
                    note.id,
                    format!("g{:x}", note.id),
                    note.kind,
                    note.modified,
                    format!(" {} ", note.tags.join(" ")),
                    note.values.join("\u{1f}"),
                    note.values[0],
                    sum
                ])
                .unwrap();
            for card in &note.cards {
                let (deck, home) = if card.is_filtered {
                    (FILTERED.0, card.deck)
                } else {
                    (card.deck, 0)
                };
                tx.prepare_cached(
                    "INSERT INTO cards VALUES(?1,?2,?3,?4,?5,-1,2,2,100,30,2500,?6,0,0,0,?7,0,'')",
                )
                .unwrap()
                .execute(params![
                    card.id,
                    note.id,
                    deck,
                    card.ord as i64,
                    note.modified,
                    card.reviews.len() as i64,
                    home
                ])
                .unwrap();
                let mut save = tx
                    .prepare_cached("INSERT INTO revlog VALUES(?1,?2,-1,?3,?4,0,2500,?5,1)")
                    .unwrap();
                for review in &card.reviews {
                    save.execute(params![
                        review.id,
                        card.id,
                        review.ease,
                        review.interval,
                        review.ms
                    ])
                    .unwrap();
                }
                // A change by hand is in the log too, and is no answer.
                if let Some(last) = card.reviews.last().filter(|_| card.id % 10 == 1) {
                    save.execute(params![last.id + 500_009, card.id, 0, 10, 0])
                        .unwrap();
                }
            }
        }
        tx.commit().unwrap();
    }

    fn older_database(&self, path: &Path) {
        let mut db = Connection::open(path).unwrap();
        db.execute_batch(TABLES).unwrap();
        let models = self.kinds.iter().map(|kind| {
            let fields = kind.fields.iter().enumerate();
            let fields: Vec<_> = fields.map(|(ord, name)| json!({"name": name, "ord": ord, "font": "Arial", "size": 20})).collect();
            let cards = kind.cards.iter().enumerate();
            let cards: Vec<_> = cards
                .map(|(ord, (name, front, back))| json!({"name": name, "ord": ord, "qfmt": front, "afmt": back}))
                .collect();
            let model = json!({"id": kind.id, "name": kind.name, "type": 0, "flds": fields, "tmpls": cards});
            (kind.id.to_string(), model)
        });
        let models: serde_json::Map<_, _> = models.collect();
        let decks = self.decks.iter().map(|(id, name)| {
            let deck = json!({"id": id, "name": name, "dyn": i32::from(*id == FILTERED.0)});
            (id.to_string(), deck)
        });
        let decks: serde_json::Map<_, _> = decks.collect();
        db.execute(
            "INSERT INTO col VALUES(1,0,0,0,11,0,0,0,'{}',?1,?2,'{}','{}')",
            params![json!(models).to_string(), json!(decks).to_string()],
        )
        .unwrap();
        self.write_rows(&mut db);
    }

    fn newer_database(&self, path: &Path) {
        let mut db = Connection::open(path).unwrap();
        db.create_collation("unicase", |one, other| {
            one.to_lowercase().cmp(&other.to_lowercase())
        })
        .unwrap();
        db.execute_batch(TABLES).unwrap();
        db.execute_batch(NEWER_TABLES).unwrap();
        db.execute(
            "INSERT INTO col VALUES(1,0,0,0,18,0,0,0,'','','','','')",
            [],
        )
        .unwrap();
        for kind in &self.kinds {
            let mut config = Vec::new();
            bytes_field(3, b".card { font-size: 20px }", &mut config);
            db.execute(
                "INSERT INTO notetypes VALUES(?1,?2,0,0,?3)",
                params![kind.id, kind.name, config],
            )
            .unwrap();
            for (ord, name) in kind.fields.iter().enumerate() {
                let mut config = Vec::new();
                bytes_field(3, b"Arial", &mut config);
                number_field(4, 20, &mut config);
                db.execute(
                    "INSERT INTO fields VALUES(?1,?2,?3,?4)",
                    params![kind.id, ord as i64, name, config],
                )
                .unwrap();
            }
            for (ord, (name, front, back)) in kind.cards.iter().enumerate() {
                let mut config = Vec::new();
                bytes_field(1, front.as_bytes(), &mut config);
                bytes_field(2, back.as_bytes(), &mut config);
                db.execute(
                    "INSERT INTO templates VALUES(?1,?2,?3,0,0,?4)",
                    params![kind.id, ord as i64, name, config],
                )
                .unwrap();
            }
        }
        for (id, name) in &self.decks {
            let mut kind = Vec::new();
            bytes_field(if *id == FILTERED.0 { 2 } else { 1 }, &[], &mut kind);
            db.execute(
                "INSERT INTO decks VALUES(?1,?2,0,0,x'',?3)",
                params![id, name.replace("::", "\u{1f}"), kind],
            )
            .unwrap();
        }
        self.write_rows(&mut db);
    }

    /// A package as Anki wrote it for many years.
    pub fn write_older(&self, path: &Path) {
        let staging = tempfile::tempdir().unwrap();
        let file = staging.path().join("collection");
        self.older_database(&file);
        let names: BTreeMap<_, _> = self
            .media
            .keys()
            .enumerate()
            .map(|(at, name)| (at.to_string(), name))
            .collect();
        let mut entries = vec![
            ("collection.anki2".to_owned(), fs::read(&file).unwrap()),
            ("media".to_owned(), json!(names).to_string().into_bytes()),
        ];
        entries.extend(
            self.media
                .values()
                .enumerate()
                .map(|(at, data)| (at.to_string(), data.clone())),
        );
        pack(path, entries);
    }

    /// A package as Anki writes it now, with the placeholder it adds for its older versions.
    pub fn write_newer(&self, path: &Path) {
        let staging = tempfile::tempdir().unwrap();
        let file = staging.path().join("collection");
        self.newer_database(&file);
        let mut list = Vec::new();
        for (name, data) in &self.media {
            let mut entry = Vec::new();
            bytes_field(1, name.as_bytes(), &mut entry);
            number_field(2, data.len() as u64, &mut entry);
            bytes_field(3, &Sha1::digest(data), &mut entry);
            bytes_field(1, &entry, &mut list);
        }
        let packed = |data: &[u8]| zstd::encode_all(data, 0).unwrap();
        let mut entries = vec![
            ("meta".to_owned(), vec![8, 3]),
            ("collection.anki2".to_owned(), placeholder(staging.path())),
            (
                "collection.anki21b".to_owned(),
                packed(&fs::read(&file).unwrap()),
            ),
            ("media".to_owned(), packed(&list)),
        ];
        entries.extend(
            self.media
                .values()
                .enumerate()
                .map(|(at, data)| (at.to_string(), packed(data))),
        );
        pack(path, entries);
    }

    /// Everything a running Anki knows about it, for a stand-in that answers its calls.
    pub fn live(&self) -> Value {
        let deck = |id: i64| self.decks.iter().find(|deck| deck.0 == id).unwrap().1;
        let kind = |id: i64| self.kinds.iter().find(|kind| kind.id == id).unwrap();
        let notes = self.notes.iter().map(|note| {
            let kind = kind(note.kind);
            let fields = kind.fields.iter().zip(&note.values).enumerate();
            let fields: serde_json::Map<_, _> = fields
                .map(|(order, (name, value))| ((*name).to_owned(), json!({"value": value, "order": order})))
                .collect();
            let cards: Vec<_> = note.cards.iter().map(|card| card.id).collect();
            json!({"noteId": note.id, "modelName": kind.name, "tags": note.tags, "mod": note.modified,
                "fields": fields, "cards": cards})
        });
        let cards = self
            .notes
            .iter()
            .flat_map(|note| note.cards.iter().map(move |card| (note, card)));
        let cards = cards.map(|(note, card)| {
            let home = deck(card.deck);
            let reviews = card.reviews.iter();
            let reviews: Vec<_> = reviews
                .map(|one| json!({"id": one.id, "usn": -1, "ease": one.ease, "ivl": one.interval, "lastIvl": 0, "factor": 2500, "time": one.ms, "type": 1}))
                .collect();
            json!({"cardId": card.id, "note": note.id, "ord": card.ord, "modelName": kind(note.kind).name,
                "deckName": if card.is_filtered { FILTERED.1 } else { home }, "home": home, "reviews": reviews})
        });
        // A list, because a map would forget the order of the cards.
        let kinds = self.kinds.iter().map(|kind| {
            let cards: Vec<_> = kind
                .cards
                .iter()
                .map(|(name, front, back)| json!([name, front, back]))
                .collect();
            json!({"id": kind.id, "name": kind.name, "fields": kind.fields, "cards": cards})
        });
        let decks: Vec<_> = self
            .decks
            .iter()
            .map(|(id, name)| json!({"id": id, "name": name}))
            .collect();
        let base64 = &base64::engine::general_purpose::STANDARD;
        let media: BTreeMap<_, _> = self
            .media
            .iter()
            .map(|(name, data)| (name, base64.encode(data)))
            .collect();
        json!({"notes": notes.collect::<Vec<_>>(), "cards": cards.collect::<Vec<_>>(),
            "kinds": kinds.collect::<Vec<_>>(), "decks": decks, "media": media})
    }
}

/// The one note an older Anki finds in a newer package.
fn placeholder(folder: &Path) -> Vec<u8> {
    let path = folder.join("placeholder");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(TABLES).unwrap();
    let models = json!({"1": {"id": 1, "name": "Basic", "type": 0,
        "flds": [{"name": "Front", "ord": 0}, {"name": "Back", "ord": 1}],
        "tmpls": [{"name": "Card 1", "ord": 0, "qfmt": "{{Front}}", "afmt": "{{Back}}"}]}});
    let decks = json!({"1": {"id": 1, "name": "Default", "dyn": 0}});
    db.execute(
        "INSERT INTO col VALUES(1,0,0,0,11,0,0,0,'{}',?1,?2,'{}','{}')",
        params![models.to_string(), decks.to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO notes VALUES(1,'x',1,0,0,'',?1,'',0,0,'')",
        ["This file needs a newer program\u{1f}"],
    )
    .unwrap();
    db.execute(
        "INSERT INTO cards VALUES(1,1,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,'')",
        [],
    )
    .unwrap();
    drop(db);
    fs::read(path).unwrap()
}

pub fn pack(path: &Path, entries: Vec<(String, Vec<u8>)>) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&data).unwrap();
    }
    zip.finish().unwrap();
}

/// Answers the calls of AnkiConnect from what `live` told, for as long as the program runs. What
/// it tells can be changed meanwhile.
pub fn serve(live: Value) -> (String, Arc<Mutex<Value>>) {
    let live = Arc::new(Mutex::new(live));
    let told = Arc::clone(&live);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut reader = BufReader::new(stream.unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let request: Value = serde_json::from_slice(&body).unwrap();
            let body = answer(&mut told.lock().unwrap(), &request);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let stream = reader.get_mut();
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body.as_bytes()).unwrap();
        }
    });
    (address, live)
}

fn listed<'a>(live: &'a Value, list: &str) -> impl Iterator<Item = &'a Value> {
    live[list].as_array().unwrap().iter()
}

fn answer(live: &mut Value, request: &Value) -> String {
    if request["action"] == "addNote" {
        let note = &request["params"]["note"];
        let id = 1_800_000_000_000 + live["added"].as_array().map_or(0, Vec::len) as i64;
        if live["added"].is_null() {
            live["added"] = json!([]);
        }
        live["added"].as_array_mut().unwrap().push(note.clone());
        let (kind, deck) = (&note["modelName"], &note["deckName"]);
        let names = listed(live, "kinds").find(|one| one["name"] == *kind).unwrap()["fields"].clone();
        let fields = names.as_array().unwrap().iter().enumerate().map(|(order, name)| {
            let name = name.as_str().unwrap();
            let value = note["fields"].get(name).cloned().unwrap_or(json!(""));
            (name.to_owned(), json!({"value": value, "order": order}))
        });
        let made = json!({"noteId": id, "modelName": kind, "tags": note["tags"], "mod": id / 1000,
            "fields": Value::Object(fields.collect()), "cards": [id]});
        let card = json!({"cardId": id, "note": id, "ord": 0, "modelName": kind, "deckName": deck,
            "home": deck, "reviews": []});
        live["notes"].as_array_mut().unwrap().push(made);
        live["cards"].as_array_mut().unwrap().push(card);
        return json!({"result": id, "error": null}).to_string();
    }
    // mLearn never asks for this. A stand-in that could not do it would hide that it had.
    if request["action"] == "updateNoteFields" {
        let wanted = &request["params"]["note"];
        let mut notes = live["notes"].as_array_mut().unwrap().iter_mut();
        let note = notes.find(|note| note["noteId"] == wanted["id"]).unwrap();
        for (name, value) in wanted["fields"].as_object().unwrap() {
            note["fields"][name]["value"] = value.clone();
        }
        return json!({"result": null, "error": null}).to_string();
    }
    let live = &*live;
    let wanted = |key: &str| -> BTreeSet<i64> {
        let ids = request["params"][key].as_array().into_iter().flatten();
        ids.filter_map(|id| id.as_i64().or_else(|| id.as_str()?.parse().ok()))
            .collect()
    };
    let named = |list: &str| {
        let all = listed(live, list);
        let all = all.map(|one| (one["name"].as_str().unwrap().to_owned(), one["id"].clone()));
        all.collect::<Vec<_>>().into_iter()
    };
    let result = match request["action"].as_str().unwrap() {
        "version" => json!(6),
        "deckNames" => named("decks").map(|(name, _)| name).collect(),
        "modelNames" => named("kinds").map(|(name, _)| name).collect(),
        "deckNamesAndIds" => Value::Object(named("decks").collect()),
        "modelNamesAndIds" => Value::Object(named("kinds").collect()),
        "modelFieldNames" => {
            let wanted = &request["params"]["modelName"];
            let kind = listed(live, "kinds")
                .find(|kind| kind["name"] == *wanted)
                .unwrap();
            kind["fields"].clone()
        }
        "modelTemplates" => {
            let wanted = &request["params"]["modelName"];
            let kind = listed(live, "kinds")
                .find(|kind| kind["name"] == *wanted)
                .unwrap();
            let cards = kind["cards"].as_array().unwrap().iter();
            // Written by hand, because the order of the cards is the order of the names.
            let cards: Vec<_> = cards
                .map(|card| format!("{}:{}", card[0], json!({"Front": card[1], "Back": card[2]})))
                .collect();
            return format!("{{\"result\":{{{}}},\"error\":null}}", cards.join(","));
        }
        "findNotes" => {
            let found = found_cards(live, request["params"]["query"].as_str().unwrap());
            found
                .map(|card| card["note"].as_i64().unwrap())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        }
        "findCards" => found_cards(live, request["params"]["query"].as_str().unwrap())
            .map(|card| card["cardId"].clone())
            .collect(),
        "notesInfo" => {
            let wanted = wanted("notes");
            listed(live, "notes")
                .filter(|note| wanted.contains(&note["noteId"].as_i64().unwrap()))
                .cloned()
                .collect()
        }
        "cardsInfo" => {
            let wanted = wanted("cards");
            let cards = listed(live, "cards")
                .filter(|card| wanted.contains(&card["cardId"].as_i64().unwrap()));
            cards
                .map(|card| {
                    let mut card = card.clone();
                    let fields = card.as_object_mut().unwrap();
                    fields.remove("home");
                    fields.remove("reviews");
                    card
                })
                .collect()
        }
        "getReviewsOfCards" => {
            let wanted = wanted("cards");
            let cards = listed(live, "cards")
                .filter(|card| wanted.contains(&card["cardId"].as_i64().unwrap()));
            Value::Object(
                cards
                    .map(|card| (card["cardId"].to_string(), card["reviews"].clone()))
                    .collect(),
            )
        }
        "retrieveMediaFile" => {
            let name = request["params"]["filename"].as_str().unwrap();
            live["media"].get(name).cloned().unwrap_or(json!(false))
        }
        other => {
            return json!({"result": null, "error": format!("unsupported action {other}")})
                .to_string();
        }
    };
    json!({"result": result, "error": null}).to_string()
}

/// `deck:"Name"` finds the cards that live there or below, also while a filtered deck holds them.
/// `deck:filtered` finds those a filtered deck holds.
fn found_cards<'a>(live: &'a Value, query: &str) -> impl Iterator<Item = &'a Value> {
    let is_held = query.contains("deck:filtered");
    let deck = query.split('"').nth(1).map(str::to_owned);
    listed(live, "cards").filter(move |card| {
        let held = card["deckName"] == FILTERED.1;
        let is_in = |deck: &String| {
            ["home", "deckName"].iter().any(|key| {
                let name = card[*key].as_str().unwrap();
                name == deck || name.starts_with(&format!("{deck}::"))
            })
        };
        (!is_held || held) && deck.as_ref().is_none_or(is_in)
    })
}
