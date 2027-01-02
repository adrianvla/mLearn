//! The questions of a language package, as Review asks them.
use super::*;
use mlearn_core::{
    ChoiceRequest, ResponseSpec, ReviewDirection, AskedPart, TaskContract, Written,
    history::{Dot, Event, LinkEnd, Need, ScaffoldKind, Share, Shown},
    package::{AskRequest, Item, Options, OwnContent, Question},
};
use sha2::{Digest, Sha256};

/// A question, and what the app keeps of it.
pub(crate) struct Asked {
    pub question: ReviewQuestion,
    pub task: TaskContract,
    /// What its links mean in the release that asks.
    pub meant: Vec<Event>,
}

impl Asked {
    pub fn is_self_rated(&self) -> bool {
        matches!(self.task.response_spec, ResponseSpec::SelfReport)
    }
}

fn unsupported(message: &str) -> Failure {
    Failure::Declined(message.into())
}

fn text(shown: &[Shown]) -> String {
    let values: Vec<_> = shown.iter().map(|shown| shown.v.as_str()).collect();
    values.join("\n")
}

fn given_away(shares: std::collections::BTreeMap<LinkEnd, Share>) -> Vec<LinkEnd> {
    let all = shares.into_iter().filter(|(_, share)| *share == Share::All);
    all.map(|(link, _)| link).collect()
}

/// `title` tells a question about the thing itself from one that leads to it.
fn asked(
    package: &crate::catalog::Manifest,
    question: Question,
    title: &str,
    recording: Option<&str>,
) -> Result<Asked, Failure> {
    let links = question.links.iter();
    let meant = links
        .map(|link| link.definition(&package.id, &package.version))
        .collect();
    let plays = recording.is_some_and(|id| question.cue.iter().any(|shown| shown.v == id));
    let cue = text(&question.cue);
    let cue_writing = question.cue.first().and_then(|shown| shown.writing.clone());
    let mut answer_writing = Vec::new();
    let mut from = 0;
    for shown in &question.answer {
        let to = from + shown.v.len();
        if let Some(writing) = shown.writing.clone() {
            let place = |at: usize| u32::try_from(at).map_err(|_| unsupported("Too long an answer"));
            answer_writing.push(Written {
                from: place(from)?,
                to: place(to)?,
                writing,
            });
        }
        // The line break that `text` puts between two.
        from = to + 1;
    }
    let given_by_cue = given_away(question.given_away(&ScaffoldKind::Cue));
    let solution_gives_away = given_away(question.given_away(&ScaffoldKind::Solution));
    let parts = question.parts.into_iter().map(|part| {
        let Need::Link(tested) = part.need else {
            return Err(Failure::Operation(
                "Review cannot ask for several links with one result yet".into(),
            ));
        };
        Ok(AskedPart {
            label: if part.label.is_empty() {
                "Answer".into()
            } else {
                part.label
            },
            id: part.id,
            mnemonic: None,
            link: tested.of,
            ability: part.ability,
        })
    });
    let made = ReviewQuestion {
        // The package names a question by what it asks, so the name outlives an update.
        id: format!("{:x}", Sha256::digest(&question.task)),
        contract_version: 1,
        direction: match () {
            () if plays => ReviewDirection::Audio,
            () if cue == title => ReviewDirection::Written,
            () => ReviewDirection::Focused,
        },
        cue: if plays { "Listen".into() } else { cue },
        cue_writing: cue_writing.filter(|_| !plays),
        answer: text(&question.answer),
        answer_writing,
        parts: parts.collect::<Result<_, _>>()?,
        given_away: given_by_cue,
        required_media: recording
            .filter(|_| plays)
            .map(|id| mlearn_core::AuthoredMediaId(id.into())),
    };
    let task = TaskContract {
        response_spec: question.response,
        stands_for: question.stands_for,
        question: question.task,
        solution_gives_away,
        attribution: question.attribution,
        limit: question.limit,
    };
    if !made.is_fair() || task.validate().is_err() {
        return Err(Failure::Operation(
            "The language package made a question that cannot be asked".into(),
        ));
    }
    Ok(Asked {
        question: made,
        task,
        meant,
    })
}

impl LanguageWork {
    /// Everything that can be asked about a saved card, in the learner's own words.
    pub(crate) fn material_questions(&self, material: &Material) -> Result<Vec<Asked>, Failure> {
        let recording = material
            .files()
            .find(|media| target_bound_audio(material, &media.id))
            .map(|media| media.id.0.as_str());
        self.own_questions(material, recording)
    }

    /// The same with a recording that stands for one which is not here.
    pub(super) fn own_questions(
        &self,
        material: &Material,
        recording: Option<&str>,
    ) -> Result<Vec<Asked>, Failure> {
        let content = &material.content;
        let item = content.item_id.as_deref().map(dot).transpose()?;
        let request = AskRequest {
            item,
            own: Some(OwnContent {
                id: material.id.0.clone(),
                form: content.phrase.clone(),
                sound: content.sound.clone(),
                meaning: content.meaning.clone(),
                audio: recording.map(str::to_owned),
            }),
            links: Vec::new(),
            options: None,
        };
        let page = self.ask(&request)?;
        let title = content.phrase.trim();
        let questions = page.questions.into_iter();
        questions
            .map(|question| asked(&self.package.manifest, question, title, recording))
            .collect()
    }

    /// Questions about exactly these abilities of an item, or about every one it has. An ability
    /// that was named and cannot be asked is an error, never left out in silence.
    pub(crate) fn item_questions(
        &self,
        target: &str,
        abilities: Option<&[String]>,
        choice: Option<&ChoiceRequest>,
    ) -> Result<Vec<Asked>, Failure> {
        let item = self.item(target)?;
        let links = abilities.unwrap_or_default().iter().map(|ability| {
            let link = item.main.get(ability).cloned();
            link.ok_or_else(|| unsupported("This item does not have a selected ability"))
        });
        let options = choice.map(|choice| {
            let others = choice.distractors.iter().map(|other| dot(other));
            Ok::<_, Failure>(Options {
                seed: choice.seed,
                others: others.collect::<Result<_, _>>()?,
            })
        });
        let links = links.collect::<Result<_, _>>()?;
        let questions = self.link_questions(&item, links, options.transpose()?)?;
        // A requested checked form is never silently replaced by self-rating.
        if let Some(choice) = choice
            && !matches!(questions.as_slice(), [only] if matches!(&only.task.response_spec,
                ResponseSpec::ChoiceId { options } if options.len() == choice.distractors.len() + 1))
        {
            return Err(Failure::Operation(
                "Package does not offer the requested checked choice".into(),
            ));
        }
        Ok(questions)
    }

    /// Questions about exactly these links of an item, or about every one that stands for an
    /// ability. A link that was named and cannot be asked is an error.
    pub(crate) fn link_questions(
        &self,
        item: &Item,
        links: Vec<LinkEnd>,
        options: Option<Options>,
    ) -> Result<Vec<Asked>, Failure> {
        let request = AskRequest {
            item: Some(item.item.clone()),
            own: None,
            links,
            options,
        };
        let page = self.ask(&request)?;
        if !request.links.is_empty() && !page.left_out.is_empty() {
            return Err(unsupported(
                "A selected ability cannot be asked for this item",
            ));
        }
        let title = item.shown.first().map_or("", |shown| &shown.v);
        let questions = page.questions.into_iter();
        questions
            .map(|question| asked(&self.package.manifest, question, title, None))
            .collect()
    }
}

fn dot(name: &str) -> Result<Dot, Failure> {
    Dot::parse(name).map_err(|error| Failure::Operation(error.to_string()))
}
