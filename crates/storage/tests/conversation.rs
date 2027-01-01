#[path = "support/conversation.rs"]
mod conversation_support;
use conversation_support::*;
use mlearn_core::*;
use mlearn_storage::{ProfileStore, StorageError};
use rusqlite::Connection;
use std::sync::{Arc, Barrier};

fn explanation_source() -> SourceAnchor {
    SourceAnchor {
        source_id: "video".into(),
        content_revision: "source-revision".into(),
        package_id: "package".into(),
        package_version: "1".into(),
        text: "untouched source quotation".into(),
        locator: SourceLocator::Video {
            subtitle_revision: Some("subtitle-revision".into()),
            cue_index: Some(0),
            selection_start: 0,
            selection_end: 9,
            position_ms: 10,
            subtitle_offset_ms: 0,
            playback_rate: 1.0,
        },
    }
}

#[test]
fn explanation_admission_replays_one_actual_turn_and_reuses_edited_software_identity() {
    // Given an explicit explanation request with runtime-validated source context.
    let (_dir, mut store, _) = fixture();
    let source = explanation_source();
    let command = ConversationCommand::Explain {
        command_id: "explain".into(),
        source: source.clone(),
        instruction: "Explain this selection".into(),
    };
    let first = match run(&mut store, command.clone()) {
        ConversationResult::Generation { generation } => generation,
        other => panic!("{other:?}"),
    };
    let context = store.conversation_generation_context(&first.id).unwrap();
    assert_eq!(context.conversation.kind, ConversationKind::Thread);
    assert_eq!(context.conversation.package_id, source.package_id);
    assert_eq!(context.messages.len(), 1);
    assert_eq!(context.messages[0].text, "Explain this selection");
    assert_eq!(context.messages[0].sources, vec![source.clone()]);
    let mut assistant = context.participants[0].clone();
    assistant.name = "My assistant".into();
    assistant.description = "User-edited assistant profile".into();
    run(
        &mut store,
        ConversationCommand::SaveCharacter {
            command_id: "edit-assistant".into(),
            expected_revision: assistant.revision,
            picture: None,
            character: assistant.clone(),
        },
    );
    // When another explanation is admitted and the original action is retried.
    let second = match run(
        &mut store,
        ConversationCommand::Explain {
            command_id: "explain-second".into(),
            source: source.clone(),
            instruction: "A different question".into(),
        },
    ) {
        ConversationResult::Generation { generation } => generation,
        other => panic!("{other:?}"),
    };
    let reused = store.conversation_generation_context(&second.id).unwrap();
    assert_eq!(reused.participants[0].id, assistant.id);
    assert_eq!(reused.participants[0].name, assistant.name);
    assert_eq!(reused.participants[0].description, assistant.description);
    assert_ne!(second.conversation_id, first.conversation_id);
    match run(&mut store, command) {
        ConversationResult::Generation { generation } => assert_eq!(generation.id, first.id),
        other => panic!("{other:?}"),
    }
    // Then no second user turn is invented, and changed payload/archived identity is refused.
    let owner = store.read_conversation(&first.conversation_id).unwrap();
    assert_eq!(page(&mut store, &owner).items.len(), 2);
    assert!(store
        .conversation_command(
            &ConversationCommand::Explain {
                command_id: "explain".into(),
                source: source.clone(),
                instruction: "different payload".into(),
            },
            false
        )
        .is_err());
    assistant.revision = reused.participants[0].revision;
    assistant.archived = true;
    run(
        &mut store,
        ConversationCommand::SaveCharacter {
            command_id: "archive-assistant".into(),
            expected_revision: assistant.revision,
            picture: None,
            character: assistant,
        },
    );
    assert!(store
        .conversation_command(
            &ConversationCommand::Explain {
                command_id: "archived-explanation".into(),
                source,
                instruction: "Explain".into(),
            },
            false
        )
        .is_err());
}

