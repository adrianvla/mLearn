//! What went wrong and nobody could act on: one file beside the profile, for whoever repairs mLearn. It is no
//! part of the profile, so no backup, sync, export or event has it.
//!
//! A line never makes anybody wait. If it cannot be written, it is lost and nothing else happens.
use mlearn_core::Failure;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const NAME: &str = "failures.log";
const BYTES: u64 = 1024 * 1024;
/// So many lines wait for the disk. More at once are a flood, and its first lines say enough.
const WAITING: usize = 256;
const SENTENCE_CHARS: usize = 300;

static LAST: AtomicU32 = AtomicU32::new(0);
static PLACE: Mutex<Option<PathBuf>> = Mutex::new(None);
static WRITER: LazyLock<Option<SyncSender<String>>> = LazyLock::new(|| {
    let (lines, waiting) = sync_channel::<String>(WAITING);
    let write = move || {
        for line in waiting {
            let place = PLACE.lock().ok().and_then(|place| place.clone());
            let _lost = place.map(|place| append(&place, &line, BYTES));
        }
    };
    let writer = std::thread::Builder::new().name("log".into()).spawn(write);
    writer.is_ok().then_some(lines)
});

/// From now on the log is beside this profile, and its numbers go on.
pub(crate) fn open(root: &Path) {
    let place = root.join(NAME);
    let text = fs::read_to_string(&place).unwrap_or_default();
    let last = text.lines().rev().find_map(number);
    LAST.fetch_max(last.unwrap_or(0), Ordering::Relaxed);
    if let Ok(mut now) = PLACE.lock() {
        *now = Some(place);
    }
}

fn number(line: &str) -> Option<u32> {
    line.split(' ').nth(1)?.parse().ok()
}

/// Our own mistake, with its sentence in the log.
pub fn logged(kind: &str, sentence: &str) -> Failure {
    Failure::Bug {
        number: numbered(kind, sentence),
    }
}

/// Writes a sentence into the log and returns the number that it stands under. `kind` is a name in the code.
pub(crate) fn numbered(kind: &str, sentence: &str) -> u32 {
    let number = LAST.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let line = format!("{} {number} {kind} {}\n", now(), clean(sentence));
    if cfg!(debug_assertions) {
        eprint!("mLearn failure {line}");
    }
    if let Some(writer) = WRITER.as_ref() {
        let _lost = writer.try_send(line);
    }
    number
}

/// What the learner can act on, while the log keeps what exactly was wrong.
pub(crate) fn because(told: Failure, sentence: &str) -> crate::execution::Failure {
    logged("told", sentence);
    told.into()
}

/// Adds a line. Once the file is too long, its oldest quarter goes.
fn append(place: &Path, line: &str, most: u64) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(place)?;
    file.write_all(line.as_bytes())?;
    if file.metadata()?.len() <= most {
        return Ok(());
    }
    drop(file);
    let text = fs::read(place)?;
    let from = text.len() - usize::try_from(most / 4 * 3).unwrap_or(0);
    let start = text[from..].iter().position(|byte| *byte == b'\n');
    let shorter = place.with_extension("new");
    fs::write(&shorter, &text[start.map_or(from, |at| from + at + 1)..])?;
    fs::rename(shorter, place)
}

/// A sentence without anything that is the learner's. Our own sentences hold nothing of that kind, but the
/// errors of others quote what they stumbled over, and name whole paths and addresses.
fn clean(sentence: &str) -> String {
    let mut clean = String::new();
    let mut rest = sentence;
    while let Some(at) =
        rest.find(|sign: char| "\"`“«/\\".contains(sign) || sign == '\'' || !plain(sign))
    {
        let (before, from) = rest.split_at(at);
        let sign = from.chars().next().unwrap_or(' ');
        let is_open = before
            .chars()
            .next_back()
            .is_none_or(|last| !last.is_alphanumeric());
        let (shown, left) = match sign {
            '"' | '`' => ("…", after(from, sign)),
            '“' => ("…", after(from, '”')),
            '«' => ("…", after(from, '»')),
            '\'' if is_open => ("…", after(from, '\'')),
            '\'' => ("'", &from[1..]),
            // A path or an address goes up to the end of its part of the sentence. Names have spaces.
            '/' | '\\' => {
                let word = before.rfind(' ').map_or(0, |space| space + 1);
                clean.push_str(&before[..word]);
                let (path, left) = from.split_at(from.find(": ").unwrap_or(from.len()));
                let ending = path.rsplit_once('.').map_or("", |(_, ending)| ending);
                let is_ending = (1..=5).contains(&ending.len())
                    && ending.chars().all(|sign| sign.is_ascii_alphanumeric());
                clean.push_str("<place");
                if is_ending && !before[word..].ends_with(':') {
                    clean.push('.');
                    clean.push_str(ending);
                }
                clean.push('>');
                rest = left;
                continue;
            }
            _ => ("…", from.trim_start_matches(|sign| !plain(sign))),
        };
        clean.push_str(before);
        clean.push_str(shown);
        rest = left;
    }
    clean.push_str(rest);
    clean.chars().take(SENTENCE_CHARS).collect()
}

