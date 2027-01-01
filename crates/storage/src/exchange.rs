//! Origins of exchanged Material, the external review history they carried and the
//! memberships of Material in external stores. One record commits all of it or none.
use crate::{
    ProfileStore, StorageError,
    devices::{append_import, put_payload},
    material::{insert_material, update},
    material_identity::identity,
    material_media::{ATTACHMENTS, PreparedAuthoredMedia, prepared_content},
    material_read::read_material,
    material_validation::bounded,
};
use mlearn_core::{
    ExchangeFormat, ExternalStorageRef, ImportedReview, Material, MaterialContent, MaterialEdit,
    MaterialId, MaterialMediaImport,
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

/// More than this about one item is not kept with it.
pub const PAYLOAD_BYTES: usize = 65_536;
/// How the origin of a note from Anki starts.
pub const ANKI_NOTE: &str = "anki:note:";

/// Anki, as a store that can hold cards.
#[must_use]
pub fn anki_storage() -> ExternalStorageRef {
    ExternalStorageRef {
        provider_id: "anki".into(),
        label: "Anki".into(),
    }
}

/// The text a source record supplies. A field its mapping does not name is None, and an update
/// leaves that field as it is here.
#[derive(Clone, Default)]
pub struct ExchangeText {
    pub phrase: String,
    pub sound: Option<String>,
    pub meaning: Option<String>,
    pub context: Option<String>,
    pub notes: Option<String>,
    pub examples: Option<Vec<String>>,
}

impl ExchangeText {
    fn apply(&self, content: &mut MaterialContent) {
        if content.phrase != self.phrase {
            content.phrase.clone_from(&self.phrase);
            // A recording bound to the old phrase no longer says this one.
            for attachment in &mut content.attachments {
                attachment.audio_binding = None;
            }
        }
        for (field, supplied) in [
            (&mut content.sound, &self.sound),
            (&mut content.meaning, &self.meaning),
            (&mut content.context, &self.context),
            (&mut content.notes, &self.notes),
        ] {
            if let Some(supplied) = supplied {
                field.clone_from(supplied);
            }
        }
        if let Some(examples) = &self.examples {
            content.examples.clone_from(examples);
        }
    }
}

/// One source record mapped onto Material, with everything that must commit with it.
pub struct ExchangeRecord {
    pub origin: String,
    pub format: ExchangeFormat,
    /// The identity to keep when the source carried a v3 Material identity.
    pub material_id: Option<MaterialId>,
    /// The whole item, when the record creates one.
    pub content: MaterialContent,
    /// What the record changes, when it updates an item that is already here.
    pub text: ExchangeText,
    pub media_imports: Vec<MaterialMediaImport>,
    /// Source data without a v3 owner, kept for inspection and re-export.
    pub payload: serde_json::Value,
    pub peer_modified: Option<i64>,
    /// Names the way the source was read. Another way changes an item that is still as it was read.
    pub read_by: String,
    /// Earlier origins the source carried for the same item (an archive's Anki origin).
    pub linked: Vec<(String, ExchangeFormat, serde_json::Value)>,
    pub membership: Option<(ExternalStorageRef, String)>,
    /// The source is left out: the item stays, and is not asked.
    pub excluded: bool,
    pub now_ms: i64,
}

impl ExchangeRecord {
    /// What the item is about, as the source is read now. An item that was captured from a text
    /// keeps the word it was captured for.
    fn meant(&self, content: &mut MaterialContent) {
        if self.read_by.is_empty() || content.source.is_some() {
            return;
        }
        if content.target_id != self.content.target_id {
            content.sense = None;
        }
        content.package_id.clone_from(&self.content.package_id);
        content.target_id.clone_from(&self.content.target_id);
        content
            .package_revision
            .clone_from(&self.content.package_revision);
        for binding in content
            .attachments
            .iter_mut()
            .filter_map(|one| one.audio_binding.as_mut())
        {
            binding.package_id.clone_from(&self.content.package_id);
            binding.target_id.clone_from(&self.content.target_id);
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExchangeOutcome {
    Created,
    /// Already present: linked to the existing Material, nothing rewritten.
    Reused,
    /// The supplied fields changed. `left_out` names media the item had no room for.
    Updated {
        left_out: Vec<String>,
    },
    /// The peer and this profile both changed it; the local Material is kept.
    Conflict,
}

#[derive(Clone, Debug)]
pub struct ExchangeLink {
    pub material_id: MaterialId,
    pub peer_modified: Option<i64>,
    pub current: bool,
    /// How often the source was read in another way, and the name of the last one.
    pub read: (u32, String),
}

pub struct ExchangeEntry {
    pub material: Material,
    pub origins: Vec<(String, ExchangeFormat, serde_json::Value)>,
    pub reviews: Vec<(String, String, ImportedReview)>,
}

pub(crate) fn format_name(format: ExchangeFormat) -> &'static str {
    match format {
        ExchangeFormat::MlearnArchive => "mlearn_archive",
        ExchangeFormat::Anki => "anki",
    }
}

pub(crate) fn parse_format(value: &str) -> Result<ExchangeFormat, StorageError> {
    match value {
        "mlearn_archive" => Ok(ExchangeFormat::MlearnArchive),
        "anki" => Ok(ExchangeFormat::Anki),
        _ => Err(StorageError::Invalid("Unknown exchange format".into())),
    }
}

fn material_exists(db: &Connection, id: &str) -> Result<bool, StorageError> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM materials WHERE id=?1)",
        [id],
        |r| r.get(0),
    )?)
}

