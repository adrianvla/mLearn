//! What was in front of the learner, looked up and replayed. It never says what they know.
use crate::{Installed, Runtime, execution::Failure, items::Met};
use mlearn_core::{
    Candidate, MeetingReport, MetThing,
    history::{
        Act, Dot, Event, EventId, LinkEnd, Meeting, Occurrence, Run, Scaffold, ScaffoldKind, Share,
        Shown, ShownScaffold, Span,
    },
    package::{Item, ItemLink},
};
use mlearn_storage::Clock;
use std::{collections::BTreeMap, sync::Arc};

const THINGS: usize = 1_024;
const ACTS: usize = 1_024;

/// The item, the form and sound that were there, and the meaning its colour stood for.
fn dots(package: &Installed, found: &Candidate) -> Vec<Dot> {
    let mut dots = vec![found.item.clone()];
    let item = package.items.at_hand(&Met {
        item: found.item.clone(),
        seen: found.seen.clone(),
        hints: found.hints.clone(),
    });
    let meaning = item.iter().zip(&found.link).find_map(|(item, meant)| {
        let link = item.links.iter().find(|link| link.link == meant.link)?;
        let mut ends = link.ends.values().map(|end| &end.dot);
        ends.find(|dot| item.senses.iter().any(|sense| sense.dot == **dot)).cloned()
    });
    for dot in found.seen.iter().chain(&meaning) {
        if !dots.contains(dot) {
            dots.push(dot.clone());
        }
    }
    dots
}

/// The links that stand for an item, with every end: what its entry shows first.
fn main_links(item: &Item) -> Vec<&ItemLink> {
    let main = |link: &&ItemLink| item.main.values().any(|main| main.link == link.link);
    item.links.iter().filter(main).collect()
}

fn ends<'a>(
    link: &'a ItemLink,
    is: impl Fn(&Shown) -> bool + 'a,
) -> impl Iterator<Item = (LinkEnd, Share)> + 'a {
    let ends = link.ends.iter();
    ends.filter(move |(_, meaning)| meaning.shown.iter().any(&is))
        .map(|(end, _)| {
            let link = link.link.clone();
            let end = end.clone();
            (LinkEnd { link, end }, Share::All)
        })
}

/// The item as it was looked up for this text. Nothing is worked out for a meeting, so an
/// item that is not at hand any more is left out.
fn item_of(package: &Installed, thing: &MetThing) -> Option<Arc<Item>> {
    let found = thing.candidates.first()?;
    package.items.at_hand(&Met {
        item: found.item.clone(),
        seen: found.seen.clone(),
        hints: found.hints.clone(),
    })
}

fn shown(kind: ScaffoldKind, ms: i64, gives: BTreeMap<LinkEnd, Share>) -> Option<ShownScaffold> {
    (!gives.is_empty()).then_some(ShownScaffold {
        ms,
        scaffold: Scaffold { kind, gives },
    })
}

/// What a screen draws around a word, and whether its film spoke it.
#[derive(Default)]
pub(super) struct Around {
    sound: bool,
    meaning: bool,
    heard: bool,
}

/// Nothing else stands there, so a report that says so is refused. Passed over, its help would
/// count as none.
pub(super) fn around(thing: &MetThing) -> Result<Around, Failure> {
    let mut around = Around::default();
    for kind in &thing.scaffolds {
        match kind {
            ScaffoldKind::SoundAbove => around.sound = true,
            ScaffoldKind::MeaningBeside => around.meaning = true,
            ScaffoldKind::SourceSound => around.heard = true,
            ScaffoldKind::Cue
            | ScaffoldKind::Solution
            | ScaffoldKind::SolutionBefore
            | ScaffoldKind::Inspector
            | ScaffoldKind::Source
            | ScaffoldKind::ShownAgain
            | ScaffoldKind::CardFront
            | ScaffoldKind::Package(_)
            | ScaffoldKind::Newer(_) => {
                return Err(Failure::Declined(
                    "This does not stand around a word".into(),
                ));
            }
        }
    }
    Ok(around)
}

