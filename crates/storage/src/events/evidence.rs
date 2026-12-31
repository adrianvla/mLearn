//! What happened with one link, for the learner to look at.
use super::views;
use crate::{ProfileStore, StorageError};
use mlearn_core::{
    Environment, Evidence, EvidenceKind, EvidencePage, EvidenceQuery, TapKind,
    history::{
        Answer, Change, Event, EventId, Finding, Lineage, LinkEnd, Outcome, Place, Record,
        Response, Said, Standing, Statement, Way,
    },
};

const PAGE: usize = 16;

/// The event the state rests on.
fn basis(told: &[Statement]) -> Option<&EventId> {
    let mut standing = Standing::default();
    let (mut said, mut answer) = (None, None);
    for statement in told {
        let before = standing;
        standing.take(statement);
        if standing.said != before.said {
            said = Some(&statement.id);
        }
        if standing.answer != before.answer {
            answer = Some(&statement.id);
        }
    }
    let mark = standing.mark()?;
    if standing.said == Some(mark) { said } else { answer }
}

/// What the learner typed, or the option they chose.
fn given(answer: &Answer) -> Option<String> {
    match answer.resp.as_ref()? {
        Response::Made(made) => {
            let made: Vec<_> = made.iter().map(|shown| shown.v.as_str()).collect();
            Some(made.join(" "))
        }
        Response::Chose { options, chosen } => {
            let at = usize::try_from(chosen.as_ref()?.get()).ok()?.checked_sub(1)?;
            options.get(at).map(|option| option.shown.v.clone())
        }
    }
}

fn answered(outcome: &Outcome, answer: &Answer, soon: bool) -> EvidenceKind {
    EvidenceKind::Answered {
        got: outcome.got,
        judge: outcome.judge,
        helped: outcome.help.is_some() || soon,
        worked: matches!(outcome.way, Some(Way::WorkedOut | Way::Lucky)),
        response: given(answer),
    }
}

/// Nothing for what never says anything about a state, such as a memory hook. `soon`: it came so
/// soon after the solution was shown that it proves nothing.
fn kind(finding: &Finding, event: &Event, soon: bool) -> Option<EvidenceKind> {
    let said = |said| Some(EvidenceKind::Said { said });
    match (finding, event) {
        (Finding::Said(Said::Known(_)), _) => said(TapKind::Known),
        (Finding::Said(Said::Unknown(_)), _) => said(TapKind::Unknown),
        (Finding::Said(Said::Withdraw(_)), _) => said(TapKind::Withdraw),
        (Finding::Said(Said::Wrong(_)), _) => said(TapKind::Wrong),
        (Finding::Result { outcomes, .. }, Event::Answer(answer)) => {
            let first = outcomes.first();
            first.map(|outcome| answered(outcome, answer, soon))
        }
        (Finding::Joint(outcome), Event::Answer(answer)) => Some(answered(outcome, answer, soon)),
        (Finding::Given, _) => Some(EvidenceKind::Given),
        _ => None,
    }
}

fn environment(event: &Event) -> Option<Environment> {
    match event {
        Event::Answer(answer) => answer.environment.known(),
        Event::Meeting(met) => met.environment.known(),
        Event::Say(say) => say.environment.known(),
        Event::Pick(pick) => pick.environment.known(),
        Event::Edit(_) | Event::Sync(_) | Event::Def(_) => None,
    }
}

fn evidence(link: &LinkEnd, names: &Lineage<LinkEnd>, records: &[Record]) -> Vec<Evidence> {
    let told = views::told(link, names, records);
    let proving = views::proving(told.clone(), records);
    let basis = basis(&proving);
    let mut found = Vec::new();
    for record in records {
        let undone = !told.iter().any(|statement| statement.id == record.id);
        // Something undone still shows what it was.
        let alone = if undone {
            views::told(link, names, std::slice::from_ref(record))
        } else {
            Vec::new()
        };
        let mut all = told.iter().chain(&alone);
        let what = all.find(|statement| statement.id == record.id);
        let soon = !undone && !proving.iter().any(|statement| statement.id == record.id);
        let Some(what) = what.and_then(|what| kind(&what.finding, &record.event, soon)) else {
            continue;
        };
        let corrected = records.iter().any(|other| {
            matches!(&other.event, Event::Edit(edit)
                if edit.of == record.id && matches!(edit.change, Change::Replace { .. }))
        });
        let counts = record.event.moment(
            |place| matches!(place, Place::Link(on) if names.is_same(on, link)),
        );
        found.push((
            counts,
            Evidence {
                id: record.id.to_string(),
                t: views::time(&record.event).unwrap_or(0),
                environment: environment(&record.event),
                imported: record.event.stamp().is_none(),
                what,
                undone,
                corrected,
                now: basis == Some(&record.id),
            },
        ));
    }
    found.sort_by(|(one, a), (other, b)| (other, &b.id).cmp(&(one, &a.id)));
    found.into_iter().map(|(_, evidence)| evidence).collect()
}

impl ProfileStore {
    /// Everything that happened with a link, the newest first.
    pub fn evidence(&self, query: &EvidenceQuery) -> Result<EvidencePage, StorageError> {
        let db = self.connection.unchecked_transaction()?;
        let records = views::about_link(&db, &self.names, &query.link)?;
        let all = evidence(&query.link, &self.names.links, &records);
        let from = match &query.after {
            None => 0,
            Some(after) => {
                let last = all.iter().position(|evidence| evidence.id == *after);
                last.ok_or(StorageError::Conflict)? + 1
            }
        };
        let state = views::standing(&db, &self.names, &query.link)?.state();
        let rest = all.len() - from > PAGE;
        let items: Vec<_> = all.into_iter().skip(from).take(PAGE).collect();
        Ok(EvidencePage {
            link: query.link.clone(),
            state,
            next: items.last().filter(|_| rest).map(|last| last.id.clone()),
            items,
        })
    }
}