fn link(db: &Connection, origin: &str) -> Result<Option<ExchangeLink>, StorageError> {
    let row: Option<(String, u32, _, _)> = db
        .query_row(
            "SELECT material_id,imported_revision,peer_modified,read_n,read_by FROM exchange_origins WHERE origin=?1",
            [origin],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, (r.get(3)?, r.get(4)?))),
        )
        .optional()?;
    let Some((material_id, imported, peer_modified, read)) = row else {
        return Ok(None);
    };
    let revision: Option<u32> = db
        .query_row(
            "SELECT revision FROM materials WHERE id=?1",
            [&material_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Some(ExchangeLink {
        material_id: MaterialId(material_id),
        peer_modified,
        current: revision == Some(imported),
        read,
    }))
}

fn write_origin(
    db: &Connection,
    record: &ExchangeRecord,
    material_id: &str,
    current: bool,
    read_n: u32,
) -> Result<(), StorageError> {
    let encode = |payload: &serde_json::Value| -> Result<String, StorageError> {
        let payload = serde_json::to_string(payload)?;
        if payload.len() > PAYLOAD_BYTES {
            return Err(StorageError::Invalid(
                "Exchange payload exceeds 64 KiB".into(),
            ));
        }
        Ok(payload)
    };
    let revision: u32 = db.query_row(
        "SELECT CASE WHEN ?2 THEN revision ELSE 0 END FROM materials WHERE id=?1",
        params![material_id, current],
        |r| r.get(0),
    )?;
    db.execute(
        "INSERT INTO exchange_origins(origin,format,material_id,imported_revision,peer_modified,payload,imported_at,read_n,read_by)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(origin) DO UPDATE SET
         imported_revision=excluded.imported_revision,peer_modified=excluded.peer_modified,payload=excluded.payload,
         read_n=excluded.read_n,read_by=excluded.read_by",
        params![record.origin, format_name(record.format), material_id, revision, record.peer_modified, encode(&record.payload)?, record.now_ms, read_n, record.read_by],
    )?;
    for (origin, format, payload) in &record.linked {
        bounded(origin, 256)?;
        db.execute(
            "INSERT OR IGNORE INTO exchange_origins(origin,format,material_id,imported_revision,peer_modified,payload,imported_at)
             VALUES(?1,?2,?3,?4,NULL,?5,?6)",
            params![origin, format_name(*format), material_id, revision, encode(payload)?, record.now_ms],
        )?;
    }
    Ok(())
}

/// The origin of an imported item, sent with the item.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceivedOrigin {
    origin: String,
    format: String,
    peer_modified: Option<i64>,
    payload: serde_json::Value,
    imported_at: i64,
    read_n: u32,
    read_by: String,
}

impl ReceivedOrigin {
    fn of(record: &ExchangeRecord, read_n: u32) -> Self {
        Self {
            origin: record.origin.clone(),
            format: format_name(record.format).into(),
            peer_modified: record.peer_modified,
            payload: record.payload.clone(),
            imported_at: record.now_ms,
            read_n,
            read_by: record.read_by.clone(),
        }
    }

    pub(crate) fn read(db: &Connection, origin: &str) -> Result<Self, StorageError> {
        type Row = (String, Option<i64>, String, i64, u32, String);
        let (format, peer_modified, payload, imported_at, read_n, read_by): Row = db.query_row(
            "SELECT format,peer_modified,payload,imported_at,read_n,read_by FROM exchange_origins WHERE origin=?1",
            [origin],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )?;
        Ok(Self {
            origin: origin.into(),
            format,
            peer_modified,
            payload: serde_json::from_str(&payload)?,
            imported_at,
            read_n,
            read_by,
        })
    }