/// What was written around these words, and which links that gave away.
pub(super) fn written_around(
    package: &Installed,
    things: &[MetThing],
) -> Result<Vec<ShownScaffold>, Failure> {
    let (mut sounds, mut meanings) = (BTreeMap::new(), BTreeMap::new());
    let mut heard = BTreeMap::new();
    for thing in things {
        let around = around(thing)?;
        if (around.sound || around.heard)
            && let Some(item) = item_of(package, thing)
        {
            let language = package.items.described()?;
            for link in main_links(&item) {
                if around.sound {
                    sounds.extend(ends(link, |shown| language.is_reading(shown)));
                }
                if around.heard {
                    heard.extend(ends(link, |shown| language.is_sound(shown)));
                }
            }
        }
        let found = thing.candidates.first();
        if around.meaning
            && let Some(link) = found.and_then(|found| found.link.clone())
        {
            meanings.insert(link, Share::All);
        }
    }
    let all = [
        shown(ScaffoldKind::SoundAbove, 0, sounds),
        shown(ScaffoldKind::MeaningBeside, 0, meanings),
        shown(ScaffoldKind::SourceSound, 0, heard),
    ];
    Ok(all.into_iter().flatten().collect())
}

/// The open Inspector shows the whole item, every meaning of it.
pub(super) fn inspector(item: &Item, ms: i64) -> Option<ShownScaffold> {
    let gives = item.links.iter().flat_map(|link| ends(link, |_| true)).collect();
    shown(ScaffoldKind::Inspector, ms, gives)
}

/// Everything that showed a part of a word, and what the links of the opened words are.
fn scaffolds(
    package: &Installed,
    meeting: &MeetingReport,
) -> Result<(Vec<ShownScaffold>, Vec<Event>), Failure> {
    let mut all = written_around(package, &meeting.things)?;
    let mut meant = Vec::new();
    let manifest = &package.manifest;
    for act in &meeting.acts {
        let Act::Open { ms, entry } = act else {
            continue;
        };
        let thing = meeting.things.get(*entry);
        let Some(item) = thing.and_then(|thing| item_of(package, thing)) else {
            continue;
        };
        let links = main_links(&item).into_iter();
        meant.extend(links.map(|link| link.definition(&manifest.id, &manifest.version)));
        all.extend(inspector(&item, i64::from(*ms)));
    }
    Ok((all, meant))
}

fn event_of(meeting: &MeetingReport) -> EventId {
    EventId::of("command", &[&meeting.command_id])
}

impl Runtime {
    fn package_met(&self, meeting: &MeetingReport) -> Result<&Installed, Failure> {
        let refused = |why: &str| Failure::Declined(why.into());
        let named = |text: &str, most: usize| !text.is_empty() && text.len() <= most;
        if !named(&meeting.command_id, 128) {
            return Err(refused("A meeting has a command"));
        }
        if !named(&meeting.source.id, 2_048) || meeting.source.revision.len() > 512 {
            return Err(refused("A meeting names its source"));
        }
        if meeting.things.is_empty() || meeting.things.len() > THINGS || meeting.acts.len() > ACTS {
            return Err(refused("A meeting is about some words"));
        }
        for thing in &meeting.things {
            around(thing)?;
        }
        let package = self.installed.get(&meeting.package_id);
        package.ok_or_else(|| refused("This language is not installed"))
    }

    pub(super) fn keep_meeting(&self, meeting: &MeetingReport) -> Result<(), Failure> {
        self.package_met(meeting)?;
        let kept = self.store.keep_meeting(&event_of(meeting), meeting);
        kept.map_err(|error| Failure::Operation(error.to_string()))
    }

    /// One that is refused, such as after its language was removed, stays for the next time and
    /// does not hold up the others.
    pub(super) fn save_kept_meetings(&mut self) -> Result<(), Failure> {
        let kept = self.store.kept_meetings();
        let kept = kept?;
        let mut refused = Ok(());
        for meeting in &kept {
            refused = refused.and(self.meet(meeting));
        }
        refused
    }

