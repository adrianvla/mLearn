use crate::StorageError;
use crate::events::{Names, was_just_shown};
use crate::material_validation::bounded;
use mlearn_core::{
    history::{EventId, LinkEnd},
    *,
};
use rusqlite::params;
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

fn validate_admission(value: &ReviewAdmission) -> Result<(), StorageError> {
    if let Some(task) = &value.task {
        task.validate()
            .map_err(|error| StorageError::Invalid(error.to_string()))?;
    }
    for id in [
        &value.work_id.0,
        &value.package_id,
        &value.package_version,
        &value.package_revision,
    ] {
        bounded(id, 512)?;
    }
    match &value.subject {
        ReviewSubject::Material {
            material_id,
            material_revision,
        } => {
            bounded(&material_id.0, 512)?;
            if *material_revision == 0 {
                return Err(StorageError::Invalid("Invalid Material revision".into()));
            }
        }
        ReviewSubject::Target { target_id } => {
            bounded(target_id, 512)?;
            if value.task.is_none() || value.probe.targets.iter().any(|row| row.ability.is_none()) {
                return Err(StorageError::Invalid(
                    "Invalid canonical Review subject".into(),
                ));
            }
        }
    }
    if !value.probe.is_fair() || serde_json::to_vec(value)?.len() > 131072 {
        return Err(StorageError::Invalid("Invalid Review admission".into()));
    }
    Ok(())
}

pub(crate) fn practice_items(items: &[PracticeItem]) -> Result<(), StorageError> {
    let mut ids = BTreeSet::new();
    if !(1..=128).contains(&items.len())
        || items.iter().any(|item| {
            item.material_id.0.is_empty()
                || item.material_id.0.len() > 512
                || !ids.insert(&item.material_id.0)
        })
    {
        return Err(StorageError::Invalid(
            "Word Practice requires 1..128 unique saved Materials".into(),
        ));
    }
    Ok(())
}

pub(crate) fn practice_material(
    db: &Connection,
    id: &MaterialId,
) -> Result<Material, StorageError> {
    let material = crate::material_read::read_material(db, id).map_err(|error| match error {
        StorageError::Sql(rusqlite::Error::QueryReturnedNoRows) => {
            StorageError::Invalid("Selected Word Practice Material is unavailable".into())
        }
        error => error,
    })?;
    let excluded = match &material.content.target_id {
        Some(target_id) => matches!(
            crate::material_read::eligibility(
                db,
                &MaterialTarget {
                    package_id: material.content.package_id.clone(),
                    target_id: target_id.clone(),
                },
            )?
            .availability,
            CaptureAvailability::Excluded | CaptureAvailability::Existing { excluded: true, .. }
        ),
        None => false,
    };
    if material.excluded || excluded {
        return Err(StorageError::Invalid(
            "Selected Word Practice Material is excluded".into(),
        ));
    }
    Ok(material)
}

/// How long, in seconds, an answer that was shown still helps with the same thing.
pub const FRESH: i64 = 3_600;

/// Puts a question at a place in the work of its session. `false`: it is in there already.
pub(crate) fn insert(
    db: &Connection,
    session: &ReviewSessionId,
    position: u32,
    value: &ReviewAdmission,
) -> Result<bool, StorageError> {
    validate_admission(value)?;
    let material = value.subject.material().map(|(id, _)| &id.0);
    let media = value.probe.required_media.as_ref().map(|id| &id.0);
    let added = db.execute(
        "INSERT OR IGNORE INTO review_work(session_id,work_id,position,admission,material_id,media_id)
         VALUES(?1,?2,?3,?4,?5,?6)",
        params![session.0, value.work_id.0, position, serde_json::to_string(value)?, material, media],
    )?;
    Ok(added > 0)
}