    /// Journals an imported content. It is named by its age and content: the same file imported on
    /// two devices is one change, and of two files the newer one counts. Of the same file the later
    /// reading counts, by the same order as for its copied answers.
    pub(crate) fn journal(
        &self,
        tx: &Connection,
        id: &str,
        content: &MaterialContent,
        excluded: bool,
    ) -> Result<(), StorageError> {
        let command_id = format!(
            "exchange:{:020}:{:010}:{}:{:x}",
            self.peer_modified.unwrap_or(0).max(0),
            self.read_n,
            self.read_by,
            Sha256::digest(serde_json::to_vec(&(id, content))?)
        );
        append_import(
            tx,
            &command_id,
            &put_payload(tx, id, content, excluded, Some(self))?,
            &format!("material:{id}"),
        )
    }

    /// Links the item to its source. Only while the item has the content of that source does a
    /// newer file update it.
    fn link(
        &self,
        db: &Connection,
        material_id: &str,
        current: bool,
        peer: &str,
    ) -> Result<(), StorageError> {
        bounded(&self.origin, 256)?;
        parse_format(&self.format)?;
        db.execute(
            "INSERT INTO exchange_origins(origin,format,material_id,imported_revision,peer_modified,payload,imported_at,read_n,read_by,came)
             VALUES(?1,?2,?3,CASE WHEN ?7 THEN coalesce((SELECT revision FROM materials WHERE id=?3),0) ELSE 0 END,?4,?5,?6,?8,?9,?10)
             ON CONFLICT(origin) DO UPDATE SET imported_revision=excluded.imported_revision,
                peer_modified=excluded.peer_modified,payload=excluded.payload,read_n=excluded.read_n,
                read_by=excluded.read_by WHERE material_id=excluded.material_id",
            params![self.origin, self.format, material_id, self.peer_modified, serde_json::to_string(&self.payload)?, self.imported_at, current, self.read_n, self.read_by, peer],
        )?;
        if let Some(remote) = self.origin.strip_prefix(ANKI_NOTE)
            && material_exists(db, material_id)?
        {
            membership(db, material_id, &anki_storage(), remote)?;
        }
        Ok(())
    }

    /// The received content of its source is now the content of the item.
    pub(crate) fn applied(
        &self,
        db: &Connection,
        material_id: &str,
        peer: &str,
    ) -> Result<(), StorageError> {
        self.link(db, material_id, true, peer)
    }
}

/// An origin on its own: several sources can lead to one item, and an item the learner removed
/// must not come back from any of them.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SentOrigin {
    material_id: String,
    exchange: ReceivedOrigin,
    /// The digest of the item while it still has the content of this source.
    content: Option<String>,
}

fn content_digest(db: &Connection, material_id: &str) -> Result<Option<String>, StorageError> {
    let content: Option<String> = db
        .query_row(
            "SELECT content FROM materials WHERE id=?1",
            [material_id],
            |r| r.get(0),
        )
        .optional()?;
    content
        .map(|text| {
            let content: MaterialContent = serde_json::from_str(&text)?;
            Ok(format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&content)?)
            ))
        })
        .transpose()
}

impl SentOrigin {
    pub(crate) fn read(db: &Connection, origin: &str) -> Result<Self, StorageError> {
        let exchange = ReceivedOrigin::read(db, origin)?;
        let link = link(db, origin)?
            .ok_or_else(|| StorageError::Invalid("Unknown exchange origin".into()))?;
        let content = if link.current {
            content_digest(db, &link.material_id.0)?
        } else {
            None
        };
        Ok(Self {
            material_id: link.material_id.0,
            exchange,
            content,
        })
    }

    pub(crate) fn receive(&self, db: &Connection, peer: &str) -> Result<(), StorageError> {
        if link(db, &self.exchange.origin)?.is_some() {
            return Ok(());
        }
        bounded(&self.material_id, 512)?;
        let here = content_digest(db, &self.material_id)?;
        if here.is_none()
            && !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM material_removals WHERE id=?1)",
                [&self.material_id],
                |r| r.get(0),
            )?
        {
            return Err(StorageError::Invalid(
                "The item of this origin is not here yet".into(),
            ));
        }
        self.exchange.link(
            db,
            &self.material_id,
            here.is_some() && here == self.content,
            peer,
        )
    }
}

fn write_membership(
    db: &Connection,
    record: &ExchangeRecord,
    material_id: &str,
) -> Result<(), StorageError> {
    if let Some((provider, remote_id)) = &record.membership {
        membership(db, material_id, provider, remote_id)?;
    }
    Ok(())
}