    pub(super) fn meet(&mut self, meeting: &MeetingReport) -> Result<(), Failure> {
        let package = self.package_met(meeting)?;
        let (scaffolds, meant) = scaffolds(package, meeting)?;
        let occ = meeting.things.iter().map(|thing| {
            let (dots, cand) = match thing.candidates.as_slice() {
                [found] => (dots(package, found), Vec::new()),
                several => {
                    let each = several.iter().map(|found| dots(package, found));
                    (Vec::new(), each.collect())
                }
            };
            Occurrence {
                dots,
                places: vec![thing.place],
                ch: None,
                when: meeting.played,
                cand,
                of: Vec::new(),
            }
        });
        let occ: Vec<_> = occ.collect();
        let places = meeting.things.iter().map(|thing| thing.place);
        let whole = places.reduce(|one: Span, other| (one.0.min(other.0), one.1.max(other.1)));
        let run = meeting.played.or(whole).map(|source| Run {
            source,
            shown: (0, meeting.shown_ms),
        });
        let rel = [(
            package.manifest.id.clone(),
            package.manifest.version.clone(),
        )]
        .into();
        let id = event_of(meeting);
        let at = Clock {
            t: meeting.began,
            z: meeting.minutes_east,
        };
        let make = |stamp| {
            Event::Meeting(Meeting {
                stamp,
                environment: meeting.environment.into(),
                from: meeting.source.clone(),
                rel,
                writing: meeting.writing.clone(),
                runs: run.into_iter().collect(),
                occ,
                scaffolds,
                acts: meeting.acts.clone(),
                lost: None,
                quiet: None,
            })
        };
        let saved = self.store.record_event(&id, at, &meant, make);
        saved?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{BundledPackage, Runtime, RuntimeExecutor, items::tests::tide_plugin};
    use mlearn_core::history::Dot;
    use mlearn_language_host::CodePolicy;
    use mlearn_storage::ProfileStore;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::path::Path;

    fn open(root: &Path) -> RuntimeExecutor {
        let plugins: Vec<BundledPackage> = vec![tide_plugin()];
        let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, plugins);
        RuntimeExecutor::new(runtime.expect("a profile"))
    }

    fn send(app: &RuntimeExecutor, request: &Value) -> Value {
        serde_json::from_str(&app.execute(&request.to_string())).expect("a reply")
    }

    fn found(sign: &str) -> Value {
        json!({"item": format!("tide:sign/{sign}"), "seen": [],
            "link": format!("tide:means/{sign}>idea")})
    }

    /// Two signs: the first was opened, and the meaning of the second stood beside it.
    fn meeting(command: &str) -> Value {
        json!({"type": "meet", "meeting": {
            "commandId": command, "packageId": "example.tide", "environment": "watch",
            "source": {"id": "film", "revision": "1"}, "began": 1_700_000_000_000_i64,
            "minutesEast": 60, "shownMs": 4_000, "played": [61_000, 64_000],
            "things": [
                {"place": [0, 1], "candidates": [found("wave")], "scaffolds": []},
                {"place": [2, 3], "candidates": [found("boat")], "scaffolds": ["meaning_beside"]},
            ],
            "acts": [{"open": {"ms": 900, "entry": 0}}, {"replay": {"ms": 3_000, "source": [61_000, 64_000]}}],
        }})
    }

    #[test]
    fn a_meeting_is_kept_once_with_its_help_and_changes_no_state() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let query = json!({"packageId": "example.tide", "expectedRevision": null,
            "item": "tide:sign/wave", "seen": []});
        let look = json!({"type": "look_up", "met": query});
        assert_eq!(send(&app, &look)["type"], "item");
        for _ in 0..2 {
            assert_eq!(send(&app, &meeting("one"))["type"], "met");
        }
        drop(app);