/// Puts what was chosen into the work of its session.
pub(crate) fn queue(
    db: &Connection,
    session: &ReviewSessionId,
    value: &ReviewAdmission,
) -> Result<(), StorageError> {
    let position: u32 = db.query_row(
        "SELECT COALESCE(MAX(position)+1,0) FROM review_work WHERE session_id=?1",
        [&session.0],
        |r| r.get(0),
    )?;
    insert(db, session, position, value)?;
    Ok(())
}

/// The next question of a queue that was fixed when its session began.
pub(crate) fn next(
    db: &Connection,
    names: &Names,
    session: &mut ReviewSession,
    now: i64,
) -> Result<(), StorageError> {
    if session.encounter.is_some() {
        return Err(StorageError::Invalid(
            "Finish the admitted encounter before advancing".into(),
        ));
    }
    if session.mode.is_scheduled() {
        return Err(StorageError::Invalid(
            "Review asks what was chosen for it".into(),
        ));
    }
    let json: Option<String> = db
        .query_row(
            "SELECT admission FROM review_work WHERE session_id=?1 AND admitted=0 ORDER BY position LIMIT 1",
            [&session.id.0],
            |r| r.get(0),
        )
        .optional()?;
    let admission = json
        .map(|v| serde_json::from_str::<ReviewAdmission>(&v))
        .transpose()?;
    admit(db, names, session, admission.as_ref(), None, now)
}

/// What the cue of a question gives away that is still open. The history only knows of a question
/// once its solution was shown.
pub(crate) fn open_cues(db: &Connection, now: i64) -> Result<Vec<LinkEnd>, StorageError> {
    let mut statement = db.prepare_cached(
        "SELECT projection FROM review_encounters WHERE revealed_at IS NULL AND asked_at>?1",
    )?;
    let mut given = BTreeSet::new();
    for open in statement.query_map([now - FRESH], |row| row.get::<_, String>(0))? {
        let encounter: ReviewEncounter = serde_json::from_str(&open?)?;
        given.extend(encounter.supplied);
    }
    Ok(given.into_iter().collect())
}