/// The first number stays: the note in the running Anki is found by it, and a file that was written
/// from the same item has another one, which its origin keeps.
pub(crate) fn membership(
    db: &Connection,
    material_id: &str,
    provider: &ExternalStorageRef,
    remote_id: &str,
) -> Result<(), StorageError> {
    bounded(&provider.provider_id, 128)?;
    bounded(&provider.label, 128)?;
    bounded(remote_id, 128)?;
    db.execute(
        "INSERT INTO external_memberships(material_id,provider_id,label,remote_id) VALUES(?1,?2,?3,?4)
         ON CONFLICT(material_id,provider_id) DO UPDATE SET label=excluded.label",
        params![material_id, provider.provider_id, provider.label, remote_id],
    )?;
    Ok(())
}

fn derived_id(origin: &str) -> String {
    format!(
        "material-{:x}",
        Sha256::digest(format!("exchange:{origin}"))
    )
}

/// An item with the same content that is already here. Another note about the same word is an item
/// of its own.
fn same_item(
    tx: &Connection,
    record: &ExchangeRecord,
    value: &MaterialContent,
) -> Result<Option<String>, StorageError> {
    let first = |sql: &str, identity: &[u8]| tx.query_row(sql, [identity], |r| r.get(0)).optional();
    if !record.origin.starts_with(ANKI_NOTE) {
        let sql = "SELECT id FROM materials WHERE exact_identity=?1 ORDER BY id LIMIT 1";
        return Ok(first(sql, &identity(value)?.exact)?);
    }
    let without_word = MaterialContent {
        target_id: None,
        package_revision: None,
        ..value.clone()
    };
    let sql = "SELECT id FROM materials m WHERE exact_identity=?1 AND NOT EXISTS(
        SELECT 1 FROM exchange_origins o WHERE o.material_id=m.id AND o.origin LIKE 'anki:note:%')
        ORDER BY id LIMIT 1";
    Ok(first(sql, &identity(&without_word)?.exact)?)
}

fn import(
    tx: &Connection,
    record: &ExchangeRecord,
    media: &[PreparedAuthoredMedia],
) -> Result<(ExchangeOutcome, MaterialId), StorageError> {
    bounded(&record.origin, 256)?;
    if let Some(existing) = link(tx, &record.origin)? {
        let id = existing.material_id.0.clone();
        let newer = record
            .peer_modified
            .zip(existing.peer_modified)
            .is_some_and(|(incoming, known)| incoming > known);
        let is_reread = record.read_by != existing.read.1;
        let is_older = record.peer_modified < existing.peer_modified;
        let read_n = existing.read.0 + u32::from(is_reread);
        let outcome = if !material_exists(tx, &id)? {
            // A removed Material is a learner decision; importing again does not resurrect it.
            ExchangeOutcome::Reused
        } else if (newer || is_reread && !is_older) && existing.current {
            let current = read_material(tx, &existing.material_id)?;
            let mut content = current.content.clone();
            record.text.apply(&mut content);
            record.meant(&mut content);
            let mut media_imports = Vec::new();
            let mut added: Vec<PreparedAuthoredMedia> = Vec::new();
            let mut left_out = Vec::new();
            for (import, asset) in record.media_imports.iter().zip(media) {
                let id = &asset.media.id;
                if content.attachments.iter().any(|held| held.media_id == *id) {
                    continue;
                }
                if content.attachments.len() + added.len() == ATTACHMENTS {
                    left_out.push(import.name.clone());
                    continue;
                }
                media_imports.push(import.clone());
                added.push(asset.clone());
            }
            if content == current.content
                && record.excluded == current.excluded
                && added.is_empty()
                && left_out.is_empty()
            {
                // Only the date of the file or the way of reading it is another.
                write_origin(tx, record, &id, true, read_n)?;
                write_membership(tx, record, &id)?;
                return Ok((ExchangeOutcome::Reused, existing.material_id));
            }
            let edit = MaterialEdit {
                command_id: format!(
                    "exchange-update:{:x}",
                    Sha256::digest(format!(
                        "{}:{:?}:{read_n}:{}",
                        record.origin, record.peer_modified, record.read_by
                    ))
                ),
                id: existing.material_id.clone(),
                expected_revision: current.revision,
                content,
                excluded: record.excluded,
                media_imports,
            };
            update(tx, &edit, &added, Some(&ReceivedOrigin::of(record, read_n)))?;
            write_origin(tx, record, &id, true, read_n)?;
            ExchangeOutcome::Updated { left_out }
        } else if newer {
            ExchangeOutcome::Conflict
        } else {
            ExchangeOutcome::Reused
        };
        if material_exists(tx, &id)? {
            write_membership(tx, record, &id)?;
        }
        return Ok((outcome, existing.material_id));
    }
    let value = prepared_content(&record.content, &record.media_imports, media)?;
    let exact = same_item(tx, record, &value)?;
    let mut known = None;
    if let Some((provider, remote_id)) = &record.membership {
        known = tx
            .query_row(
                "SELECT m.material_id FROM external_memberships m JOIN materials t ON t.id=m.material_id
                 WHERE m.provider_id=?1 AND m.remote_id=?2",
                params![provider.provider_id, remote_id],
                |r| r.get(0),
            )
            .optional()?;
    }
    if known.is_none()
        && let Some(id) = &record.material_id
        && material_exists(tx, &id.0)?
    {
        known = Some(id.0.clone());
    }
    for (origin, _, _) in &record.linked {
        if known.is_none()
            && let Some(existing) = link(tx, origin)?
            && material_exists(tx, &existing.material_id.0)?
        {
            known = Some(existing.material_id.0);
        }
    }
    // The item may already be here by sync from the device that imported it first.
    let derived = record
        .material_id
        .as_ref()
        .map_or_else(|| derived_id(&record.origin), |id| id.0.clone());
    if known.is_none() && material_exists(tx, &derived)? {
        known = Some(derived.clone());
    }
    let mut current = true;
    if let Some(id) = known.as_ref().filter(|id| exact.as_ref() != Some(id)) {
        // What the learner changed since stays; a newer file does not overwrite it.
        let held = read_material(tx, &MaterialId(id.clone()))?.content;
        let mut supplied = held.clone();
        record.text.apply(&mut supplied);
        record.meant(&mut supplied);
        current = supplied == held;
    }
    let (outcome, id) = match known.or(exact) {
        Some(id) => (ExchangeOutcome::Reused, id),
        None => {
            let mut id = derived;
            bounded(&id, 512)?;
            // A removal stands on every device; importing the item again makes a new one.
            while tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM material_removals WHERE id=?1)",
                [&id],
                |r| r.get(0),
            )? {
                id = derived_id(&id);
            }
            insert_material(tx, &id, &value, media)?;
            if record.excluded {
                tx.execute("UPDATE materials SET excluded=1 WHERE id=?1", [&id])?;
            }
            ReceivedOrigin::of(record, 1).journal(tx, &id, &value, record.excluded)?;
            (ExchangeOutcome::Created, id)
        }
    };
    write_origin(tx, record, &id, current, 1)?;
    write_membership(tx, record, &id)?;
    Ok((outcome, MaterialId(id)))
}