        let app = open(folder.path());
        assert_eq!(send(&app, &look)["item"]["states"], json!([]));
        drop(app);
        let path = folder.path().join("profile.sqlite3");
        let store = ProfileStore::open(&path).expect("the profile");
        let seen = |sign: &str| {
            let dot = Dot::parse(&format!("tide:sign/{sign}")).expect("a dot");
            let meetings = store.dot_meetings(&dot).expect("meetings");
            (meetings.met, meetings.opened, meetings.replayed)
        };
        assert_eq!((seen("wave"), seen("boat")), ((1, 1, 1), (1, 0, 1)));
        let db = rusqlite::Connection::open(&path).expect("the file");
        let body: String = db
            .query_row(
                "SELECT body FROM event WHERE body LIKE '%meeting/1%'",
                [],
                |r| r.get(0),
            )
            .expect("one meeting");
        let body: Value = serde_json::from_str(&body).expect("an event");
        let shown = body["scaffolds"].as_array().expect("help");
        let kinds: Vec<_> = shown
            .iter()
            .map(|shown| shown["scaffold"]["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["meaning_beside", "inspector"]);
        assert_eq!(shown[0]["scaffold"]["gives"], json!({"tide:means/boat>idea": "all"}));
        assert_eq!(
            shown[1]["scaffold"]["gives"],
            json!({"tide:means/wave>idea": "all", "tide:means/wave>sign": "all"})
        );
    }

    /// An invented written language that calls the channel of its readings a ring.
    fn ringing_plugin() -> BundledPackage {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = root.join("target/wasm32-unknown-unknown/release/mlearn_example_standin.wasm");
        let code = std::fs::read(path).expect("Run npm run build:plugin before this test");
        let language = json!({"package": "example.bells", "name": "bells", "label": "Bells",
            "words": [["tower", "a high house"]],
            "sounds": {"channel": "ring", "readings": {"tower": "dong"}}});
        let language = language.to_string().into_bytes();
        let artifact = |path: &str, bytes: &[u8]| {
            json!({"path": path, "byteLength": bytes.len(), "sha256": format!("{:x}", Sha256::digest(bytes))})
        };
        let manifest = json!({"id": "example.bells", "version": "1", "abiVersion": 9,
            "capabilities": ["describe", "links", "read", "ask", "check"],
            "code": artifact("standin.wasm", &code),
            "assets": {"language.json": artifact("language.json", &language)}});
        BundledPackage {
            manifest: serde_json::from_value(manifest).expect("a manifest"),
            code,
            assets: [("language.json".to_owned(), language.into())].into(),
        }
    }

    #[test]
    fn a_reading_gives_the_sound_away_whatever_its_package_calls_the_channel() {
        let folder = tempfile::tempdir().expect("a folder");
        let plugins = vec![ringing_plugin()];
        let runtime = Runtime::open(folder.path(), CodePolicy::MobileBundled, None, plugins);
        let app = RuntimeExecutor::new(runtime.expect("a profile"));
        let word = json!({"item": "bells:word/tower", "seen": []});
        let met = json!({"packageId": "example.bells", "expectedRevision": null,
            "item": word["item"], "seen": []});
        assert_eq!(send(&app, &json!({"type": "look_up", "met": met}))["type"], "item");
        let mut met = meeting("bells");
        met["meeting"]["packageId"] = json!("example.bells");
        met["meeting"]["acts"] = json!([]);
        met["meeting"]["things"] = json!([{"place": [0, 5], "candidates": [word],
            "scaffolds": ["sound_above"]}]);
        assert_eq!(send(&app, &met)["type"], "met");
        drop(app);
        let db = rusqlite::Connection::open(folder.path().join("profile.sqlite3")).expect("the file");
        let body: String = db
            .query_row("SELECT body FROM event", [], |row| row.get(0))
            .expect("one meeting");
        let body: Value = serde_json::from_str(&body).expect("an event");
        let given = json!([{"ms": 0, "scaffold": {"kind": "sound_above", "gives": {"bells:read/tower>sound": "all"}}}]);
        assert_eq!(body["scaffolds"], given);
    }

    /// What the one meeting in a profile says was given away, by kind.
    fn given_away(folder: &Path) -> Value {
        let db = rusqlite::Connection::open(folder.join("profile.sqlite3")).expect("the file");
        let sql = "SELECT body->'$.scaffolds' FROM event WHERE body->>'$.k'='meeting/1'";
        let body: Option<String> = db.query_row(sql, [], |row| row.get(0)).expect("one meeting");
        serde_json::from_str(body.as_deref().unwrap_or("[]")).expect("help")
    }

    #[test]
    fn a_film_that_is_heard_gives_the_sound_away_and_never_the_meaning() {
        let folder = tempfile::tempdir().expect("a folder");
        let runtime =
            Runtime::open(folder.path(), CodePolicy::MobileBundled, None, vec![ringing_plugin()]);
        let app = RuntimeExecutor::new(runtime.expect("a profile"));
        // A line on the screen is coloured before anybody hears it, and that looks its words up.
        let look = json!({"packageId": "example.bells", "expectedRevision": null,
            "item": "bells:word/tower", "seen": []});
        assert_eq!(send(&app, &json!({"type": "look_up", "met": look}))["type"], "item");
        let mut met = meeting("heard");
        met["meeting"]["packageId"] = json!("example.bells");
        met["meeting"]["acts"] = json!([]);
        let word = json!({"item": "bells:word/tower", "seen": []});
        met["meeting"]["things"] =
            json!([{"place": [0, 5], "candidates": [word], "scaffolds": ["source_sound"]}]);
        assert_eq!(send(&app, &met)["type"], "met");
        drop(app);
        let given = given_away(folder.path());
        assert_eq!(given[0]["scaffold"]["kind"], "source_sound");
        let ends = given[0]["scaffold"]["gives"].as_object().expect("links");
        assert!(!ends.is_empty() && ends.keys().all(|end| !end.ends_with(">sense")), "{given}");
    }

    #[test]
    fn a_film_gives_nothing_away_of_a_language_without_sound() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let look = json!({"packageId": "example.tide", "expectedRevision": null,
            "item": "tide:sign/wave", "seen": []});
        assert_eq!(send(&app, &json!({"type": "look_up", "met": look}))["type"], "item");
        let mut met = meeting("signed");
        met["meeting"]["acts"] = json!([]);
        met["meeting"]["things"] =
            json!([{"place": [0, 1], "candidates": [found("wave")], "scaffolds": ["source_sound"]}]);
        assert_eq!(send(&app, &met)["type"], "met");
        drop(app);
        assert_eq!(given_away(folder.path()), json!([]));
    }