/// Our sentences are English. Any other sign came from somewhere else.
fn plain(sign: char) -> bool {
    matches!(sign, ' '..='~' | '’' | '–' | '…')
}

/// What comes after the closing sign, or nothing if there is none. A quotation can hold its own sign: written
/// as `\"` between quotation marks, and as it is between backticks, where only the last one is sure to close.
fn after(from: &str, close: char) -> &str {
    let mut is_escaped = false;
    let mut signs = from.char_indices().skip(1).filter(|(_, sign)| {
        let closes = *sign == close && !is_escaped;
        is_escaped = *sign == '\\' && !is_escaped;
        closes
    });
    let end = if close == '`' {
        signs.last()
    } else {
        signs.next()
    };
    end.map_or("", |(at, sign)| &from[at + sign.len_utf8()..])
}

/// The moment in UTC, as 2027-01-31T23:59:00Z.
fn now() -> String {
    let passed = SystemTime::now().duration_since(UNIX_EPOCH);
    let seconds = passed.map_or(0, |passed| passed.as_secs());
    moment(seconds)
}

fn moment(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // The calendar repeats every 400 years. A year that begins in March has its odd day at the end.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (date, month) = (
        day - (153 * month + 2) / 5 + 1,
        if month < 10 { month + 3 } else { month - 9 },
    );
    let year = era * 400 + year + u64::from(month <= 2);
    let (hour, minute, second) = (rest / 3_600, rest / 60 % 60, rest % 60);
    format!("{year:04}-{month:02}-{date:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_of_the_learner_stays_in_a_sentence() {
        for (sentence, expected) in [
            ("Missing Review probe result", "Missing Review probe result"),
            (
                "This video's tracks can't be read",
                "This video's tracks can't be read",
            ),
            (
                "invalid type: string \"my secret\", expected u32 at line 1",
                "invalid type: string …, expected u32 at line 1",
            ),
            ("unknown field `my note`", "unknown field …"),
            (
                "No such file: /Users/ada/My first book.epub",
                "No such file: <place.epub>",
            ),
            (
                "/Users/ada/My first book.epub: denied",
                "<place.epub>: denied",
            ),
            ("C:\\Users\\ada\\Diary.txt could not be read", "<place>"),
            (
                "error for url (https://api.test/v1?key=abc)",
                "error for url <place>",
            ),
            ("no entry for 食べる here", "no entry for … here"),
            ("Said 'my answer' twice", "Said … twice"),
            ("open \"never closed", "open …"),
        ] {
            assert_eq!(clean(sentence), expected, "{sentence}");
        }
        assert_eq!(clean(&"x".repeat(5_000)).len(), SENTENCE_CHARS);
    }

    /// The learner's words are English or German here, so only the quotation tells them apart from ours.
    #[test]
    fn what_others_quote_is_gone_whatever_stands_in_it() {
        let words = r#"Lakritz "and" \ it's `so` Lakritz"#;
        let json = serde_json::json!({ "note": words }).to_string();
        let number = serde_json::from_str::<std::collections::BTreeMap<String, u32>>(&json);
        #[derive(Debug, serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Empty {}
        let named = serde_json::json!({ words: 1 }).to_string();
        let field = serde_json::from_str::<Empty>(&named);
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE VIRTUAL TABLE found USING fts5(words); CREATE TABLE one(word UNIQUE)",
        )
        .unwrap();
        db.execute("INSERT INTO one VALUES(?1)", [words]).unwrap();
        let twice = db.execute("INSERT INTO one VALUES(?1)", [words]);
        let sought = db.query_row("SELECT * FROM found WHERE found MATCH ?1", [words], |_| {
            Ok(())
        });
        for error in [
            number.unwrap_err().to_string(),
            field.unwrap_err().to_string(),
            twice.unwrap_err().to_string(),
            sought.unwrap_err().to_string(),
        ] {
            assert!(
                !clean(&error).contains("Lakritz"),
                "{error} -> {}",
                clean(&error)
            );
            assert!(
                !clean(&error).contains("so"),
                "{error} -> {}",
                clean(&error)
            );
        }
    }

    #[test]
    fn the_oldest_lines_go_first_and_whole() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join(NAME);
        for at in 0..200 {
            append(&place, &format!("time {at} kind sentence\n"), 1_000).unwrap();
        }
        let text = fs::read_to_string(&place).unwrap();
        assert!(text.len() <= 1_000);
        let numbers: Vec<_> = text.lines().map(|line| number(line).unwrap()).collect();
        assert_eq!(numbers.last(), Some(&199));
        assert!(
            numbers.windows(2).all(|two| two[1] == two[0] + 1),
            "{numbers:?}"
        );
    }

    #[test]
    fn a_place_that_cannot_be_written_loses_the_line_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        assert!(append(&folder.path().join("gone").join(NAME), "a line\n", BYTES).is_err());
        open(&folder.path().join("gone"));
        assert!(matches!(
            logged("test", "nobody waits for this"),
            Failure::Bug { .. }
        ));
    }

    #[test]
    fn a_moment_is_written_as_a_date() {
        assert_eq!(moment(0), "1970-01-01T00:00:00Z");
        assert_eq!(moment(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(moment(1_798_761_599), "2026-12-31T23:59:59Z");
    }
}
