//! Origins of exchanged Material, the external review history they carried and the
//! memberships of Material in external stores. One record commits all of it or none.
use crate::{
    ProfileStore, StorageError,
    devices::append_import,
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

const PAYLOAD_BYTES: usize = 65_536;

pub(crate) fn migrate(db: &Connection) -> Result<(), StorageError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS exchange_origins(
            origin TEXT PRIMARY KEY,format TEXT NOT NULL,material_id TEXT NOT NULL,
            imported_revision INTEGER NOT NULL,peer_modified INTEGER,
            payload TEXT NOT NULL CHECK(length(CAST(payload AS BLOB))<=65536),imported_at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS exchange_origins_material ON exchange_origins(material_id,origin);
         CREATE TABLE IF NOT EXISTS exchange_reviews(
            origin TEXT NOT NULL,review_id TEXT NOT NULL,material_id TEXT NOT NULL,
            answered_at INTEGER NOT NULL,rating INTEGER NOT NULL,interval_days INTEGER NOT NULL,
            duration_ms INTEGER NOT NULL,PRIMARY KEY(origin,review_id));
         CREATE INDEX IF NOT EXISTS exchange_reviews_material ON exchange_reviews(material_id,answered_at);
         CREATE TABLE IF NOT EXISTS external_memberships(
            material_id TEXT NOT NULL,provider_id TEXT NOT NULL,label TEXT NOT NULL,remote_id TEXT NOT NULL,
            PRIMARY KEY(material_id,provider_id));
         CREATE UNIQUE INDEX IF NOT EXISTS external_memberships_remote ON external_memberships(provider_id,remote_id);
         CREATE TABLE IF NOT EXISTS anki_settings(id INTEGER PRIMARY KEY CHECK(id=1),
            data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192));
         INSERT OR IGNORE INTO anki_settings VALUES(1,'{\"revision\":0,\"endpoint\":\"\",\"deck\":\"\",\"noteType\":\"Basic\",\"phraseField\":\"Front\",\"readingField\":\"\",\"meaningField\":\"Back\"}');
         CREATE TABLE IF NOT EXISTS exchange_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL);
         PRAGMA user_version=25;",
    )?;
    Ok(())
}

/// The text a source record supplies. A field its mapping does not name is None, and an update
/// leaves that field as it is here.
#[derive(Clone, Default)]
pub struct ExchangeText {
    pub phrase: String,
    pub reading: Option<String>,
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
            (&mut content.reading, &self.reading),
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
    /// Earlier origins the source carried for the same item (an archive's v2 or Anki origin).
    pub linked: Vec<(String, ExchangeFormat, serde_json::Value)>,
    /// (origin, review id, review); the origin is `origin` or one of `linked`.
    pub reviews: Vec<(String, String, ImportedReview)>,
    pub membership: Option<(ExternalStorageRef, String)>,
    pub now_ms: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExchangeOutcome {
    Created,
    /// Already present: linked to the existing Material, nothing rewritten.
    Reused,
    /// The supplied fields changed. `left_out` names media the item had no room for.
    Updated { left_out: Vec<String> },
    /// The peer and this profile both changed it; the local Material is kept.
    Conflict,
}

#[derive(Clone, Debug)]
pub struct ExchangeLink {
    pub material_id: MaterialId,
    pub peer_modified: Option<i64>,
    pub current: bool,
}

pub struct ExchangeEntry {
    pub material: Material,
    pub origins: Vec<(String, ExchangeFormat, serde_json::Value)>,
    pub reviews: Vec<(String, String, ImportedReview)>,
}

pub(crate) fn format_name(format: ExchangeFormat) -> &'static str {
    match format {
        ExchangeFormat::MlearnV2 => "mlearn_v2",
        ExchangeFormat::MlearnArchive => "mlearn_archive",
        ExchangeFormat::Anki => "anki",
    }
}

pub(crate) fn parse_format(value: &str) -> Result<ExchangeFormat, StorageError> {
    match value {
        "mlearn_v2" => Ok(ExchangeFormat::MlearnV2),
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
    let row: Option<(String, u32, Option<i64>)> = db
        .query_row(
            "SELECT material_id,imported_revision,peer_modified FROM exchange_origins WHERE origin=?1",
            [origin],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((material_id, imported, peer_modified)) = row else {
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
    }))
}

