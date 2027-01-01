//! What the learner typed instead of a guess, as the language package understands it.
use super::*;
use crate::{
    execution::Cancellation,
    guest::{LanguageAction, LanguageWork},
    items::Met,
};
use mlearn_core::{
    ItemSummary, MixUpGuess, TypedGuess,
    history::{Event, LinkEnd},
    package::{Item, MAX_CLOSE, TypedRequest, Unit},
};

/// So many of the words that fit a text are looked up, the likeliest first.
const LOOKED_UP: usize = 8;

/// A miss that Review saw before, and the package its card is asked by.
pub(super) struct Missed {
    pub question: MixUpQuestion,
    pub package_id: String,
}

/// A text that was typed about a mix-up, in a language that can say what it could be.
pub(super) struct Typed {
    asked: MixUpQuestion,
    admission: ReviewAdmission,
    text: String,
}

pub(super) fn work(package: &Installed) -> LanguageWork {
    LanguageWork {
        package: package.clone(),
        cancellation: Cancellation::durable(),
        action: LanguageAction::Describe,
    }
}

impl Runtime {
    pub(super) fn typed(
        &self,
        mutation: &mlearn_core::ReviewMutation,
        text: &str,
    ) -> Result<Option<Typed>, Failure> {
        let session = self.store.review_session(&mutation.session_id);
        let asked = session.map_err(storage_failure)?.mix_up;
        let Some(asked) = asked.filter(|asked| asked.typed.is_none()) else {
            return Ok(None);
        };
        let admission = self.store.review_admitted(&asked.encounter_id);
        let admission = admission.map_err(storage_failure)?;
        let package = self.installed.get(&admission.package_id);
        Ok(package.is_some_and(|package| package.offers("typed")).then(|| Typed {
            asked,
            admission,
            text: text.trim().to_owned(),
        }))
    }
}

impl Typed {
    /// The question with what the text was taken for, or nothing if no word is near it. The text is
    /// kept in any case, so a package that fails says no more than one that finds nothing.
    pub fn understood(&self, packages: &BTreeMap<String, Installed>) -> Option<MixUpQuestion> {
        let package = packages.get(&self.admission.package_id)?;
        let typed = self.guess(&work(package)).ok().flatten()?;
        Some(MixUpQuestion {
            typed: Some(typed),
            ..self.asked.clone()
        })
    }

    fn guess(&self, work: &LanguageWork) -> Result<Option<TypedGuess>, Failure> {
        let text = self.text.clone();
        let page = work.typed(&TypedRequest { text: text.clone() })?;
        let is_one = page.exact.len() == 1;
        // As it was written, if it is this word. はし is three: there each shows its usual spelling,
        // or nobody could tell 橋 from 箸.
        let exact = page.exact.into_iter().map(|found| Met {
            item: found.item,
            seen: if is_one { found.dots } else { Vec::new() },
            hints: if is_one { found.hints } else { Vec::new() },
        });
        let close = page.close.into_iter().map(|item| Met {
            item,
            seen: Vec::new(),
            hints: Vec::new(),
        });
        let met: Vec<_> = exact.chain(close).take(LOOKED_UP).collect();
        let language = work.language()?;
        let items = work.items(&met)?;
        let mut guesses = items.iter().filter_map(|item| {
            let link = self.same_ability(item)?;
            let ItemSummary { title, sound, summary, .. } = ItemSummary::new(item, &language);
            Some(MixUpGuess {
                link,
                shown: title,
                sound,
                meaning: Some(summary).filter(|meaning| !meaning.is_empty()),
            })
        });
        if is_one {
            return Ok(guesses.next().map(|guess| TypedGuess::Taken { text, guess }));
        }
        let guesses: Vec<_> = guesses.take(MAX_CLOSE).collect();
        Ok((!guesses.is_empty()).then_some(TypedGuess::Offered { text, guesses }))
    }

    /// What was asked about the card, asked about another word. The word of the card itself is no
    /// mix-up, and neither is one that cannot be asked so.
    fn same_ability(&self, item: &Item) -> Option<LinkEnd> {
        let LinkEnd { link, end } = &self.asked.link;
        let kind = self.admission.meant.iter().find_map(|event| match event {
            Event::Def(def) if def.link == *link => Some(&def.kind),
            _ => None,
        })?;
        let is_card = self.admission.item.as_deref() == Some(item.item.as_str());
        let is_kind = |main: &&LinkEnd| {
            let mut links = item.links.iter();
            main.end == *end && links.any(|one| one.link == main.link && one.kind == *kind)
        };
        let main = item.main.values().find(is_kind)?;
        (!is_card && !item.not_studied && main.link != *link).then(|| main.clone())
    }
}

/// Whether anything can be typed in this language. A sign language has nothing to type.
pub(super) fn takes_text(package: &Installed, guest: &GuestGate) -> bool {
    let has_text = |language: &mlearn_core::package::Description| {
        let mut channels = language.channels.iter();
        channels.any(|channel| channel.unit == Unit::Text)
    };
    if let Ok(language) = package.items.described() {
        return has_text(language);
    }
    let Ok(_slot) = guest.lock() else {
        return false;
    };
    work(package).language().is_ok_and(|language| has_text(&language))
}
