//! Looking up a word, and saying something about one of its links.
use crate::{
    Installed, Runtime,
    exchange_write::now_ms,
    execution::{Cancellation, Failure},
    guest::{LanguageAction, LanguageWork, Prepared},
    items::Met,
    meet::{around, inspector, written_around},
};
use mlearn_core::{
    Failure as Told, KnownItem, LinkState, MetItem, RelatedBridge, RelatedPage, RelatedQuery, Tap,
    TapKind,
    history::{Event, EventId, KnowledgeState, LinkEnd, Said, Say, Standing},
    package::{Item, LinksRequest},
};
use mlearn_storage::Clock;
use std::sync::Arc;

/// An item with the ones near it, before anything is known about the learner.
pub(super) struct Near {
    item: Arc<Item>,
    others: Vec<Item>,
    bridges: Vec<RelatedBridge>,
    next: Option<String>,
}

impl LanguageWork {
    pub(super) fn near(&self, met: &Met, after: Option<&String>) -> Result<Near, Failure> {
        let item = self.items(std::slice::from_ref(met))?.remove(0);
        let language = self.language()?;
        let request = LinksRequest::Around {
            item: item.item.clone(),
            after: after.cloned(),
        };
        let page = self.links(&language, &request)?;
        let label = |kind: &str| {
            let declared = language.bridges.iter().find(|bridge| bridge.id == kind);
            declared.map_or_else(String::new, |bridge| bridge.label.clone())
        };
        let bridges = page.bridges.into_iter().map(|bridge| RelatedBridge {
            label: label(&bridge.kind),
            from: bridge.from,
            to: bridge.to,
        });
        Ok(Near {
            item,
            bridges: bridges.collect(),
            others: page.items,
            next: page.next,
        })
    }
}

impl Runtime {
    fn met(&self, met: &MetItem) -> Result<Met, Failure> {
        let package = self
            .installed
            .get(&met.package_id)
            .ok_or(Told::NO_PACKAGE)?;
        if let Some(expected) = &met.expected_revision
            && package.revision()? != *expected
        {
            return Err(Told::PACKAGE_CHANGED.into());
        }
        Met::from_outside(met.item.clone(), met.seen.clone(), met.hints.clone())
    }

    pub(super) fn prepare_look_up(
        &self,
        met: &MetItem,
        cancellation: Cancellation,
    ) -> Result<Prepared, Failure> {
        let action = LanguageAction::LookUp(self.met(met)?);
        self.language_work(&met.package_id, action, cancellation)
    }

    /// What a learner says is kept, also if the screen it was said on closes.
    pub(super) fn prepare_tap(&self, tap: Tap) -> Result<Prepared, Failure> {
        if tap.command_id.is_empty() || tap.command_id.len() > 128 {
            return Err(Failure::Operation("Invalid command identity".into()));
        }
        around(&tap.thing)?;
        let mut met = vec![self.met(&tap.met)?];
        if let Some(found) = tap.thing.candidates.first().cloned() {
            met.push(Met::from_outside(found.item, found.seen, found.hints)?);
        }
        let package = tap.met.package_id.clone();
        let action = LanguageAction::Tap(Box::new(tap), met);
        self.language_work(&package, action, Cancellation::durable())
    }

    pub(super) fn prepare_related(
        &self,
        query: RelatedQuery,
        cancellation: Cancellation,
    ) -> Result<Prepared, Failure> {
        let place = |after: &String| !after.is_empty() && after.len() <= 512;
        if !query.after.as_ref().is_none_or(place) {
            return Err(Failure::Operation("Invalid place in a list".into()));
        }
        let action = LanguageAction::Related(self.met(&query.met)?, query.after);
        self.language_work(&query.met.package_id, action, cancellation)
    }