fn write_origin(
    db: &Connection,
    record: &ExchangeRecord,
    material_id: &str,
    current: bool,
) -> Result<(), StorageError> {
    let encode = |payload: &serde_json::Value| -> Result<String, StorageError> {
        let payload = serde_json::to_string(payload)?;
        if payload.len() > PAYLOAD_BYTES {
            return Err(StorageError::Invalid("Exchange payload exceeds 64 KiB".into()));
        }
        Ok(payload)
    };
    let revision: u32 = db.query_row(
        "SELECT CASE WHEN ?2 THEN revision ELSE 0 END FROM materials WHERE id=?1",
        params![material_id, current],
        |r| r.get(0),
    )?;
    db.execute(
        "INSERT INTO exchange_origins(origin,format,material_id,imported_revision,peer_modified,payload,imported_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(origin) DO UPDATE SET
         imported_revision=excluded.imported_revision,peer_modified=excluded.peer_modified,payload=excluded.payload",
        params![record.origin, format_name(record.format), material_id, revision, record.peer_modified, encode(&record.payload)?, record.now_ms],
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
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceivedOrigin {
    origin: String,
    format: String,
    peer_modified: Option<i64>,
    payload: serde_json::Value,
    imported_at: i64,
}

impl ReceivedOrigin {
    fn of(record: &ExchangeRecord) -> Self {
        Self {
            origin: record.origin.clone(),
            format: format_name(record.format).into(),
            peer_modified: record.peer_modified,
            payload: record.payload.clone(),
            imported_at: record.now_ms,
        }
    }

    pub(crate) fn read(db: &Connection, origin: &str) -> Result<Self, StorageError> {
        let (format, peer_modified, payload, imported_at): (String, Option<i64>, String, i64) = db.query_row(
            "SELECT format,peer_modified,payload,imported_at FROM exchange_origins WHERE origin=?1",
            [origin],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        Ok(Self { origin: origin.into(), format, peer_modified, payload: serde_json::from_str(&payload)?, imported_at })
    }

    /// Journals an imported content. It is named by its age and content: the same file imported on
    /// two devices is one change, and of two files the newer one counts.
    pub(crate) fn journal(&self, tx: &Connection, id: &str, content: &MaterialContent, excluded: bool) -> Result<(), StorageError> {
        let command_id = format!(
            "exchange:{:020}:{:x}",
            self.peer_modified.unwrap_or(0).max(0),
            Sha256::digest(serde_json::to_vec(&(id, content))?)
        );
        append_import(tx, &command_id,
            &serde_json::json!({"id": id, "content": content, "excluded": excluded, "exchange": self}),
            &format!("material:{id}"))
    }

    /// Links the item to its source. Only while the item has the content of that source does a
    /// newer file update it.
    fn link(&self, db: &Connection, material_id: &str, current: bool) -> Result<(), StorageError> {
        bounded(&self.origin, 256)?;
        parse_format(&self.format)?;
        db.execute(
            "INSERT INTO exchange_origins(origin,format,material_id,imported_revision,peer_modified,payload,imported_at)
             VALUES(?1,?2,?3,CASE WHEN ?7 THEN coalesce((SELECT revision FROM materials WHERE id=?3),0) ELSE 0 END,?4,?5,?6)
             ON CONFLICT(origin) DO UPDATE SET imported_revision=excluded.imported_revision,
                peer_modified=excluded.peer_modified,payload=excluded.payload WHERE material_id=excluded.material_id",
            params![self.origin, self.format, material_id, self.peer_modified, serde_json::to_string(&self.payload)?, self.imported_at, current],
        )?;
        Ok(())
    }

    /// The received content of its source is now the content of the item.
    pub(crate) fn applied(&self, db: &Connection, material_id: &str) -> Result<(), StorageError> {
        self.link(db, material_id, true)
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
        .query_row("SELECT content FROM materials WHERE id=?1", [material_id], |r| r.get(0))
        .optional()?;
    content
        .map(|text| {
            let content: MaterialContent = serde_json::from_str(&text)?;
            Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(&content)?)))
        })
        .transpose()
}

impl SentOrigin {
    pub(crate) fn read(db: &Connection, origin: &str) -> Result<Self, StorageError> {
        let exchange = ReceivedOrigin::read(db, origin)?;
        let link = link(db, origin)?.ok_or_else(|| StorageError::Invalid("Unknown exchange origin".into()))?;
        let content = if link.current { content_digest(db, &link.material_id.0)? } else { None };
        Ok(Self { material_id: link.material_id.0, exchange, content })
    }

    pub(crate) fn receive(&self, db: &Connection) -> Result<(), StorageError> {
        if link(db, &self.exchange.origin)?.is_some() {
            return Ok(());
        }
        bounded(&self.material_id, 512)?;
        let here = content_digest(db, &self.material_id)?;
        if here.is_none()
            && !db.query_row("SELECT EXISTS(SELECT 1 FROM material_removals WHERE id=?1)", [&self.material_id], |r| r.get(0))?
        {
            return Err(StorageError::Invalid("The item of this origin is not here yet".into()));
        }
        self.exchange.link(db, &self.material_id, here.is_some() && here == self.content)
    }
}

fn write_reviews(
    db: &Connection,
    record: &ExchangeRecord,
    material_id: &str,
) -> Result<u32, StorageError> {
    let mut added = 0;
    for (origin, review_id, review) in &record.reviews {
        bounded(review_id, 128)?;
        if *origin != record.origin && !record.linked.iter().any(|(linked, _, _)| linked == origin) {
            return Err(StorageError::Invalid("Review belongs to an origin outside this record".into()));
        }
        added += db.execute(
            "INSERT OR IGNORE INTO exchange_reviews(origin,review_id,material_id,answered_at,rating,interval_days,duration_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![origin, review_id, material_id, review.answered_at_ms, review.rating, review.interval_days, review.duration_ms],
        )? as u32;
    }
    Ok(added)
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
         ON CONFLICT(material_id,provider_id) DO UPDATE SET label=excluded.label,remote_id=excluded.remote_id",
        params![material_id, provider.provider_id, provider.label, remote_id],
    )?;
    Ok(())
}

