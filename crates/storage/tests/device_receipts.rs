#[path = "support/review.rs"]
mod support;
use mlearn_core::*;
use mlearn_storage::{EntryKind, JournalEntry, ProfileStore};
use sha2::{Digest, Sha256};
use support::*;

const SECRET: [u8; 32] = [3; 32];

fn paired(dir: &tempfile::TempDir, name: &str) -> (ProfileStore, String) {
    let store = ProfileStore::open(&dir.path().join(name)).unwrap();
    let peer = format!("{:x}", Sha256::digest(SECRET));
    store.pair_device(&peer, &SECRET, name == "b").unwrap();
    (store, peer)
}

fn deliver(to: &mut ProfileStore, peer: &str, entries: &[JournalEntry]) {
    for entry in entries {
        if entry.kind == EntryKind::Claim {
            to.admit_claim(&entry.claim().unwrap(), Some((entry.clock, peer))).unwrap();
        } else {
            to.receive_entry(peer, entry).unwrap();
        }
    }
}

fn sync(from: &mut ProfileStore, to: &mut ProfileStore, peer: &str) -> Vec<JournalEntry> {
    let mut sent = Vec::new();
    loop {
        let (end, batch) = from.device_batch(peer, false).unwrap();
        if batch.is_empty() {
            return sent;
        }
        deliver(to, peer, &batch);
        from.acknowledge_device(peer, end, false).unwrap();
        sent.extend(batch);
    }
}

fn state(store: &ProfileStore, capability: &str) -> (Option<bool>, Option<bool>, String) {
    let projection = store.knowledge(&[key(capability)]).unwrap().remove(0);
    (projection.claim, projection.assessed, projection.status)
}

fn edit(store: &mut ProfileStore, id: &MaterialId, command: &str, notes: &str) {
    let material = store.material(id).unwrap();
    store
        .update_material(&MaterialEdit {
            command_id: command.into(),
            id: id.clone(),
            expected_revision: material.revision,
            content: MaterialContent { notes: notes.into(), ..material.content },
            excluded: false,
            media_imports: vec![],
        })
        .unwrap();
}

#[test]
fn review_paused_on_one_device_resumes_on_the_other_without_double_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let item = admission(&mut a, "authored");
    let session = start(&mut a, "session", std::slice::from_ref(&item), practice(std::slice::from_ref(&item)));
    let session = reveal(&mut a, &session, "reveal");
    let paused = a
        .review_apply(&ReviewCommand::Pause { mutation: mutation(&session, "pause") }, 101)
        .unwrap()
        .session;
    let sent_a = sync(&mut a, &mut b, &peer);
    assert!(sent_a.iter().any(|e| e.kind == EntryKind::ReviewStart));
    assert_eq!(b.material(&material_id(&item)).unwrap(), a.material(&material_id(&item)).unwrap());
    assert_eq!(b.review_session(&paused.id).unwrap(), paused);

    let resumed = b
        .review_apply(&ReviewCommand::Resume { mutation: mutation(&paused, "resume") }, 103)
        .unwrap()
        .session;
    let finished = submit(&mut b, &resumed, "submit");
    let sent_b = sync(&mut b, &mut a, &peer);
    assert_eq!(a.review_session(&finished.id).unwrap(), finished);
    let evidence = |store: &ProfileStore| state(store, "meaning");
    assert_eq!(evidence(&a).1, Some(true));
    assert_eq!(evidence(&a), evidence(&b));

    // Redelivering everything changes nothing and records no conflict.
    deliver(&mut b, &peer, &sent_a);
    deliver(&mut a, &peer, &sent_b);
    assert_eq!(b.review_session(&finished.id).unwrap(), finished);
    assert_eq!(evidence(&a), evidence(&b));
    assert!(a.device_conflicts().unwrap().is_empty());
    assert!(b.device_conflicts().unwrap().is_empty());
}