    pub(super) fn complete_related(
        &self,
        package: &Installed,
        near: &Near,
    ) -> Result<RelatedPage, Failure> {
        let related = near
            .others
            .iter()
            .map(|item| self.known_item(package, item));
        Ok(RelatedPage {
            center: self.known_item(package, &near.item)?,
            related: related.collect::<Result<_, _>>()?,
            bridges: near.bridges.clone(),
            next: near.next.clone(),
        })
    }

    pub(super) fn known_item(
        &self,
        package: &Installed,
        item: &Item,
    ) -> Result<KnownItem, Failure> {
        let links: Vec<_> = item
            .links
            .iter()
            .flat_map(|link| {
                link.ends.keys().map(|end| LinkEnd {
                    link: link.link.clone(),
                    end: end.clone(),
                })
            })
            .collect();
        let standings = self.store.standings(&links).map_err(Failure::from)?;
        let said = links.iter().zip(&standings);
        let said = said.filter(|(_, standing)| standing.is_said());
        let said = said.map(|(link, _)| link.clone()).collect();
        let states = standings.iter().map(Standing::state);
        let states = links.into_iter().zip(states);
        let language = package.items.described()?;
        let meant = item.senses.iter();
        let meant = meant.map(|sense| item.meant_by(&sense.dot, language));
        Ok(KnownItem {
            said,
            meant: meant.collect(),
            package_id: package.manifest.id.clone(),
            package_version: package.manifest.version.clone(),
            package_revision: package.revision()?,
            sounds: item.sounds(language),
            item: item.clone(),
            states: states
                .filter(|(_, state)| *state != KnowledgeState::Untracked)
                .map(|(link, state)| LinkState { link, state })
                .collect(),
        })
    }

    pub(super) fn complete_tap(
        &mut self,
        tap: &Tap,
        package: &Installed,
        item: &Item,
    ) -> Result<KnownItem, Failure> {
        let link = item
            .links
            .iter()
            .find(|link| link.link == tap.link.link && link.ends.contains_key(&tap.link.end))
            .ok_or_else(|| Failure::Operation("This word has no such link".into()))?;
        let manifest = &package.manifest;
        let meant = link.definition(&manifest.id, &manifest.version);
        let on = tap.link.clone();
        let said = match tap.said {
            TapKind::Known => Said::Known(on),
            TapKind::Unknown => Said::Unknown(on),
            TapKind::Withdraw => Said::Withdraw(on),
            TapKind::Wrong => Said::Wrong(on),
        };
        let id = EventId::of("command", &[&tap.command_id]);
        let at = Clock {
            t: now_ms(),
            z: tap.minutes_east,
        };
        let mut scaffolds = written_around(package, std::slice::from_ref(&tap.thing))?;
        scaffolds.extend(inspector(item, 0));
        let make = |stamp| {
            Event::Say(Say {
                stamp,
                environment: tap.environment.into(),
                rel: [(manifest.id.clone(), manifest.version.clone())].into(),
                cue: tap.cue.clone(),
                scaffolds,
                said,
            })
        };
        self.store
            .record_event(&id, at, &[meant], make)
            .map_err(Failure::from)?;
        self.known_item(package, item)
    }
}

#[cfg(test)]
mod tests {
    use crate::{BundledPackage, Runtime, RuntimeExecutor, items::tests::tide_plugin};
    use mlearn_language_host::CodePolicy;
    use serde_json::{Value, json};
    use std::path::Path;

    fn open(root: &Path) -> RuntimeExecutor {
        let plugins: Vec<BundledPackage> = vec![tide_plugin()];
        let runtime = Runtime::open(root, CodePolicy::MobileBundled, None, plugins);
        RuntimeExecutor::new(runtime.expect("a profile"))
    }

    fn send(app: &RuntimeExecutor, request: &Value) -> Value {
        serde_json::from_str(&app.execute(&request.to_string())).expect("a reply")
    }

    fn query(sign: &str) -> Value {
        json!({"packageId": "example.tide", "expectedRevision": null,
            "item": format!("tide:sign/{sign}"), "seen": []})
    }

