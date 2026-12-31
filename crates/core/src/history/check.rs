//! The one check every event passes, whether made here, imported or received.
use super::{
    Act, Answer, Change, Choice, Def, END_OF_TIME, Edit, Event, MAX_EVENT_BYTES, Meeting, Origin,
    Pick, Refused, Response, Said, Say, ScaffoldKind, Shown, ShownScaffold, Stamp, Understood,
};
use serde_json::Value;
use std::collections::BTreeSet;

type Checked = Result<(), Refused>;

fn want(ok: bool, rule: &'static str) -> Checked {
    if ok { Ok(()) } else { Err(Refused::Rule(rule)) }
}

fn has_null(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.iter().any(has_null),
        Value::Object(fields) => fields.values().any(has_null),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

impl Event {
    /// Reads the exact text of an event, from any source.
    pub fn parse(raw: &str) -> Result<Self, Refused> {
        if raw.len() > MAX_EVENT_BYTES {
            return Err(Refused::TooLarge);
        }
        let malformed = |error: serde_json::Error| Refused::Malformed(error.to_string());
        if has_null(&serde_json::from_str(raw).map_err(malformed)?) {
            return Err(Refused::Null);
        }
        let event: Self = serde_json::from_str(raw).map_err(malformed)?;
        event.check()?;
        Ok(event)
    }

    /// Reads back the text of an event that passed the check when it was stored.
    pub fn reread(raw: &str) -> Result<Self, Refused> {
        serde_json::from_str(raw).map_err(|error| Refused::Malformed(error.to_string()))
    }

    /// The text to store. It is never written again.
    pub fn to_text(&self) -> Result<String, Refused> {
        self.check()?;
        let malformed = |error: serde_json::Error| Refused::Malformed(error.to_string());
        // Only what can be read again may be stored.
        if has_null(&serde_json::to_value(self).map_err(malformed)?) {
            return Err(Refused::Null);
        }
        let raw = serde_json::to_string(self).map_err(malformed)?;
        if raw.len() > MAX_EVENT_BYTES {
            return Err(Refused::TooLarge);
        }
        Ok(raw)
    }

    pub fn check(&self) -> Checked {
        if let Some(stamp) = self.stamp() {
            check_stamp(stamp, self)?;
        }
        match self {
            Self::Answer(answer) => answer.check(),
            Self::Meeting(met) => met.check(),
            Self::Say(say) => say.check(),
            Self::Edit(edit) => edit.check(),
            Self::Pick(pick) => pick.check(),
            Self::Sync(sync) => want(!sync.peer.is_empty(), "a sync names the other device"),
            Self::Def(def) => def.check(),
        }
    }
}

fn check_stamp(stamp: &Stamp, event: &Event) -> Checked {
    want(!stamp.by.is_empty(), "an event names its installation")?;
    want((0..END_OF_TIME).contains(&stamp.t), "no such date")?;
    if stamp.w.is_empty() {
        return Ok(());
    }
    let places: BTreeSet<_> = event.places().into_iter().collect();
    want(
        stamp
            .w
            .iter()
            .all(|(place, at)| places.contains(place) && *at > stamp.t && *at < END_OF_TIME * 2),
        "a later moment belongs to a place of this event and is later than its time",
    )
}

fn check_shown(shown: &Shown) -> Checked {
    want(
        !shown.ch.is_empty() && !shown.v.is_empty(),
        "something shown has a channel and content",
    )?;
    want(
        shown.span.is_none_or(|(from, to)| from <= to),
        "a stretch runs backwards",
    )
}

fn check_scaffolds(shown: &[ShownScaffold]) -> Checked {
    let is_named = |shown: &ShownScaffold| match &shown.scaffold.kind {
        ScaffoldKind::Package(name) => !name.is_empty(),
        _ => true,
    };
    want(shown.iter().all(is_named), "a scaffold has a name")
}

fn check_response(response: &Response) -> Checked {
    match response {
        Response::Made(made) => made.iter().try_for_each(check_shown),
        Response::Chose { options, chosen } => {
            want(!options.is_empty(), "a choice has options")?;
            let count = u32::try_from(options.len()).unwrap_or(u32::MAX);
            want(chosen.is_none_or(|n| n.get() <= count), "no such option")?;
            options
                .iter()
                .map(|Choice { shown, .. }| shown)
                .try_for_each(check_shown)
        }
    }
}

impl Answer {
    fn check(&self) -> Checked {
        match &self.origin {
            Origin::Device(_) => want(
                self.scaffolds.is_some(),
                "an answer says what help there was",
            )?,
            Origin::Import(import) => {
                want(!import.key.is_empty(), "an import names its record")?;
                want((0..END_OF_TIME).contains(&import.t), "no such date")?;
                let is_named = |read: &Understood| (1..=64).contains(&read.by.len());
                want(
                    import.read.as_ref().is_none_or(is_named),
                    "a reading has a short name",
                )?;
            }
        }
        want(
            self.environment.is_named(),
            "an answer says where it happened",
        )?;
        want(
            self.parts.is_empty() || !self.rel.is_empty(),
            "an answer names its packages",
        )?;
        want(
            self.task.as_ref().is_some_and(|task| !task.is_empty())
                || (self.task.is_none() && self.parts.iter().all(|part| part.free)),
            "a question needs its task",
        )?;
        self.cue.iter().try_for_each(check_shown)?;
        check_scaffolds(self.scaffolds.as_deref().unwrap_or_default())?;
        self.resp.iter().try_for_each(check_response)?;
        want(
            self.ms
                .as_ref()
                .is_none_or(|ms| ms.submitted.is_none_or(|end| end >= ms.answered)),
            "submitted before it was answered",
        )?;
        let away = self.away.as_deref().unwrap_or_default();
        want(
            away.iter().all(|(from, to)| from <= to),
            "a pause runs backwards",
        )?;
        self.parts.iter().try_for_each(|part| {
            part.need.check()?;
            part.resp.iter().try_for_each(check_response)
        })
    }
}

impl Meeting {
    fn check(&self) -> Checked {
        want(
            self.environment.is_named() && !self.from.id.is_empty(),
            "a meeting names its source",
        )?;
        check_scaffolds(&self.scaffolds)?;
        want(
            self.runs
                .iter()
                .all(|run| run.source.0 <= run.source.1 && run.shown.0 <= run.shown.1),
            "a stretch runs backwards",
        )?;
        for (at, entry) in self.occ.iter().enumerate() {
            let named = !entry.dots.is_empty()
                || (!entry.cand.is_empty() && entry.cand.iter().all(|dots| !dots.is_empty()));
            want(named, "an entry names what was there")?;
            want(!entry.places.is_empty(), "an entry has a place")?;
            let spans = entry.places.iter().chain(&entry.when);
            want(
                spans.clone().all(|(from, to)| from <= to),
                "a stretch runs backwards",
            )?;
            let built = entry
                .of
                .iter()
                .all(|&part| part < self.occ.len() && part != at);
            want(
                built,
                "an entry is built from other entries of this meeting",
            )?;
        }
        want(
            self.is_free_of_circles(),
            "entries are built from each other in a circle",
        )?;
        want(
            self.acts.iter().all(|act| match act {
                Act::Open { entry, .. } | Act::Hover { entry, .. } => *entry < self.occ.len(),
                Act::Replay { source, .. } => source.0 <= source.1,
            }),
            "an action names an entry of this meeting",
        )
    }

    /// Removes entries whose parts are all removed; a circle never empties.
    fn is_free_of_circles(&self) -> bool {
        let mut waiting: Vec<usize> = self.occ.iter().map(|entry| entry.of.len()).collect();
        let mut users = vec![Vec::new(); self.occ.len()];
        for (at, entry) in self.occ.iter().enumerate() {
            for &part in &entry.of {
                users[part].push(at);
            }
        }
        let mut ready: Vec<usize> = (0..waiting.len()).filter(|&at| waiting[at] == 0).collect();
        let mut done = 0;
        while let Some(at) = ready.pop() {
            done += 1;
            for &user in &users[at] {
                waiting[user] -= 1;
                if waiting[user] == 0 {
                    ready.push(user);
                }
            }
        }
        done == self.occ.len()
    }
}

impl Say {
    fn check(&self) -> Checked {
        want(
            self.environment.is_named() && !self.rel.is_empty(),
            "a statement says where and with what",
        )?;
        self.cue.iter().try_for_each(check_shown)?;
        check_scaffolds(&self.scaffolds)?;
        want(!self.said.on().is_empty(), "a statement is about a link")?;
        match &self.said {
            Said::Hook { text, .. } => want(!text.is_empty(), "a hook has words"),
            Said::Bad { task, .. } => want(!task.is_empty(), "a bad question is named"),
            Said::Mixed { with, text, .. } => want(
                !with.is_empty() || text.is_some(),
                "a mix-up has another side",
            ),
            Said::Known(_) | Said::Unknown(_) | Said::Withdraw(_) | Said::Wrong(_) => Ok(()),
        }
    }
}

impl Edit {
    fn check(&self) -> Checked {
        match &self.change {
            Change::Replace { rel, parts } => {
                want(
                    !parts.is_empty() && !rel.is_empty(),
                    "a correction has parts and packages",
                )?;
                parts.iter().try_for_each(|part| part.need.check())
            }
            Change::Undo | Change::Choose { .. } | Change::Erase => Ok(()),
        }
    }

    /// Whether this change makes sense for the event it names.
    pub fn check_target(&self, target: &Event) -> Checked {
        match (&self.change, target) {
            (_, Event::Edit(_) | Event::Sync(_) | Event::Def(_)) => want(
                false,
                "a change names an answer, a meeting, a statement or a pick",
            ),
            (Change::Replace { parts, .. }, Event::Answer(answer)) => want(
                parts.iter().all(|part| part.was <= answer.parts.len()),
                "no such part",
            ),
            (Change::Replace { .. }, Event::Meeting(_) | Event::Say(_) | Event::Pick(_)) => {
                want(false, "only an answer has parts")
            }
            (Change::Choose { entry, on }, Event::Meeting(met)) => {
                let candidates = met.occ.get(*entry).map_or(0, |entry| entry.cand.len());
                want(on.iter().all(|&n| n < candidates), "no such candidate")
            }
            (Change::Choose { .. }, Event::Answer(_) | Event::Say(_) | Event::Pick(_)) => {
                want(false, "only a meeting has candidates")
            }
            (
                Change::Undo | Change::Erase,
                Event::Answer(_) | Event::Meeting(_) | Event::Say(_) | Event::Pick(_),
            ) => Ok(()),
        }
    }
}

impl Pick {
    fn check(&self) -> Checked {
        want(
            self.environment.is_named() && !self.rule.is_empty(),
            "a pick says where and by which rule",
        )?;
        want(
            self.opts.iter().any(|option| option.name == self.took),
            "no such choice",
        )?;
        let chances = self
            .opts
            .iter()
            .map(|option| option.chance)
            .chain(self.guess.values().copied());
        want(
            chances
                .into_iter()
                .all(|chance| (0.0..=1.0).contains(&chance)),
            "a chance is 0 to 1",
        )
    }
}

impl Def {
    fn check(&self) -> Checked {
        want(
            !self.pkg.is_empty() && !self.rel.is_empty(),
            "a definition names its release",
        )?;
        want(self.ends.len() >= 2, "a link has two ends or more")?;
        want(
            self.ends.values().all(|end| !end.shown.is_empty()),
            "an end can be shown",
        )?;
        self.ends
            .values()
            .flat_map(|end| &end.shown)
            .try_for_each(check_shown)
    }
}