fn latest(store: &mut ProfileStore) -> ConversationId {
    match run(store, ConversationCommand::LatestConversation) {
        ConversationResult::Conversations { page } => {
            assert_eq!(page.previews[0].conversation_id, page.items[0].id);
            page.items[0].id.clone()
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn explanations_are_no_chats_whatever_they_are_called_and_stay_stored() {
    let (_dir, mut store, owner) = fixture();
    // A chat of the learner may carry the same words.
    let mut namesake = create(&mut store, "namesake", ConversationKind::Thread);
    namesake.title = "Explanation".into();
    run(
        &mut store,
        ConversationCommand::UpdateConversation {
            command_id: "name-it".into(),
            expected_revision: namesake.revision,
            conversation: namesake.clone(),
        },
    );
    let generation = send(&mut store, &owner, "chat");
    finish(&mut store, &generation);
    let explained: Vec<_> = (0..60)
        .map(|index| {
            match run(
                &mut store,
                ConversationCommand::Explain {
                    command_id: format!("explain-{index}"),
                    source: explanation_source(),
                    instruction: "Explain this selection".into(),
                },
            ) {
                ConversationResult::Generation { generation } => generation,
                other => panic!("{other:?}"),
            }
        })
        .collect();
    let mut list = |query: &str| match run(
        &mut store,
        ConversationCommand::ListConversations {
            after: None,
            query: query.into(),
        },
    ) {
        ConversationResult::Conversations { page } => {
            assert!(page.next.is_none(), "explanations take no page of the list");
            let mut ids: Vec<_> = page.items.into_iter().map(|item| item.id).collect();
            ids.sort_by(|a, b| a.0.cmp(&b.0));
            ids
        }
        other => panic!("{other:?}"),
    };
    let mut chats = vec![owner.id.clone(), namesake.id.clone()];
    chats.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(list(""), chats);
    assert_eq!(list("Explanation"), vec![namesake.id.clone()]);
    assert_eq!(list("Explain this selection"), Vec::new());
    // They are not what the learner talked about last, and however many there are, they hide no chat.
    let recent = store.recent_conversation_for_language("package").unwrap();
    assert_eq!(recent.map(|chat| chat.id), Some(owner.id.clone()));
    assert_eq!(latest(&mut store), owner.id);
    let namesake = store.read_conversation(&namesake.id).unwrap();
    let generation = send(&mut store, &namesake, "newer-chat");
    finish(&mut store, &generation);
    assert_eq!(latest(&mut store), namesake.id);
    // The panel still reads what was explained.
    for generation in explained {
        let context = store.conversation_generation_context(&generation.id).unwrap();
        assert_eq!(context.messages[0].text, "Explain this selection");
    }
}

#[test]
fn explanation_receipt_failure_rolls_back_character_thread_messages_and_generation() {
    // Given an injected SQLite failure at the last receipt write.
    let (dir, mut store, _) = fixture();
    let db = Connection::open(dir.path().join("profile.sqlite")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_explanation_receipt BEFORE INSERT ON conversation_receipts WHEN NEW.command_id='rollback-explanation' BEGIN SELECT RAISE(ABORT,'injected receipt failure'); END;").unwrap();
    // When the content owner admits all related explanation state in one action.
    let command = ConversationCommand::Explain {
        command_id: "rollback-explanation".into(),
        source: explanation_source(),
        instruction: "Explain the source".into(),
    };
    assert!(store.conversation_command(&command, false).is_err());
    // Then no related row can escape without its receipt.
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM characters WHERE id=?1",
            [CONVERSATION_EXPLANATION_CHARACTER_ID],
            |r| r.get::<_, u32>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM conversations", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        1
    );
    for table in [
        "conversation_messages",
        "conversation_message_versions",
        "conversation_generations",
        "conversation_generation_inputs",
    ] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }
    db.execute_batch("DROP TRIGGER reject_explanation_receipt;")
        .unwrap();
    assert!(matches!(
        run(&mut store, command),
        ConversationResult::Generation { .. }
    ));
}

#[test]
fn identities_archive_restore_and_direct_conversations_reuse_after_reopen() {
    // Given one durable identity, a direct conversation and a separate Thread.
    let (dir, mut store, thread) = fixture();
    let direct = create(&mut store, "direct", ConversationKind::Direct);
    let mut character = match run(
        &mut store,
        ConversationCommand::GetCharacter {
            id: CharacterId("person".into()),
        },
    ) {
        ConversationResult::Character { character } => character,
        other => panic!("{other:?}"),
    };
    character.archived = true;
    run(
        &mut store,
        ConversationCommand::SaveCharacter {
            command_id: "archive".into(),
            expected_revision: 1,
            picture: None,
            character,
        },
    );
    run(
        &mut store,
        ConversationCommand::SaveDraft {
            command_id: "draft".into(),
            expected_revision: 0,
            draft: ConversationDraft {
                conversation_id: thread.id.clone(),
                revision: 0,
                text: "unfinished".into(),
                reply_to: None,
            },
        },
    );
    drop(store);
    // When the profile reopens without any provider or credential.
    let mut store = ProfileStore::open(&dir.path().join("profile.sqlite")).unwrap();
    let reused = create(&mut store, "another-direct", ConversationKind::Direct);
    // Then character identity and both independent conversation/draft scopes survive.
    assert_eq!(reused.id, direct.id);
    assert_eq!(
        store.read_conversation(&thread.id).unwrap().participants,
        direct.participants
    );
    match run(
        &mut store,
        ConversationCommand::ListCharacters {
            after: None,
            query: "".into(),
            archived: Some(true),
        },
    ) {
        ConversationResult::Characters { page } => {
            assert_eq!(page.items.len(), 1);
            assert_eq!(page.items[0].revision, 2);
        }
        other => panic!("{other:?}"),
    }
    match run(
        &mut store,
        ConversationCommand::ReadDraft {
            conversation_id: thread.id,
        },
    ) {
        ConversationResult::Draft { draft } => assert_eq!(draft.text, "unfinished"),
        other => panic!("{other:?}"),
    }
    let mut character = person_get(&mut store);
    character.archived = false;
    run(
        &mut store,
        ConversationCommand::SaveCharacter {
            command_id: "restore".into(),
            expected_revision: 2,
            picture: None,
            character,
        },
    );
    assert!(!person_get(&mut store).archived);
}

#[test]
fn concurrent_identical_sends_deduplicate_and_stale_edits_conflict() {
    // Given two independent SQLite connections racing the same command.
    let (dir, store, owner) = fixture();
    drop(store);
    let path = dir.path().join("profile.sqlite");
    let barrier = Arc::new(Barrier::new(2));
    let command = ConversationCommand::SendTurn {
        turn: turn(&owner, "race"),
    };
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let path = path.clone();
            let barrier = barrier.clone();
            let command = command.clone();
            std::thread::spawn(move || {
                let mut store = ProfileStore::open(&path).unwrap();
                barrier.wait();
                store.conversation_command(&command, false).unwrap()
            })
        })
        .collect();
    // When both transactions are admitted concurrently.
    for handle in handles {
        assert!(matches!(
            handle.join().unwrap(),
            ConversationResult::Generation { .. }
        ));
    }
    // Then only one turn exists and a stale authored edit cannot overwrite its successor.
    let mut store = ProfileStore::open(&path).unwrap();
    assert_eq!(page(&mut store, &owner).items.len(), 2);
    let reference = MessageReference {
        id: MessageId("user-race".into()),
        revision: 1,
    };
    run(
        &mut store,
        ConversationCommand::EditMessage {
            command_id: "edit".into(),
            message: reference.clone(),
            text: "corrected".into(),
        },
    );
    let mut second = ProfileStore::open(&path).unwrap();
    assert!(matches!(
        second.conversation_command(
            &ConversationCommand::EditMessage {
                command_id: "stale".into(),
                message: reference,
                text: "lost update".into()
            },
            false
        ),
        Err(StorageError::Conflict)
    ));
    assert_eq!(
        store
            .read_conversation_message(&MessageId("user-race".into()))
            .unwrap()
            .text,
        "corrected"
    );
}