#[test]
fn offline_removal_beats_concurrent_edit_and_never_resurrects() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let removed = material_id(&admission(&mut a, "removed"));
    let shared = material_id(&admission(&mut a, "shared"));
    sync(&mut a, &mut b, &peer);

    // Offline: A edits what B removes; both edit the shared item.
    edit(&mut a, &removed, "a-edit-removed", "kept?");
    let revision = b.material(&removed).unwrap().revision;
    b.remove_material(&MaterialRemove { command_id: "b-remove".into(), id: removed.clone(), expected_revision: revision })
        .unwrap();
    edit(&mut a, &shared, "a-edit", "from a");
    edit(&mut b, &shared, "b-edit", "from b");
    sync(&mut a, &mut b, &peer);
    sync(&mut b, &mut a, &peer);

    for store in [&a, &b] {
        assert!(store.material(&removed).is_err(), "removal resurrected");
    }
    assert_eq!(a.material(&shared).unwrap().content.notes, b.material(&shared).unwrap().content.notes);
    // The superseded shared edit, plus the removed item's lost edit listed on both devices.
    let conflicts = [a.device_conflicts().unwrap(), b.device_conflicts().unwrap()].concat();
    assert_eq!(conflicts.len(), 3, "{conflicts:?}");
    assert!(conflicts
        .iter()
        .all(|c| (c.kind, c.reason) == (DeviceConflictKind::Material, DeviceConflictReason::Superseded)));

    // Only an explicit re-create brings the phrase back, as a new item on both devices.
    let recreated = material_id(&admission(&mut b, "removed again"));
    sync(&mut b, &mut a, &peer);
    assert_ne!(recreated, removed);
    assert!(a.material(&recreated).is_ok());
    assert!(a.material(&removed).is_err());
}

#[test]
fn edit_lost_to_offline_removal_is_listed_on_both_devices() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let id = material_id(&admission(&mut a, "river"));
    sync(&mut a, &mut b, &peer);

    edit(&mut a, &id, "a-edit", "offline notes");
    let revision = b.material(&id).unwrap().revision;
    b.remove_material(&MaterialRemove { command_id: "b-remove".into(), id: id.clone(), expected_revision: revision })
        .unwrap();
    sync(&mut b, &mut a, &peer);
    sync(&mut a, &mut b, &peer);

    for store in [&a, &b] {
        assert!(store.material(&id).is_err(), "removal resurrected");
        let conflicts = store.device_conflicts().unwrap();
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        assert_eq!((conflicts[0].kind, conflicts[0].reason), (DeviceConflictKind::Material, DeviceConflictReason::Superseded));
    }

    // An edit the remover had already seen is not a conflict.
    let seen = material_id(&admission(&mut a, "harbour"));
    edit(&mut a, &seen, "a-edit-seen", "seen");
    sync(&mut a, &mut b, &peer);
    let revision = b.material(&seen).unwrap().revision;
    b.remove_material(&MaterialRemove { command_id: "b-remove-seen".into(), id: seen, expected_revision: revision })
        .unwrap();
    sync(&mut b, &mut a, &peer);
    assert_eq!(a.device_conflicts().unwrap().len(), 1);
    assert_eq!(b.device_conflicts().unwrap().len(), 1);
}

#[test]
fn concurrent_claims_keep_the_newest_and_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, peer) = paired(&dir, "a");
    let (mut b, _) = paired(&dir, "b");
    let change = |id: &str, claim| ClaimChange { key: key("reading"), command_id: id.into(), claim };
    a.change_claim(&change("first", Some(true))).unwrap();
    sync(&mut a, &mut b, &peer);
    a.change_claim(&change("a-unknown", Some(false))).unwrap();
    b.change_claim(&change("b-clear", None)).unwrap();
    sync(&mut a, &mut b, &peer);
    sync(&mut b, &mut a, &peer);
    let reading = state(&a, "reading");
    assert_eq!(reading, state(&b, "reading"));
    // Equal clocks: the larger command identity wins on both devices.
    assert_eq!(reading.0, None);

    drop(a);
    let mut a = ProfileStore::open(&dir.path().join("a")).unwrap();
    assert_eq!(a.device_key(&peer).unwrap(), (SECRET.to_vec(), false));
    assert!(a.change_claim(&change("first", Some(false))).is_err(), "command identity reused");
    a.change_claim(&change("first", Some(true))).unwrap();
    assert_eq!(state(&a, "reading"), reading);

    let (_, batch) = a.device_batch(&peer, false).unwrap();
    assert!(batch.is_empty(), "nothing new to send after restart");
    let mut forged = JournalEntry {
        kind: EntryKind::Claim,
        command_id: "other".into(),
        payload: serde_json::to_value(change("b-clear", None)).unwrap(),
        clock: 1,
    };
    assert!(forged.claim().is_err());
    forged.command_id = "b-clear".into();
    assert!(forged.claim().is_ok());

    a.unpair_device(&peer).unwrap();
    assert!(a.device_key(&peer).is_err());
    assert!(a.device_peers().unwrap().is_empty());
}