    fn tap(command: &str, link: &str, said: &str) -> Value {
        json!({"type": "tap", "tap": {"commandId": command, "met": query("wave"), "link": link,
            "said": said, "environment": "watch", "cue": [], "minutesEast": 60,
            "thing": {"place": [0, 1], "scaffolds": [],
                "candidates": [{"item": "tide:sign/wave", "seen": [], "link": "tide:means/wave>idea"}]}}})
    }

    #[test]
    fn a_tap_says_where_it_was_made_and_what_stood_around_the_word_it_was_opened_from() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let wave = "tide:means/wave>idea";
        let mut made = tap("one", wave, "known");
        made["tap"]["thing"]["candidates"][0]["item"] = json!("tide:sign/boat");
        made["tap"]["thing"]["candidates"][0]["link"] = json!("tide:means/boat>idea");
        made["tap"]["thing"]["scaffolds"] = json!(["meaning_beside"]);
        assert_eq!(send(&app, &made)["type"], "item");
        for environment in ["", "ferry"] {
            let mut nowhere = tap("nowhere", wave, "unknown");
            nowhere["tap"]["environment"] = json!(environment);
            assert_eq!(send(&app, &nowhere)["type"], "error");
        }
        for kind in ["picture", "inspector"] {
            let mut beside = tap("beside", wave, "unknown");
            beside["tap"]["thing"]["scaffolds"] = json!([kind]);
            assert_eq!(send(&app, &beside)["type"], "error", "{kind}");
        }
        drop(app);
        let db = rusqlite::Connection::open(folder.path().join("profile.sqlite3")).expect("a file");
        let said = "SELECT body FROM event WHERE body LIKE '%say/1%'";
        let body: String = db.query_row(said, [], |row| row.get(0)).expect("one tap");
        let body: Value = serde_json::from_str(&body).expect("an event");
        assert_eq!(body["environment"], "watch");
        assert_eq!(
            body["scaffolds"],
            json!([
                {"ms": 0, "scaffold": {"kind": "meaning_beside", "gives": {"tide:means/boat>idea": "all"}}},
                {"ms": 0, "scaffold": {"kind": "inspector",
                    "gives": {"tide:means/wave>idea": "all", "tide:means/wave>sign": "all"}}}
            ])
        );
    }

    #[test]
    fn a_tap_is_about_one_link_survives_a_restart_and_counts_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let look = json!({"type": "look_up", "met": query("wave")});
        assert_eq!(send(&app, &look)["item"]["states"], json!([]));

        let (idea, sign) = ("tide:means/wave>idea", "tide:means/wave>sign");
        let known = json!([{"link": idea, "state": "known"}]);
        assert_eq!(
            send(&app, &tap("one", idea, "known"))["item"]["states"],
            known
        );
        drop(app);

        let app = open(folder.path());
        assert_eq!(send(&app, &look)["item"]["states"], known);
        assert_eq!(send(&app, &tap("two", sign, "unknown"))["type"], "item");
        // The first command arrives again. It is not said a second time, after "unknown".
        send(&app, &tap("three", idea, "unknown"));
        let states = send(&app, &tap("one", idea, "known"))["item"]["states"].clone();
        assert_eq!(
            states,
            json!([{"link": idea, "state": "unknown"}, {"link": sign, "state": "unknown"}])
        );
        let states = send(&app, &tap("four", idea, "withdraw"))["item"]["states"].clone();
        assert_eq!(states, json!([{"link": sign, "state": "unknown"}]));
    }

    #[test]
    fn a_sign_without_sound_is_given_no_voice() {
        let folder = tempfile::tempdir().expect("a folder");
        let look = json!({"type": "look_up", "met": query("wave")});
        let sounds = send(&open(folder.path()), &look)["item"]["sounds"].clone();
        assert_eq!(
            sounds,
            json!({"shown": null, "reading": null, "spoken": null})
        );
    }

    #[test]
    fn what_is_near_an_item_shows_its_own_state() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        send(&app, &tap("one", "tide:means/wave>sign", "known"));
        let near = |sign: &str| {
            let query = json!({"met": query(sign), "after": null});
            send(&app, &json!({"type": "related", "query": query}))["page"].clone()
        };
        let boat = near("boat");
        assert_eq!(boat["center"]["states"], json!([]));
        assert_eq!(boat["related"][0]["item"]["item"], "tide:sign/wave");
        assert_eq!(boat["related"][0]["states"][0]["state"], "known");
        let bridge = json!({"label": "One is made around the other",
            "from": "tide:means/boat>sign", "to": "tide:means/wave>sign"});
        assert_eq!(boat["bridges"], json!([bridge]));
        assert_eq!(near("still")["related"], json!([]));
    }

    #[test]
    fn a_link_with_a_new_name_keeps_the_history_of_its_old_one() {
        use mlearn_core::{
            Environment,
            history::{Event, EventId, LinkEnd, Said, Say},
        };
        let folder = tempfile::tempdir().expect("a folder");
        drop(open(folder.path()));
        let path = folder.path().join("profile.sqlite3");
        let mut store = mlearn_storage::ProfileStore::open(&path).expect("the profile");
        let before = LinkEnd::parse("tide:means/calm>idea").expect("a link");
        let said = |stamp| {
            Event::Say(Say {
                stamp,
                environment: Environment::Reader.into(),
                rel: [("example.tide".into(), "0".into())].into(),
                cue: Vec::new(),
                scaffolds: Vec::new(),
                said: Said::Known(before.clone()),
            })
        };
        let at = mlearn_storage::Clock {
            t: 1_700_000_000_000,
            z: 0,
        };
        let id = EventId::of("test", &["before"]);
        store.record_event(&id, at, &[], said).expect("saved");
        drop(store);
        let app = open(folder.path());
        let look = json!({"type": "look_up", "met": query("still")});
        let known = json!([{"link": "tide:means/still>idea", "state": "known"}]);
        assert_eq!(send(&app, &look)["item"]["states"], known);
    }

    #[test]
    fn a_word_from_outside_is_bounded_before_its_package_sees_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let look = json!({"type": "look_up", "met": query("wave")});
        let revision = send(&app, &look)["item"]["packageRevision"].clone();
        let answers = |item: &str, seen: Vec<String>, hints: Vec<String>| {
            let word = json!({"item": item, "seen": seen, "hints": hints, "link": null});
            let met = json!({"packageId": "example.tide", "expectedRevision": null,
                "item": item, "seen": seen, "hints": hints});
            [
                json!({"type": "item_summaries", "packageId": "example.tide",
                    "packageRevision": revision, "words": [word]}),
                json!({"type": "look_up", "met": met}),
            ]
            .map(|request| send(&app, &request)["type"].clone())
        };
        let wave = "tide:sign/wave";
        let dots = |count: usize| (0..count).map(|n| format!("tide:form/{n}")).collect();
        let hints = |count: usize, bytes: usize| vec!["h".repeat(bytes); count];
        let refused = ["error", "error"];
        assert_eq!(
            answers(wave, dots(16), hints(16, 1_024)),
            ["item_summaries", "item"]
        );
        assert_eq!(answers("", vec![], vec![]), refused);
        assert_eq!(answers(&"w".repeat(513), vec![], vec![]), refused);
        assert_eq!(answers(wave, vec!["w".repeat(513)], vec![]), refused);
        assert_eq!(answers(wave, dots(17), vec![]), refused);
        assert_eq!(answers(wave, vec![], hints(17, 1)), refused);
        assert_eq!(answers(wave, vec![], hints(1, 1_025)), refused);
    }

    #[test]
    fn nothing_is_saved_about_a_link_the_word_does_not_have() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let refused = send(&app, &tap("one", "tide:means/boat>idea", "known"));
        assert_eq!(refused["type"], "error");
        let boat = json!({"type": "look_up", "met": query("boat")});
        assert_eq!(send(&app, &boat)["item"]["states"], json!([]));
    }
}
