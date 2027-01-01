//! A fixed clock only in the QA process. No timestamp override on product IPC.
use crate::review::{ability, admission, meant, mutation, practice, response};
use mlearn_core::*;
use mlearn_storage::ProfileStore;

pub fn seed(profile: &std::path::Path) -> Result<(), mlearn_storage::StorageError> {
    let mut store = ProfileStore::open(&profile.join("profile.sqlite3"))?;
    let mut item = admission(&mut store, "historical");
    let links = item.question.parts.iter().map(|target| &target.link);
    item.meant = links.map(|link| meant(&item.package_id, link)).collect();
    let abilities = [("meaning", "Meaning"), ("reading", "Reading")];
    let abilities = abilities.map(|(id, label)| ability(id, id, label));
    store.keep_abilities(&item.package_id, &abilities)?;
    let items = [item];
    for month in 0..24 {
        let at = 1_609_459_200 + month * 32 * 86400_i64;
        let initial = store
            .review_start(
                &ReviewStart {
                    command_id: format!("open-{month}"),
                    session_id: ReviewSessionId(format!("history-{month}")),
                    mode: practice(&items),
                },
                &items,
                at,
            )?
            .session;
        let encounter_id = initial.encounter.as_ref().unwrap().id.clone();
        let revealed = store
            .review_apply(
                &ReviewCommand::Reveal {
                    mutation: mutation(&initial, &format!("show-{month}")),
                    encounter_id,
                    drawn: Vec::new(),
                },
                at + 1,
            )?
            .session;
        store.review_apply(
            &ReviewCommand::Submit {
                mutation: mutation(&revealed, &format!("answer-{month}")),
                response: response(
                    &revealed,
                    Some(if month % 2 == 0 {
                        AttemptQuality::Missed
                    } else {
                        AttemptQuality::Fluent
                    }),
                ),
            },
            at + 2,
        )?;
    }
    Ok(())
}
