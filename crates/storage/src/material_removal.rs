use crate::{
    devices::{EntryKind, append, put_payload},
    material::insert_material,
    material_identity::digest,
    material_read::read_material,
    material_receipts::{receipt, Receipt},
    material_validation::bounded,
    ProfileStore, StorageError,
};
use mlearn_core::{MaterialContent, MaterialId, MaterialRemoval, MaterialRemove};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

/// How long the content of a removed item is kept, in seconds.
const KEPT: i64 = 30 * 24 * 60 * 60;

impl ProfileStore {
    /// Takes a removal back, as long as the content is kept.
    pub fn restore_material(
        &mut self,
        command_id: &str,
        id: &MaterialId,
    ) -> Result<u32, StorageError> {
        bounded(command_id, 128)?;
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let revision = restore_in_transaction(&tx, command_id, &id.0)?;
        tx.commit()?;
        Ok(revision)
    }

    pub fn remove_material(
        &mut self,
        command: &MaterialRemove,
    ) -> Result<MaterialRemoval, StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let result = remove_in_transaction(&tx, command)?;
        tx.commit()?;
        Ok(result)
    }
}

pub(crate) fn remove_in_transaction(
    tx: &Connection,
    command: &MaterialRemove,
) -> Result<MaterialRemoval, StorageError> {
    bounded(&command.command_id, 128)?;
    bounded(&command.id.0, 512)?;
    let digest = digest("remove", &serde_json::to_vec(command)?);
    if let Some(previous) = receipt(tx, &command.command_id, &digest)? {
        return match (previous.material_id, previous.revision) {
            (Some(id), Some(revision)) if id == command.id.0 => Ok(MaterialRemoval {
                id: command.id.clone(),
                committed_revision: revision,
            }),
            _ => Err(StorageError::Invalid(
                "Invalid Material removal receipt".into(),
            )),
        };
    }
    let current = read_material(tx, &command.id)?;
    if current.revision != command.expected_revision {
        return Err(StorageError::Conflict);
    }
    let revision = current
        .revision
        .checked_add(1)
        .ok_or_else(|| StorageError::Invalid("Material revision exhausted".into()))?;
    tombstone(tx, &command.id.0, revision)?;
    let target = format!("material:{}", command.id.0);
    // Names the last change seen here, so the other device can tell which of its edits were not.
    let after: Option<String> = tx.query_row(
        "SELECT command_id FROM device_journal WHERE target=?1 ORDER BY sequence DESC LIMIT 1",
        [&target],
        |r| r.get(0),
    ).optional()?;
    append(tx, EntryKind::MaterialRemove, &command.command_id, &json!({"id": command.id, "after": after}),
        Some(&target), None)?;
    Receipt {
        digest,
        material_id: Some(command.id.0.clone()),
        revision: Some(revision),
        reused: false,
        duplicate_ids: vec![],
    }
    .write(tx, &command.command_id)?;
    Ok(MaterialRemoval {
        id: command.id.clone(),
        committed_revision: revision,
    })
}

pub(crate) fn tombstone(tx: &Connection, id: &str, revision: u32) -> Result<(), StorageError> {
    // Review admissions, schedules, claims and observations have their own
    // lifetimes. Removing authored Material cannot erase those owners.
    forget_old(tx)?;
    tx.execute(
        "INSERT INTO material_removals(id,revision,removed_at,excluded,content)
         SELECT id,?2,unixepoch(),excluded,content FROM materials WHERE id=?1",
        params![id, revision],
    )?;
    tx.execute("DELETE FROM materials WHERE id=?1", [id])?;
    Ok(())
}

/// Lets go of what was removed too long ago, and with it of the files only that used.
pub(crate) fn forget_old(tx: &Connection) -> Result<(), StorageError> {
    let old = "content IS NOT NULL AND removed_at<=unixepoch()-?1";
    tx.execute(
        &format!(
            "DELETE FROM material_assets WHERE material_id IN
                (SELECT id FROM material_removals WHERE {old})"
        ),
        [KEPT],
    )?;
    tx.execute(
        &format!("UPDATE material_removals SET content=NULL,excluded=NULL WHERE {old}"),
        [KEPT],
    )?;
    Ok(())
}

/// Takes the learner's removal back and returns the new revision. The journal gives it a later
/// clock than the removal, so it wins on every device.
pub(crate) fn restore_in_transaction(
    tx: &Connection,
    command_id: &str,
    id: &str,
) -> Result<u32, StorageError> {
    let kept: Option<(bool, String)> = tx
        .query_row(
            "SELECT excluded,content FROM material_removals WHERE id=?1 AND content IS NOT NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (excluded, content) = kept
        .ok_or_else(|| StorageError::Invalid("The content of this item is no longer kept".into()))?;
    let content: MaterialContent = serde_json::from_str(&content)?;
    let payload = put_payload(tx, id, &content, excluded, None)?;
    let revision = bring_back(tx, id, &content, excluded)?;
    let target = format!("material:{id}");
    append(tx, EntryKind::MaterialRestore, command_id, &payload, Some(&target), None)?;
    Ok(revision)
}

/// Puts an item in the place of its tombstone.
pub(crate) fn bring_back(
    tx: &Connection,
    id: &str,
    content: &MaterialContent,
    excluded: bool,
) -> Result<u32, StorageError> {
    let (removed, kept): (u32, Option<String>) = tx.query_row(
        "DELETE FROM material_removals WHERE id=?1 RETURNING revision,content",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let revision = removed
        .checked_add(1)
        .ok_or_else(|| StorageError::Invalid("Material revision exhausted".into()))?;
    insert_material(tx, id, content, &[])?;
    tx.execute(
        "UPDATE materials SET revision=?2,excluded=?3 WHERE id=?1",
        params![id, revision, excluded],
    )?;
    let kept: Option<MaterialContent> = kept.as_deref().map(serde_json::from_str).transpose()?;
    if kept.as_ref() == Some(content) {
        // An item that was as it had been imported still is, so a newer file goes on updating it.
        tx.execute(
            "UPDATE exchange_origins SET imported_revision=?2
             WHERE material_id=?1 AND imported_revision=?3-1",
            params![id, revision, removed],
        )?;
    }
    Ok(revision)
}
