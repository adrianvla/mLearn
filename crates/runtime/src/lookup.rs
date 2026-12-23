//! Looking up a word, and saying something about one of its links.
use crate::{
    Installed, Runtime,
    exchange_write::now_ms,
    execution::{Cancellation, Failure},
    guest::{LanguageAction, Prepared},
    words::Met,
};
use mlearn_core::{
    LinkState, Tap, TapKind, Word, WordQuery,
    history::{Event, EventId, KnowledgeState, LinkEnd, Said, Say},
    package::Item,
};
use mlearn_storage::{Clock, StorageError};

fn stored(error: StorageError) -> Failure {
    Failure::Operation(error.to_string())
}

impl Runtime {
    fn met(&self, word: &WordQuery) -> Result<Met, Failure> {
        let package = self
            .installed
            .get(&word.package_id)
            .ok_or_else(|| Failure::Operation("Language package unavailable".into()))?;
        if let Some(expected) = &word.expected_revision
            && package.revision()? != *expected
        {
            return Err(Failure::Operation(
                "Language package changed; inspect the current source again".into(),
            ));
        }
        Ok(Met {
            item: word.item.clone(),
            seen: word.seen.clone(),
        })
    }

    pub(super) fn prepare_look_up(
        &self,
        word: &WordQuery,
        cancellation: Cancellation,
    ) -> Result<Prepared, Failure> {
        let action = LanguageAction::LookUp(self.met(word)?);
        self.language_work(&word.package_id, action, cancellation)
    }

    /// What a learner says is kept, also if the screen it was said on closes.
    pub(super) fn prepare_tap(&self, tap: Tap) -> Result<Prepared, Failure> {
        if tap.command_id.is_empty() || tap.command_id.len() > 128 {
            return Err(Failure::Operation("Invalid command identity".into()));
        }
        let met = self.met(&tap.word)?;
        let package = tap.word.package_id.clone();
        let action = LanguageAction::Tap(Box::new(tap), met);
        self.language_work(&package, action, Cancellation::durable())
    }

    pub(super) fn word(&self, package: &Installed, item: &Item) -> Result<Word, Failure> {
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
        let states = self.store.link_states(&links).map_err(stored)?;
        let states = links.into_iter().zip(states);
        Ok(Word {
            package_id: package.manifest.id.clone(),
            package_version: package.manifest.version.clone(),
            package_revision: package.revision()?,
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
    ) -> Result<Word, Failure> {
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
        let make = |stamp| {
            Event::Say(Say {
                stamp,
                at: tap.at.clone(),
                rel: [(manifest.id.clone(), manifest.version.clone())].into(),
                cue: tap.cue.clone(),
                aid: tap.aid.clone(),
                said,
            })
        };
        self.store
            .record_event(&id, at, &[meant], make)
            .map_err(stored)?;
        self.word(package, item)
    }
}

#[cfg(test)]
mod tests {
    use crate::{BundledPlugin, Runtime, RuntimeExecutor, words::tests::tide_plugin};
    use mlearn_language_host::CodePolicy;
    use serde_json::{Value, json};
    use std::path::Path;

    fn open(root: &Path) -> RuntimeExecutor {
        let plugins: Vec<BundledPlugin> = vec![tide_plugin()];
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
        json!({"type": "tap", "tap": {"commandId": command, "word": query("wave"), "link": link,
            "said": said, "at": "inspector", "cue": [], "aid": [], "minutesEast": 60}})
    }

    #[test]
    fn a_tap_is_about_one_link_survives_a_restart_and_counts_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let look = json!({"type": "look_up", "word": query("wave")});
        assert_eq!(send(&app, &look)["word"]["states"], json!([]));

        let (idea, sign) = ("tide:means/wave>idea", "tide:means/wave>sign");
        let known = json!([{"link": idea, "state": "known"}]);
        assert_eq!(
            send(&app, &tap("one", idea, "known"))["word"]["states"],
            known
        );
        drop(app);

        let app = open(folder.path());
        assert_eq!(send(&app, &look)["word"]["states"], known);
        assert_eq!(send(&app, &tap("two", sign, "unknown"))["type"], "word");
        // The first command arrives again. It is not said a second time, after "unknown".
        send(&app, &tap("three", idea, "unknown"));
        let states = send(&app, &tap("one", idea, "known"))["word"]["states"].clone();
        assert_eq!(
            states,
            json!([{"link": idea, "state": "unknown"}, {"link": sign, "state": "unknown"}])
        );
        let states = send(&app, &tap("four", idea, "withdraw"))["word"]["states"].clone();
        assert_eq!(states, json!([{"link": sign, "state": "unknown"}]));
    }

    #[test]
    fn nothing_is_saved_about_a_link_the_word_does_not_have() {
        let folder = tempfile::tempdir().expect("a folder");
        let app = open(folder.path());
        let refused = send(&app, &tap("one", "tide:means/boat>idea", "known"));
        assert_eq!(refused["type"], "error");
        let boat = json!({"type": "look_up", "word": query("boat")});
        assert_eq!(send(&app, &boat)["word"]["states"], json!([]));
    }
}
