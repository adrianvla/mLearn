//! What the screens ask the brain. It works outside the runtime lock.
use crate::{
    Runtime,
    exchange_write::now_ms,
    execution::Failure,
    guest::{GuestWork, Prepared},
    learner::Learner,
    review::storage_failure,
};
use mlearn_core::{LearningAction, LearningDecision, LinkChanceQuery, MAX_CHANCES, Response};
use std::path::Path;

pub(super) enum Question {
    Ready,
    Chances(LinkChanceQuery),
    Learning,
    /// The decision without Review, and the language that Review may ask about.
    Decision(Box<LearningDecision>, Option<String>),
}

pub(super) struct LearnerWork {
    learner: Learner,
    question: Question,
}

impl LearnerWork {
    pub fn run(&self) -> Result<Response, Failure> {
        Ok(match &self.question {
            Question::Ready => Response::LearnerReady {
                ready: self.learner.is_ready(),
            },
            Question::Chances(query) => Response::LinkChances {
                chances: self.learner.chances(query, now_ms())?,
            },
            Question::Learning => Response::Learning {
                report: self.learner.learning()?,
            },
            Question::Decision(decision, language) => {
                let mut decision = (**decision).clone();
                if let Some(language) = language {
                    match self.learner.has_question(language, now_ms()) {
                        Ok(true) => {
                            let other =
                                std::mem::replace(&mut decision.action, LearningAction::Review);
                            if other != LearningAction::Defer {
                                decision.others.insert(0, other);
                            }
                        }
                        Ok(false) => {}
                        Err(Failure::Protocol("getting_ready", _)) => decision.getting_ready = true,
                        Err(error) => return Err(error),
                    }
                }
                Response::LearningDecision { decision }
            }
        })
    }
}

impl Runtime {
    pub(super) fn ask_learner(&self, question: Question) -> Result<Prepared, Failure> {
        if let Question::Chances(query) = &question
            && query.links.len() > MAX_CHANCES
        {
            return Err(Failure::Protocol(
                "invalid_request",
                "Too many links in one request".into(),
            ));
        }
        Ok(Prepared::Work(GuestWork::Learner(Box::new(LearnerWork {
            learner: self.learner.learner.clone(),
            question,
        }))))
    }

    /// What is open or was open last. Whether Review has something to ask is seen afterwards.
    pub(super) fn learning_decision(
        &self,
        package_id: &str,
        outcome_id: Option<&str>,
    ) -> Result<Prepared, Failure> {
        if package_id.is_empty()
            || package_id.len() > 512
            || outcome_id.is_some_and(|id| id.len() > 512)
        {
            return Err(Failure::Protocol(
                "invalid_plan",
                "Invalid decision scope".into(),
            ));
        }
        let goals = self.store.plan_goals().map_err(storage_failure)?;
        let goal = goals.into_iter().find(|goal| {
            goal.package_id == package_id && Some(goal.outcome_id.as_str()) == outcome_id
        });
        let description = self
            .store
            .collection_description(package_id)
            .map_err(storage_failure)?;
        let outcome = goal.as_ref().and_then(|goal| {
            let mut outcomes = description.as_ref()?.outcomes.iter().flatten();
            outcomes.find(|outcome| outcome.id == goal.outcome_id)
        });
        let package = self.installed.get(package_id);
        let learning_available = package.is_some_and(|package| {
            let mut capabilities = package.manifest.capabilities.iter();
            capabilities.any(|capability| capability == "ask")
        });
        let resume = self
            .store
            .unfinished_review(package_id)
            .map_err(storage_failure)?;
        let asks = (resume.is_none() && learning_available).then(|| package_id.to_owned());
        let mut options: Vec<_> = resume
            .map(|session_id| LearningAction::Resume { session_id })
            .into_iter()
            .chain(self.immersion_options(package_id)?)
            .collect();
        let action = if options.is_empty() {
            LearningAction::Defer
        } else {
            options.remove(0)
        };
        let decision = LearningDecision {
            action,
            others: options,
            getting_ready: false,
            goal_label: outcome.map(|outcome| outcome.label.clone()),
            daily_minutes: goal.as_ref().and_then(|goal| goal.daily_minutes),
            deadline: goal.and_then(|goal| goal.deadline),
            learning_available,
        };
        self.ask_learner(Question::Decision(Box::new(decision), asks))
    }

    fn immersion_options(&self, package: &str) -> Result<Vec<LearningAction>, Failure> {
        let document = self
            .store
            .recent_documents()
            .map_err(storage_failure)?
            .into_iter()
            .find(|source| {
                source.package_id == package && Path::new(&source.document_path).exists()
            });
        let video = self
            .store
            .recents()
            .map_err(storage_failure)?
            .into_iter()
            .find(|source| {
                source.package_id == package
                    && Path::new(&source.media_path).is_file()
                    && (source.duration_ms == 0 || source.position_ms < source.duration_ms)
            });
        let conversation = self
            .store
            .recent_conversation_for_language(package)
            .map_err(storage_failure)?;
        let read = document.map(|source| LearningAction::Read {
            source_id: source.id,
            title: source.title,
        });
        let watch = video.map(|source| LearningAction::Watch {
            source_id: source.id,
            title: source.title,
        });
        let talk = conversation.map(|chat| LearningAction::Conversation {
            conversation_id: chat.id,
            title: chat.title,
        });
        Ok([read, watch, talk].into_iter().flatten().collect())
    }
}
