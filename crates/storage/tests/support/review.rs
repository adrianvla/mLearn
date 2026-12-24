use mlearn_core::*;
use mlearn_storage::ProfileStore;

pub fn key(capability: &str) -> KnowledgeKey {
    KnowledgeKey {
        package_id: "package".into(),
        target_id: "stable".into(),
        capability: capability.into(),
    }
}

/// What mLearn shows for an ability of the usual entry.
pub fn state(store: &ProfileStore, ability: &str) -> history::KnowledgeState {
    store.link_states(&[tested("stable", ability)]).unwrap()[0]
}

/// Everything that happened with it, the newest first.
pub fn evidence(store: &ProfileStore, ability: &str) -> Vec<Evidence> {
    let link = tested("stable", ability);
    let query = EvidenceQuery { link, after: None };
    store.evidence(&query).unwrap().items
}

/// The link behind an ability of an invented entry, as in links.rs.
pub fn tested(entry: &str, ability: &str) -> history::LinkEnd {
    let ability = ability.rsplit(':').next().unwrap();
    history::LinkEnd::parse(&format!("x:{entry}/{ability}>end")).unwrap()
}

pub fn practice(items: &[ReviewAdmission]) -> ReviewMode {
    ReviewMode::Practice {
        items: items
            .iter()
            .map(|item| PracticeItem {
                material_id: material_id(item),
                source: item.source.clone(),
            })
            .collect(),
    }
}

pub fn material_id(admission: &ReviewAdmission) -> MaterialId {
    admission.subject.material().unwrap().0.clone()
}

pub fn admission(store: &mut ProfileStore, command: &str) -> ReviewAdmission {
    admission_for(store, command, "stable")
}

pub fn admission_for(store: &mut ProfileStore, command: &str, target: &str) -> ReviewAdmission {
    let result = store
        .create_material(&MaterialCreate {
            command_id: command.into(),
            distinct: true,
            media_imports: vec![],
            content: MaterialContent {
                package_id: "package".into(),
                target_id: Some(target.into()),
                package_revision: Some("revision".into()),
                sense: None,
                phrase: command.into(),
                sound: "".into(),
                meaning: "answer".into(),
                context: "".into(),
                notes: "".into(),
                examples: vec![],
                source: None,
                attachments: vec![],
            },
        })
        .unwrap();
    let material = match result {
        MaterialWriteResult::Saved { material, .. } => material,
        other => panic!("{other:?}"),
    };
    ReviewAdmission {
        meant: vec![],
        work_id: ReviewWorkId(format!("work-{command}")),
        subject: ReviewSubject::Material {
            material_id: material.id,
            material_revision: 1,
        },
        package_id: "package".into(),
        package_version: "1".into(),
        package_revision: "revision".into(),
        item: Some(target.into()),
        scheduler_version: REVIEW_POLICY_VERSION,
        task: None,
        source: Some(SourceAnchor {
            source_id: "source".into(),
            content_revision: "source-v1".into(),
            package_id: "package".into(),
            package_version: "1".into(),
            text: "original".into(),
            locator: SourceLocator::Video {
                subtitle_revision: Some("sub-v1".into()),
                cue_index: Some(2),
                selection_start: 0,
                selection_end: 8,
                position_ms: 2300,
                subtitle_offset_ms: 10,
                playback_rate: 1.0,
            },
        }),
        probe: ReviewProbe {
            id: "written".into(),
            contract_version: 1,
            direction: ReviewDirection::Written,
            cue: command.into(),
            answer: "answer".into(),
            targets: vec![
                ReviewTarget {
                    id: "meaning".into(),
                    label: "Meaning".into(),
                    mnemonic: None,
                    link: tested(target, "meaning"),
                    ability: Some("meaning".into()),
                },
                ReviewTarget {
                    id: "reading".into(),
                    label: "Reading".into(),
                    mnemonic: None,
                    link: tested(target, "reading"),
                    ability: Some("reading".into()),
                },
            ],
            supplied: vec![],
            required_media: None,
        },
    }
}

pub fn start(
    store: &mut ProfileStore,
    id: &str,
    items: &[ReviewAdmission],
    mode: ReviewMode,
) -> ReviewSession {
    store
        .review_start(
            &ReviewStart {
                command_id: format!("start-{id}"),
                session_id: ReviewSessionId(id.into()),
                mode,
            },
            items,
            100,
        )
        .unwrap()
        .session
}

pub fn mutation(session: &ReviewSession, id: &str) -> ReviewMutation {
    ReviewMutation {
        command_id: id.into(),
        session_id: session.id.clone(),
        expected_revision: session.revision,
    }
}

pub fn reveal(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    store
        .review_apply(
            &ReviewCommand::Reveal {
                mutation: mutation(session, id),
                encounter_id: session.encounter.as_ref().unwrap().id.clone(),
            },
            101,
        )
        .unwrap()
        .session
}

pub fn response(session: &ReviewSession, quality: Option<AttemptQuality>) -> ReviewResponse {
    ReviewResponse {
        ms: None,
        capture_id: None,
        encounter_id: session.encounter.as_ref().unwrap().id.clone(),
        grades: session
            .encounter
            .as_ref()
            .unwrap()
            .targets
            .iter()
            .map(|t| ReviewGrade {
                target_id: t.id.clone(),
                quality,
                method: ResponseMethod::Remembered,
                easy: false,
            })
            .collect(),
    }
}

pub fn submit(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    store
        .review_apply(
            &ReviewCommand::Submit {
                mutation: mutation(session, id),
                response: response(session, Some(AttemptQuality::Fluent)),
            },
            102,
        )
        .unwrap()
        .session
}

/// Goes back to an answer and takes it away without giving another one.
pub fn take_back(store: &mut ProfileStore, session: &ReviewSession, id: &str) -> ReviewSession {
    let undo = ReviewCommand::Undo {
        mutation: mutation(session, &format!("{id}-back")),
    };
    let back = store.review_apply(&undo, 5000).unwrap().session;
    let correct = ReviewCommand::Correct {
        mutation: mutation(&back, id),
        response: response(&back, None),
    };
    store.review_apply(&correct, 5001).unwrap().session
}

pub fn schedule(store: &ProfileStore, admission: &ReviewAdmission) -> Option<ReviewSchedule> {
    let id = material_id(admission);
    store
        .review_due_materials(None, 100, 128)
        .unwrap()
        .into_iter()
        .find(|m| m.material.id == id)
        .unwrap()
        .schedules
        .into_iter()
        .find(|(id, _)| id == &admission.probe.id)
        .map(|(_, s)| s)
}

/// What the package said about a link of an invented entry, as in links.rs.
pub fn meant(package: &str, link: &history::LinkEnd) -> history::Event {
    let name = link.link.to_string();
    let ends = ["cue", "end"].map(|end| {
        let shown = history::Shown {
            ch: "text".into(),
            v: end.into(),
            span: None,
        };
        let meaning = history::EndMeaning {
            dot: history::Dot::parse(&format!("{name}/{end}")).unwrap(),
            shown: vec![shown],
        };
        (history::End::parse(end).unwrap(), meaning)
    });
    history::Event::Def(history::Def {
        pkg: package.into(),
        rel: "1".into(),
        kind: name.rsplit('/').next().unwrap().into(),
        ends: ends.into(),
        link: link.link.clone(),
        place: None,
    })
}

/// An ability of an invented package: it asks for the end of the links that carry its name.
pub fn ability(id: &str, kind: &str, label: &str) -> package::Ability {
    package::Ability {
        id: id.into(),
        label: label.into(),
        kind: kind.into(),
        end: history::End::parse("end").unwrap(),
    }
}