impl ProfileStore {
    pub fn exchange_link(&self, origin: &str) -> Result<Option<ExchangeLink>, StorageError> {
        link(&self.connection, origin)
    }

    pub fn exchange_imported(&self, origins: &[String]) -> Result<u32, StorageError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM exchange_origins WHERE origin=?1)")?;
        let mut count = 0;
        for origin in origins {
            if statement.query_row([origin], |r| r.get::<_, bool>(0))? {
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn import_exchange_record(
        &mut self,
        record: &ExchangeRecord,
        media: &[PreparedAuthoredMedia],
    ) -> Result<(ExchangeOutcome, MaterialId), StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let result = import(&tx, record, media)?;
        tx.commit()?;
        Ok(result)
    }
}

/// Every store that holds a card about a word.
pub(crate) fn stores_of(
    db: &Connection,
    package_id: &str,
    target_id: &str,
) -> Result<Vec<ExternalStorageRef>, StorageError> {
    let mut statement = db.prepare_cached(
        "SELECT DISTINCT e.provider_id,e.label FROM external_memberships e
         JOIN materials m ON m.id=e.material_id WHERE m.package_id=?1 AND m.target_id=?2
         ORDER BY e.provider_id LIMIT 8",
    )?;
    let stores = statement.query_map([package_id, target_id], |r| {
        Ok(ExternalStorageRef {
            provider_id: r.get(0)?,
            label: r.get(1)?,
        })
    })?;
    Ok(stores.collect::<Result<_, _>>()?)
}

pub(crate) fn memberships(
    db: &Connection,
    material_id: &str,
) -> Result<Vec<(ExternalStorageRef, String)>, StorageError> {
    let mut statement = db.prepare_cached(
        "SELECT provider_id,label,remote_id FROM external_memberships WHERE material_id=?1 ORDER BY provider_id LIMIT 8",
    )?;
    Ok(statement
        .query_map([material_id], |r| {
            Ok((
                ExternalStorageRef {
                    provider_id: r.get(0)?,
                    label: r.get(1)?,
                },
                r.get(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?)
}