/// Shows a question, or ends the session if there is none. Review says which choice led to it, and
/// which of its links the learner saw a moment ago.
pub(crate) fn admit(
    db: &Connection,
    names: &Names,
    session: &mut ReviewSession,
    admission: Option<&ReviewAdmission>,
    chosen: Option<(&EventId, &[LinkEnd])>,
    now: i64,
) -> Result<(), StorageError> {
    session.message = None;
    if let Some(value) = admission {
        let id = ReviewEncounterId(format!(
            "encounter-{:x}",
            Sha256::digest(serde_json::to_vec(&(
                &session.id,
                session.revision,
                &value.work_id
            ))?,)
        ));
        let mut conditions = ReviewConditions {
            revealed: false,
            exposure_count: 1,
            assistance: match &session.mode {
                ReviewMode::TargetPractice { assistance, .. } => {
                    assistance.clone().unwrap_or_default()
                }
                ReviewMode::CollectionPractice { .. } | ReviewMode::AuthoredPractice { .. } => {
                    vec![ReviewAssistance::Source]
                }
                ReviewMode::Continuous { .. }
                | ReviewMode::Finite { .. }
                | ReviewMode::Practice { .. }
                | ReviewMode::Calibration { .. }
                | ReviewMode::Assessment { .. } => vec![],
            },
            delivery: if value.probe.required_media.is_some() {
                ReviewDelivery::Pending
            } else {
                ReviewDelivery::NotRequired
            },
        };
        let disclosed: bool = match value.subject.material() {
            Some((material_id, _)) => db.query_row(
            "SELECT EXISTS(SELECT 1 FROM review_encounters e JOIN review_work w ON w.session_id=e.session_id AND w.work_id=e.work_id WHERE (e.session_id=?1 OR NOT EXISTS(SELECT 1 FROM answered a WHERE a.id=e.answer AND (a.checked OR a.quality IS NOT NULL))) AND w.material_id=?2 AND e.revealed_at>?3)",
                params![session.id.0, material_id.0, now - FRESH], |r| r.get(0),
            )?,
            None => false,
        };
        let tested: Vec<_> = value.probe.targets.iter().map(|row| &row.link).collect();
        let is_helped = match chosen {
            Some((_, given)) if given.iter().all(|link| tested.contains(&link)) => {
                !given.is_empty()
            }
            Some(_) => return Err(StorageError::Invalid("Help with nothing asked".into())),
            None => {
                let open = open_cues(db, now)?;
                let mut is_shown = disclosed || tested.iter().any(|link| open.contains(link));
                for link in &tested {
                    is_shown = is_shown || was_just_shown(db, names, link, &session.id.0, now)?;
                }
                is_shown
            }
        };
        if is_helped {
            conditions
                .assistance
                .push(ReviewAssistance::PriorDisclosure);
        }
        let is_own_card = session.mode.is_scheduled() && value.subject.material().is_some();
        let shown_task = value.task.as_ref().filter(|task| {
            !is_own_card || !matches!(task.response_spec, mlearn_core::ResponseSpec::SelfReport)
        });
        let encounter = ReviewEncounter {
            id: id.clone(),
            work_id: value.work_id.clone(),
            subject: value.subject.clone(),
            package_id: value.package_id.clone(),
            package_version: value.package_version.clone(),
            package_revision: value.package_revision.clone(),
            probe_id: value.probe.id.clone(),
            probe_contract_version: value.probe.contract_version,
            direction: value.probe.direction,
            cue: value.probe.cue.clone(),
            cue_writing: value.probe.cue_writing.clone(),
            answer: None,
            answer_writing: Vec::new(),
            targets: value.probe.targets.clone(),
            supplied: value.probe.supplied.clone(),
            required_media: value.probe.required_media.clone(),
            source: value.source.clone(),
            conditions,
            correction: false,
            // The learner's own card needs no explanation, only a place for an answer that is checked.
            task: shown_task.map(|task| ReviewTask {
                response_spec: task.response_spec.clone(),
                attribution: task.attribution.clone(),
                limitations: task.limitations.clone(),
            }),
            capture: None,
            kept: None,
        };
        db.execute(
            "INSERT INTO review_encounters(id,session_id,work_id,projection,pick,given,asked_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                id.0,
                session.id.0,
                value.work_id.0,
                serde_json::to_string(&encounter)?,
                chosen.map(|(pick, _)| pick.as_str()),
                chosen
                    .map(|(_, given)| serde_json::to_string(given))
                    .transpose()?,
                now
            ],
        )?;
        db.execute(
            "UPDATE review_work SET admitted=1 WHERE session_id=?1 AND work_id=?2",
            params![session.id.0, value.work_id.0],
        )?;
        session.encounter = Some(encounter);
        session.state = ReviewSessionState::Active;
    } else {
        session.state = match &session.mode {
            ReviewMode::CollectionPractice { .. } => {
                if crate::review_collection_practice::exhausted(db, &session.id)? {
                    session.total = Some(session.completed);
                    ReviewSessionState::Complete
                } else {
                    ReviewSessionState::Unavailable
                }
            }
            ReviewMode::Continuous { .. }
            | ReviewMode::Finite { .. }
            | ReviewMode::Practice { .. }
            | ReviewMode::TargetPractice { .. }
            | ReviewMode::Calibration { .. }
            | ReviewMode::Assessment { .. }
            | ReviewMode::AuthoredPractice { .. } => ReviewSessionState::Complete,
        };
        session.message = match &session.mode {
            ReviewMode::CollectionPractice { .. } => (session.state
                != ReviewSessionState::Complete)
                .then(|| "Selected Practice work requires preparation".into()),
            ReviewMode::Continuous { .. }
            | ReviewMode::Finite { .. }
            | ReviewMode::Practice { .. }
            | ReviewMode::TargetPractice { .. }
            | ReviewMode::Calibration { .. }
            | ReviewMode::Assessment { .. }
            | ReviewMode::AuthoredPractice { .. } => None,
        };
    }
    Ok(())
}
