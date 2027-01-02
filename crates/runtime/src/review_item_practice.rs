//! Canonical tasks use the same admitted Review work without creating Materials.
use super::*;
use crate::items::Met;
use mlearn_core::history::{Dot, ScaffoldKind};
use mlearn_core::{ChoiceRequest, ItemPracticeItem};
use mlearn_storage::SyncWord;

impl Runtime {
    pub(crate) fn validate_item_practice(
        &self,
        items: &[ItemPracticeItem],
        scaffolds: &[ScaffoldKind],
    ) -> Result<(), Failure> {
        self.store
            .review_practice_items(items, scaffolds)
            .map_err(declined)?;
        for item in items {
            if let Some(anchor) = &item.source {
                self.validate_capture_source(anchor)?;
                if anchor.package_id != item.package_id {
                    return Err(Failure::Declined(
                        "Practice source belongs to another package".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl ReviewWork {
    pub(super) fn run_item_practice(
        &self,
        store: &ProfileStore,
        items: &[ItemPracticeItem],
        scaffolds: &[ScaffoldKind],
        choices: &[ChoiceRequest],
    ) -> Result<Vec<ReviewAdmission>, Failure> {
        store
            .review_practice_items(items, scaffolds)
            .map_err(declined)?;
        let mut admissions = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let package = self.packages.get(&item.package_id).ok_or_else(|| {
                Failure::Operation(format!(
                    "Practice language package {} is unavailable",
                    item.package_id
                ))
            })?;
            let revision = package.revision()?;
            if revision != item.package_revision {
                return Err(Failure::Declined(
                    "Selected item package revision or ability is unavailable".into(),
                ));
            }
            let work = LanguageWork {
                package: package.clone(),
                cancellation: Cancellation::durable(),
                action: LanguageAction::Describe,
            };
            if let Some(anchor) = &item.source {
                work.validate_canonical_practice_source(&item.item_id, anchor)?;
            }
            let questions = match &item.link {
                Some(link) => {
                    let whole = work.item(&item.item_id)?;
                    work.link_questions(&whole, vec![link.clone()], None)?
                }
                None => work.item_questions(
                    &item.item_id,
                    Some(&item.abilities),
                    choices.get(index),
                )?,
            };
            for task in questions {
                use sha2::{Digest, Sha256};
                let identity = serde_json::to_vec(&(
                    "canonical-item",
                    &item.package_id,
                    &revision,
                    &item.item_id,
                    &task.question.id,
                    &task.question,
                    &task.task,
                ))
                .map_err(|error| Failure::Operation(error.to_string()))?;
                admissions.push(ReviewAdmission {
                    work_id: ReviewWorkId(format!("{:x}", Sha256::digest(identity))),
                    subject: mlearn_core::ReviewSubject::Item {
                        item_id: item.item_id.clone(),
                    },
                    package_id: item.package_id.clone(),
                    package_version: package.manifest.version.clone(),
                    package_revision: revision.clone(),
                    item: Some(item.item_id.clone()),
                    question: task.question,
                    source: item.source.clone(),
                    task: Some(task.task),
                    meant: task.meant,
                });
            }
        }
        Ok(admissions)
    }
}

impl LanguageWork {
    /// The same words, each with the link of the meaning it was saved or met with. The first
    /// meaning stays as the list has it.
    pub(crate) fn meant(&self, words: &[SyncWord]) -> Result<Vec<SyncWord>, Failure> {
        let mut words = words.to_vec();
        let mut met: Vec<_> = words.iter_mut().filter(|word| !word.seen.is_empty()).collect();
        if met.is_empty() {
            return Ok(words);
        }
        let asked = met.iter().map(|word| Met {
            item: word.about.clone(),
            seen: Vec::new(),
            hints: Vec::new(),
        });
        let items = self.items(&asked.collect::<Vec<_>>())?;
        let language = self.language()?;
        for (word, item) in met.iter_mut().zip(items) {
            let is_meaning = |dot: &&Dot| item.senses.iter().any(|sense| sense.dot == **dot);
            let meaning = word.seen.iter().find(is_meaning);
            let meant = meaning.map(|meaning| item.meant_by(meaning, &language));
            let ability = word.item.abilities.first();
            let link = meant.zip(ability).and_then(|(meant, ability)| meant.get(ability).cloned());
            if let Some(link) = link.filter(|link| *link != word.link) {
                word.item.link = Some(link.clone());
                word.link = link;
            }
        }
        Ok(words)
    }

    pub(crate) fn source_practice(
        &self,
        found: &[mlearn_core::SourceItem],
    ) -> Result<Vec<ItemPracticeItem>, Failure> {
        let revision = self.package.revision()?;
        let mut items = Vec::with_capacity(found.len());
        for one in found {
            self.cancellation.check()?;
            // Every ability that can really be asked, once.
            let mut abilities = Vec::new();
            for asked in self.item_questions(&one.item_id, None, None)? {
                let asked = asked
                    .question
                    .parts
                    .into_iter()
                    .filter_map(|row| row.ability);
                abilities.extend(asked);
            }
            abilities.sort();
            abilities.dedup();
            if abilities.is_empty() {
                return Err(Failure::Operation(format!(
                    "Selected item {} cannot be practised",
                    one.item_id
                )));
            }
            self.validate_canonical_practice_source(&one.item_id, &one.source)?;
            items.push(ItemPracticeItem {
                package_id: self.package.manifest.id.clone(),
                package_revision: revision.clone(),
                item_id: one.item_id.clone(),
                abilities,
                source: Some(one.source.clone()),
 link: None,
});
        }
        Ok(items)
    }
}
