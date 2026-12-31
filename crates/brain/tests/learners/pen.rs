//! Writes events down: running numbers, names, and definitions the first time they are needed.
use super::land::{Land, dot};
use mlearn_core::{
    Environment,
    history::{
        Answer, Change, Def, Edit, EndMeaning, Event, EventId, Import, LinkEnd, Meeting, Origin,
        Record, Said, Say, Shown, Stamp,
    },
};
use std::collections::{BTreeMap, HashSet};

pub const PHONE: usize = 0;
pub const DESK: usize = 1;
const DEVICES: [&str; 2] = ["phone-a", "desk-b"];
pub const RELEASE: &str = "2";
pub const OLD_RELEASE: &str = "1";

#[derive(Default)]
pub struct Pen {
    counts: [u64; 2],
    imported: u64,
    defined: HashSet<usize>,
    pub written: Vec<Record>,
}

impl Pen {
    pub fn stamp(&mut self, device: usize, now: i64) -> Stamp {
        self.counts[device] += 1;
        Stamp {
            by: DEVICES[device].to_owned(),
            c: self.counts[device],
            t: now,
            z: 60,
            w: BTreeMap::new(),
        }
    }

    pub fn import(&mut self, now: i64) -> Origin {
        self.imported += 1;
        Origin::Import(Import {
            key: format!("card-{}", self.imported),
            t: now,
            read: None,
        })
    }

    pub fn record(event: Event) -> Record {
        let id = match &event {
            Event::Answer(Answer {
                origin: Origin::Import(import),
                ..
            }) => EventId::of("import", &[&import.key]),
            Event::Def(def) => EventId::of("def", &[&def.pkg, &def.rel, def.link.as_str()]),
            _ => {
                let stamp = event
                    .stamp()
                    .expect("only imports and definitions have none");
                EventId::of("event", &[&stamp.by, &stamp.c.to_string()])
            }
        };
        Record { id, event }
    }

    pub fn write(&mut self, event: Event) -> EventId {
        let record = Self::record(event);
        let id = record.id.clone();
        self.written.push(record);
        id
    }

    pub fn met(&mut self, met: Meeting) {
        self.write(Event::Meeting(met));
    }

    pub fn say(&mut self, now: i64, said: Said) {
        let say = Say {
            stamp: self.stamp(PHONE, now),
            environment: Environment::Review.into(),
            rel: releases(RELEASE),
            cue: Vec::new(),
            scaffolds: Vec::new(),
            said,
        };
        self.write(Event::Say(say));
    }

    pub fn edit(&mut self, now: i64, of: EventId, change: Change) {
        let stamp = self.stamp(PHONE, now);
        self.write(Event::Edit(Edit { stamp, of, change }));
    }

    /// What the links of an answer look like, once each.
    pub fn define<'a>(&mut self, land: &Land, links: impl IntoIterator<Item = &'a LinkEnd>) {
        for at in links.into_iter().filter_map(|link| land.find(link)) {
            let link = &land.spots[at].link.link;
            let of_thing = &land.things[land.spots[at].thing];
            let same = |at: &&usize| land.spots[**at].link.link == *link;
            let first = of_thing.iter().find(same).copied().unwrap_or(at);
            if !self.defined.insert(first) {
                continue;
            }
            let about = &land.map.links[&land.spots[at].link].about;
            let cue = Shown {
                ch: "prompt".to_owned(),
                v: link.to_string(),
                span: None,
                writing: None,
            };
            let asked = of_thing.iter().filter(same).map(|&at| &land.spots[at]);
            let mut ends: BTreeMap<_, _> = asked
                .map(|spot| {
                    let meaning = EndMeaning {
                        dot: dot(&format!("{about}.{}", spot.link.end)),
                        shown: vec![spot.shown.clone()],
                    };
                    (spot.link.end.clone(), meaning)
                })
                .collect();
            let cue = EndMeaning {
                dot: dot(&format!("{about}.cue")),
                shown: vec![cue],
            };
            ends.insert(super::land::end("x>cue").end, cue);
            self.write(Event::Def(Def {
                pkg: "made-up".to_owned(),
                rel: RELEASE.to_owned(),
                link: link.clone(),
                kind: "link".to_owned(),
                ends,
                place: None,
            }));
        }
    }
}

pub fn releases(release: &str) -> BTreeMap<String, String> {
    [("made-up".to_owned(), release.to_owned())].into()
}