#[test]
fn delete_retains_frozen_source_and_draft_cas_rejects_stale_writes() {
    // Given completed authored text and a per-conversation saved draft.
    let (_dir, mut store, owner) = fixture();
    let generation = send(&mut store, &owner, "delete");
    finish(&mut store, &generation);
    let original = store
        .read_message_version(&generation.user_message_id, 1)
        .unwrap();
    let draft = ConversationDraft {
        conversation_id: owner.id.clone(),
        revision: 0,
        text: "draft".into(),
        reply_to: None,
    };
    run(
        &mut store,
        ConversationCommand::SaveDraft {
            command_id: "draft-one".into(),
            draft: draft.clone(),
            expected_revision: 0,
        },
    );
    // When the authored message is deleted and a stale draft is submitted.
    run(
        &mut store,
        ConversationCommand::DeleteMessage {
            command_id: "delete-one".into(),
            message: MessageReference {
                id: original.id.clone(),
                revision: 1,
            },
        },
    );
    assert!(matches!(
        store.conversation_command(
            &ConversationCommand::SaveDraft {
                command_id: "draft-stale".into(),
                draft,
                expected_revision: 0
            },
            false
        ),
        Err(StorageError::Conflict)
    ));
    // Then tombstone, original frozen source and unoverwritten draft are distinct.
    let current = store.read_conversation_message(&original.id).unwrap();
    assert_eq!(current.status, ConversationContentStatus::Deleted);
    assert!(current.text.is_empty());
    assert_eq!(
        store.read_message_version(&original.id, 1).unwrap(),
        original
    );
    match run(
        &mut store,
        ConversationCommand::ReadDraft {
            conversation_id: owner.id,
        },
    ) {
        ConversationResult::Draft { draft } => {
            assert_eq!(draft.revision, 1);
            assert_eq!(draft.text, "draft");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn bounded_pages_literal_search_and_trace_chunks_reconstruct_actual_content() {
    // Given more saved content than one list/history page and a multi-row prompt.
    let (_dir, mut store, owner) = fixture();
    for index in 0..31 {
        person(&mut store, &format!("p-{index:02}"));
        create(
            &mut store,
            &format!("t-{index:02}"),
            ConversationKind::Thread,
        );
    }
    for index in 0..22 {
        let current = store.read_conversation(&owner.id).unwrap();
        let generation = send(&mut store, &current, &format!("page-{index:02}"));
        finish(&mut store, &generation);
    }
    let current = store.read_conversation(&owner.id).unwrap();
    let generation = send(&mut store, &current, "trace");
    let actual = "実際の入力".repeat(2000);
    store
        .record_conversation_request(&GenerationRequestRecord {
            command_id: "long-request".into(),
            generation_id: generation.id.clone(),
            prompt: actual.clone(),
            request: actual.clone(),
            started_at_ms: 10.0,
        })
        .unwrap();
    // When bounded pages and trace cursors are followed.
    let first = page(&mut store, &owner);
    assert_eq!(first.items.len(), 40);
    let second = match run(
        &mut store,
        ConversationCommand::ReadMessages {
            conversation_id: owner.id.clone(),
            before: first.next,
            query: "".into(),
        },
    ) {
        ConversationResult::Messages { page } => page,
        other => panic!("{other:?}"),
    };
    assert_eq!(second.items.len(), 6);
    assert!(first
        .items
        .iter()
        .all(|a| second.items.iter().all(|b| a.id != b.id)));
    let mut after = None;
    let mut prompt = String::new();
    let mut request = String::new();
    loop {
        match run(
            &mut store,
            ConversationCommand::ReadTrace {
                id: generation.id.clone(),
                after,
            },
        ) {
            ConversationResult::Trace { page } => {
                assert!(page.items.len() <= 40);
                for row in page.items {
                    match row.kind {
                        ConversationTraceKind::Prompt => prompt.push_str(&row.content),
                        ConversationTraceKind::Request => request.push_str(&row.content),
                        other => panic!("{other:?}"),
                    }
                }
                after = page.next;
                if after.is_none() {
                    break;
                }
            }
            other => panic!("{other:?}"),
        }
    }
    // Then no actual text is summarized or truncated and list/search bounds hold.
    assert_eq!(prompt, actual);
    assert_eq!(request, actual);
    match run(
        &mut store,
        ConversationCommand::ListCharacters {
            after: None,
            query: "".into(),
            archived: None,
        },
    ) {
        ConversationResult::Characters { page } => {
            assert_eq!(page.items.len(), 30);
            assert!(page.next.is_some());
        }
        other => panic!("{other:?}"),
    }
    match run(
        &mut store,
        ConversationCommand::ListConversations {
            after: None,
            query: "".into(),
        },
    ) {
        ConversationResult::Conversations { page } => {
            assert_eq!(page.items.len(), 30);
            assert!(page.next.is_some());
        }
        other => panic!("{other:?}"),
    }
    match run(
        &mut store,
        ConversationCommand::ReadMessages {
            conversation_id: owner.id,
            before: None,
            query: "%".into(),
        },
    ) {
        ConversationResult::Messages { page } => assert!(page.items.is_empty()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn conversation_previews_are_bounded_original_text_and_do_not_reveal_deleted_content() {
    let (_dir, mut store, owner) = fixture();
    create(&mut store, "empty", ConversationKind::Thread);
    let generation = send(&mut store, &owner, "preview");
    start(&mut store, &generation);
    let text = "🌱".repeat(200);
    store
        .append_conversation_delta(&GenerationDelta {
            command_id: "preview-delta".into(),
            generation_id: generation.id.clone(),
            sequence: 1,
            text: text.clone(),
            at_ms: 11.0,
        })
        .unwrap();
    store
        .finish_conversation_generation(&GenerationFinish {
            command_id: "preview-finish".into(),
            generation_id: generation.id.clone(),
            outcome: GenerationOutcome::Complete { response: text },
            finished_at_ms: 12.0,
        })
        .unwrap();
    let list = |store: &mut ProfileStore| match run(
        store,
        ConversationCommand::ListConversations {
            after: None,
            query: String::new(),
        },
    ) {
        ConversationResult::Conversations { page } => page,
        other => panic!("{other:?}"),
    };
    let holding = |store: &mut ProfileStore, words: &str| {
        let query = ConversationCommand::ListConversations {
            after: None,
            query: words.into(),
        };
        match run(store, query) {
            ConversationResult::Conversations { page } => page.items.len(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(holding(&mut store, "🌱"), 1, "found by what was said in it");
    let page = list(&mut store);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.previews.len(), 1);
    let preview = &page.previews[0];
    assert_eq!(preview.conversation_id, owner.id);
    assert_eq!(preview.message_id, generation.assistant_message_id);
    assert_eq!(preview.text, "🌱".repeat(160));
    assert_eq!(preview.status, ConversationContentStatus::Complete);
    let original = store
        .read_conversation_message(&preview.message_id)
        .unwrap();
    assert_eq!(preview.created_at_ms, original.created_at_ms);
    run(
        &mut store,
        ConversationCommand::DeleteMessage {
            command_id: "delete-preview".into(),
            message: MessageReference {
                id: original.id,
                revision: original.revision,
            },
        },
    );
    let deleted = list(&mut store);
    assert_eq!(
        deleted.previews[0].status,
        ConversationContentStatus::Deleted
    );
    assert!(deleted.previews[0].text.is_empty());
}

#[test]
fn a_discarded_thread_keeps_neither_the_text_nor_the_source_of_a_message() {
    let (_dir, mut store, owner) = fixture();
    let mut said = turn(&owner, "one");
    said.sources = vec![explanation_source()];
    run(&mut store, ConversationCommand::SendTurn { turn: said.clone() });
    let read = |store: &ProfileStore| store.read_conversation_message(&said.user_message_id).unwrap();
    let before = read(&store);
    assert_eq!(before.sources, said.sources);
    let owner = store.read_conversation(&owner.id).unwrap();
    run(
        &mut store,
        ConversationCommand::DiscardConversation {
            command_id: "discard".into(),
            id: owner.id,
            expected_revision: owner.revision,
        },
    );
    let after = read(&store);
    assert_eq!((after.text.as_str(), after.sources), ("", vec![]));
    assert_eq!(after.status, ConversationContentStatus::Deleted);
    assert_eq!(after.revision, before.revision + 1);
}

#[test]
fn corrupt_rows_and_oversized_inputs_fail_without_partial_admission() {
    // Given a valid profile and an oversized turn.
    let (dir, mut store, owner) = fixture();
    let mut oversized = turn(&owner, "oversized");
    oversized.text = "x".repeat(CONVERSATION_TEXT_BYTES + 1);
    assert!(store
        .conversation_command(&ConversationCommand::SendTurn { turn: oversized }, false)
        .is_err());
    assert!(page(&mut store, &owner).items.is_empty());
    let generation = send(&mut store, &owner, "corrupt");
    let db = Connection::open(dir.path().join("profile.sqlite")).unwrap();
    // When a persisted row's text no longer agrees with its native content hash.
    db.execute(
        "UPDATE conversation_messages SET data=json_set(data,'$.text','tampered') WHERE id=?1",
        [&generation.user_message_id.0],
    )
    .unwrap();
    // Then current reads/context reject corruption rather than exposing invented content.
    assert!(matches!(
        store.read_conversation_message(&generation.user_message_id),
        Err(StorageError::Invalid(_))
    ));
    assert!(store
        .conversation_generation_context(&generation.id)
        .is_err());
    db.execute(
        "UPDATE characters SET data='not json' WHERE id='person'",
        [],
    )
    .unwrap();
    assert!(store
        .conversation_command(
            &ConversationCommand::GetCharacter {
                id: CharacterId("person".into())
            },
            false
        )
        .is_err());
}

#[test]
fn provider_configuration_and_runtime_only_actions_never_persist_credentials() {
    // Given an ordinary provider configuration save with a session-ready projection.
    let (dir, mut store, _) = fixture();
    let command = ConversationCommand::SaveProviderSettings {
        command_id: "provider".into(),
        expected_revision: 0,
        endpoint: "https://provider.invalid/v1".into(),
        model: "actual-model".into(),
    };
    match store.conversation_command(&command, true).unwrap() {
        ConversationResult::ProviderSettings { settings } => {
            assert!(settings.session_credential_ready)
        }
        other => panic!("{other:?}"),
    }
    let secret = "never-store-this-token";
    // When credential dispatch is attempted at the content boundary and then reopened.
    assert!(store
        .conversation_command(
            &ConversationCommand::SetSessionCredential {
                credential: Some(secret.into())
            },
            false
        )
        .is_err());
    drop(store);
    let mut store = ProfileStore::open(&dir.path().join("profile.sqlite")).unwrap();
    // Then only configuration survives, and readiness reflects this new session.
    match store.conversation_command(&command, false).unwrap() {
        ConversationResult::ProviderSettings { settings } => {
            assert!(!settings.session_credential_ready);
            assert_eq!(settings.model, "actual-model");
        }
        other => panic!("{other:?}"),
    }
    let db = Connection::open(dir.path().join("profile.sqlite")).unwrap();
    let persisted: String = db
        .query_row("SELECT data FROM conversation_provider", [], |r| r.get(0))
        .unwrap();
    assert!(!persisted.contains(secret));
    let receipt: String = db
        .query_row(
            "SELECT result FROM conversation_receipts WHERE command_id='provider'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!receipt.contains("true"));
}

fn portrait(key: &str) -> AuthoredMedia {
    AuthoredMedia {
        id: AuthoredMediaId(key.into()),
        kind: MaterialMediaKind::Image,
        name: "portrait.png".into(),
        mime_type: "image/png".into(),
        byte_length: 12,
    }
}

fn replies(
    store: &mut ProfileStore,
    owner: &Conversation,
) -> Vec<(u32, ConversationContentStatus)> {
    page(store, owner)
        .items
        .iter()
        .map(|item| (item.revision, item.status))
        .collect()
}

#[test]
fn a_picture_stays_with_its_character_and_leaves_the_history_as_it_is() {
    let (dir, mut store, thread) = fixture();
    let finished = send(&mut store, &thread, "finished");
    finish(&mut store, &finished);
    let owner = store.read_conversation(&thread.id).unwrap();
    let active = send(&mut store, &owner, "active");
    let before = replies(&mut store, &thread);
    let person = person_get(&mut store);
    let save = ConversationCommand::SaveCharacter {
        command_id: "portrait".into(),
        expected_revision: person.revision,
        character: person.clone(),
        picture: Some(MaterialMediaImport {
            path: "/picked/portrait.png".into(),
            kind: MaterialMediaKind::Image,
            name: "portrait.png".into(),
            segment: None,
            audio_binding: None,
        }),
    };
    assert!(store.conversation_command(&save, false).is_err());
    let image = portrait("media-portrait");
    store.save_character_picture(&save, &image).unwrap();
    assert_eq!(replies(&mut store, &thread), before);
    store.conversation_generation_context(&active.id).unwrap();
    drop(store);

    let mut store = ProfileStore::open(&dir.path().join("profile.sqlite")).unwrap();
    let saved = person_get(&mut store);
    assert_eq!(saved.picture, Some(image.id.clone()));
    let listed = match run(
        &mut store,
        ConversationCommand::ListConversations {
            after: None,
            query: String::new(),
        },
    ) {
        ConversationResult::Conversations { page } => page.pictures,
        other => panic!("{other:?}"),
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].character_id, saved.id);
    assert_eq!(listed[0].picture, image.id);
    assert!(store.unreferenced_authored_media(8).unwrap().is_empty());
    assert!(matches!(
        store.forget_authored_media(&image.id),
        Err(StorageError::Conflict)
    ));

    run(
        &mut store,
        ConversationCommand::SaveCharacter {
            command_id: "no-portrait".into(),
            expected_revision: saved.revision,
            picture: None,
            character: Character {
                picture: None,
                ..saved
            },
        },
    );
    assert_eq!(person_get(&mut store).picture, None);
    assert_eq!(store.unreferenced_authored_media(8).unwrap(), vec![image]);
}

#[test]
fn a_character_cannot_name_a_picture_that_is_missing_or_no_image() {
    let (_dir, mut store, _thread) = fixture();
    let mut sound = portrait("media-sound");
    sound.kind = MaterialMediaKind::Audio;
    store.register_authored_media(&sound).unwrap();
    let person = person_get(&mut store);
    for key in ["media-unknown", "media-sound"] {
        assert!(
            store
                .conversation_command(
                    &ConversationCommand::SaveCharacter {
                        command_id: format!("wrong-{key}"),
                        expected_revision: person.revision,
                        picture: None,
                        character: Character {
                            picture: Some(AuthoredMediaId(key.into())),
                            ..person.clone()
                        },
                    },
                    false,
                )
                .is_err()
        );
    }
    assert_eq!(person_get(&mut store), person);
}
