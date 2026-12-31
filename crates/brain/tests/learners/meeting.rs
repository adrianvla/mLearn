//! Watching and reading, with hovers and look-ups.
use super::{
    land::dot,
    past::Story,
    pen::{DESK, RELEASE, releases},
    world::Contact,
};
use mlearn_core::{
    Environment,
    history::{
        Act, Meeting, Occurrence, Run, Scaffold, ScaffoldKind, Share, ShownScaffold, Source,
    },
};
use std::collections::BTreeMap;

impl Story<'_> {
    /// Something is watched or read. It teaches a little and proves nothing.
    pub(super) fn meet(&mut self, now: i64) {
        let land = self.person.land.clone();
        let watching = self.dice.chance(0.6);
        let (mut occ, mut acts, mut gives) = (Vec::new(), Vec::new(), BTreeMap::new());
        let known = self.introduced();
        for entry in 0..4 + self.dice.below(8) {
            let thing = self.dice.below((known + 5).min(land.things.len()));
            let spots = &land.things[thing];
            let at = if watching {
                spots[0]
            } else {
                spots[spots.len() / 2]
            };
            let spot = &land.spots[at];
            let from = entry as i64 * 5_000;
            occ.push(Occurrence {
                dots: vec![
                    land.map.links[&spot.link].about.clone(),
                    dot(&spot.link.link.to_string()),
                ],
                places: vec![(from, from + 700)],
                ch: Some(spot.shown.ch.clone()),
                when: None,
                cand: Vec::new(),
                of: Vec::new(),
            });
            let knows = self.dice.chance(self.person.manages(at, now));
            let (easy, hard) = self.person.nature.hovers;
            let ms = from as u32 + 300;
            let hovered = self.dice.chance(if knows { easy } else { hard });
            if hovered {
                let lasted = self.dice.between(150.0, 1500.0) as u32;
                acts.push(Act::Hover { ms, entry, lasted });
            }
            let looked_up = !knows && self.dice.chance(0.25);
            if looked_up {
                acts.push(Act::Open {
                    ms: ms + 900,
                    entry,
                });
            }
            if watching && self.dice.chance(0.5) {
                gives.insert(spot.link.clone(), Share::Part);
            }
            let contact = if looked_up {
                Contact::Shown
            } else {
                Contact::Glimpse
            };
            self.person.contact(at, contact, now + from);
        }
        if self.dice.chance(0.15) {
            acts.push(Act::Replay {
                ms: 21_000,
                source: (5_000, 10_000),
            });
        }
        let end = occ.len() as i64 * 5_000;
        let translation = (!gives.is_empty()).then_some(ShownScaffold {
            ms: 0,
            scaffold: Scaffold {
                kind: ScaffoldKind::MeaningBeside,
                gives,
            },
        });
        let met = Meeting {
            stamp: self.pen.stamp(DESK, now),
            environment: if watching {
                Environment::Watch
            } else {
                Environment::Reader
            }
            .into(),
            from: Source {
                id: format!("work-{}", self.dice.below(12)),
                revision: "1".to_owned(),
            },
            rel: releases(RELEASE),
            writing: None,
            runs: vec![Run {
                source: (0, end),
                shown: (0, end as u32),
            }],
            occ,
            scaffolds: translation.into_iter().collect(),
            acts,
            lost: self.dice.chance(0.1).then(|| "window".to_owned()),
            quiet: Some(self.dice.below(4) as u32),
        };
        self.pen.met(met);
    }
}