    #[test]
    fn a_meeting_cut_off_by_the_end_of_the_app_is_saved_once_as_far_as_it_went() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("profile.sqlite3");
        let opened = || {
            let store = ProfileStore::open(&path).expect("the profile");
            let dot = Dot::parse("tide:sign/wave").expect("a dot");
            let meetings = store.dot_meetings(&dot).expect("meetings");
            (meetings.met, meetings.opened)
        };
        let keep = |command: &str, acts: Value| {
            let mut request = meeting(command);
            request["type"] = json!("keep_meeting");
            request["meeting"]["acts"] = acts;
            request
        };
        let app = open(folder.path());
        for request in [
            keep("cut", json!([])),
            keep("cut", json!([{"open": {"ms": 900, "entry": 0}}])),
            keep("ended", json!([])),
            meeting("ended"),
            // Sent before the end, but arriving after it.
            keep("ended", json!([])),
        ] {
            assert_eq!(send(&app, &request)["type"], "met");
        }
        drop(app);
        assert_eq!(opened(), (1, 1), "only what ended is history");

        for _ in 0..2 {
            let app = open(folder.path());
            let rest = json!({"type": "save_kept_meetings"});
            assert_eq!(send(&app, &rest)["type"], "met");
            // The page that was cut off cannot end it a second time.
            assert_eq!(send(&app, &meeting("cut"))["type"], "met");
            drop(app);
            assert_eq!(opened(), (2, 2));
        }
    }

    #[test]
    fn a_meeting_without_words_or_with_an_unknown_language_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        for (field, value) in [
            ("things", json!([])),
            ("things", json!([{"place": [0, 1], "candidates": [found("wave")], "scaffolds": ["picture"]}])),
            ("packageId", json!("not.installed")),
            ("commandId", json!("")),
            ("acts", json!([{"open": {"ms": 1, "entry": 7}}])),
        ] {
            let mut request = meeting("refused");
            request["meeting"][field] = value;
            assert_eq!(send(&app, &request)["type"], "error", "{field}");
        }
    }
}