fn derived_id(origin: &str) -> String {
    format!("material-{:x}", Sha256::digest(format!("exchange:{origin}")))
}

fn import(
    tx: &Connection,
    record: &ExchangeRecord,
    media: &[PreparedAuthoredMedia],
) -> Result<(ExchangeOutcome, MaterialId, u32), StorageError> {
    bounded(&record.origin, 256)?;
    if let Some(existing) = link(tx, &record.origin)? {
        let id = existing.material_id.0.clone();
        let newer = record
            .peer_modified
            .zip(existing.peer_modified)
            .is_some_and(|(incoming, known)| incoming > known);
        let outcome = if !material_exists(tx, &id)? {
            // A removed Material is a learner decision; importing again does not resurrect it.
            ExchangeOutcome::Reused
        } else if newer && existing.current {
            let current = read_material(tx, &existing.material_id)?;
            let mut content = current.content;
            record.text.apply(&mut content);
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
            let edit = MaterialEdit {
                command_id: format!("exchange-update:{:x}", Sha256::digest(format!("{}:{:?}", record.origin, record.peer_modified))),
                id: existing.material_id.clone(),
                expected_revision: current.revision,
                content,
                excluded: current.excluded,
                media_imports,
            };
            update(tx, &edit, &added, Some(&ReceivedOrigin::of(record)))?;
            write_origin(tx, record, &id, true)?;
            ExchangeOutcome::Updated { left_out }
        } else if newer {
            ExchangeOutcome::Conflict
        } else {
            ExchangeOutcome::Reused
        };
        let reviews = if material_exists(tx, &id)? {
            write_membership(tx, record, &id)?;
            write_reviews(tx, record, &id)?
        } else {
            0
        };
        return Ok((outcome, existing.material_id, reviews));
    }
    let value = prepared_content(&record.content, &record.media_imports, media)?;
    let exact: Option<String> = tx
        .query_row(
            "SELECT id FROM materials WHERE exact_identity=?1 ORDER BY id LIMIT 1",
            [identity(&value)?.exact],
            |r| r.get(0),
        )
        .optional()?;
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
    let derived = record.material_id.as_ref().map_or_else(|| derived_id(&record.origin), |id| id.0.clone());
    let mut current = true;
    if known.is_none() && material_exists(tx, &derived)? {
        // What the learner changed since stays; a newer file does not overwrite it.
        let held = read_material(tx, &MaterialId(derived.clone()))?.content;
        let mut supplied = held.clone();
        record.text.apply(&mut supplied);
        current = supplied == held || exact.as_ref() == Some(&derived);
        known = Some(derived.clone());
    }
    let (outcome, id) = match known.or(exact) {
        Some(id) => (ExchangeOutcome::Reused, id),
        None => {
            let mut id = derived;
            bounded(&id, 512)?;
            // A removal stands on every device; importing the item again makes a new one.
            while tx.query_row("SELECT EXISTS(SELECT 1 FROM material_removals WHERE id=?1)", [&id], |r| r.get(0))? {
                id = derived_id(&id);
            }
            insert_material(tx, &id, &value, media)?;
            ReceivedOrigin::of(record).journal(tx, &id, &value, false)?;
            (ExchangeOutcome::Created, id)
        }
    };
    write_origin(tx, record, &id, current)?;
    write_membership(tx, record, &id)?;
    let reviews = write_reviews(tx, record, &id)?;
    Ok((outcome, MaterialId(id), reviews))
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
    ) -> Result<(ExchangeOutcome, MaterialId, u32), StorageError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let result = import(&tx, record, media)?;
        tx.commit()?;
        Ok(result)
    }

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
            Ok((ExternalStorageRef { provider_id: r.get(0)?, label: r.get(1)? }, r.get(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?)
}
