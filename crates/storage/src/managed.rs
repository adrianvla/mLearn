//! A connection owns only its assignment links and outbound projections.
//! Removing it cannot delete Material, Knowledge, conversations or Review history.
use crate::{material, material_validation::bounded, review_read, ProfileStore, StorageError};
use mlearn_core::*;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    pub institution: String,
    pub role: String,
    pub provider: String,
    pub required: Vec<String>,
    pub completion: bool,
    pub performance: bool,
    pub assignments: Vec<Assignment>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub id: String,
    pub title: String,
    pub key: KnowledgeKey,
    pub phrase: String,
    pub meaning: String,
}

impl Policy {
    pub fn validate(&self) -> Result<(), StorageError> {
        bounded(&self.institution, 128)?;
        if self.role != "learner"
            || self.provider != "local"
            || self.required.len() > 8
            || self.assignments.len() > 64
        {
            return Err(StorageError::Invalid("Unsupported managed policy".into()));
        }
        for package in &self.required {
            bounded(package, 128)?;
        }
        let mut ids = std::collections::HashSet::new();
        for a in &self.assignments {
            bounded(&a.id, 128)?;
            bounded(&a.title, 128)?;
            bounded(&a.key.item_id, 512)?;
            bounded(&a.key.ability, 512)?;
            bounded(&a.phrase, 2048)?;
            bounded(&a.meaning, 4096)?;
            if !ids.insert(&a.id) || !self.required.contains(&a.key.package_id) {
                return Err(StorageError::Invalid("Invalid assignment scope".into()));
            }
        }
        Ok(())
    }
}

pub(crate) fn badge(db: &Connection, id: &str) -> Result<Option<AssignmentBadge>, StorageError> {
    Ok(db.query_row(
        "SELECT json_extract(policy,'$.institution'),json_extract(definition,'$.title'),completed
         FROM managed_assignments a JOIN managed_accounts c ON a.account=c.id WHERE material=?",
        [id],
        |row| Ok(AssignmentBadge {
            material_id: MaterialId(id.into()),
            institution: row.get(0)?,
            title: row.get(1)?,
            completed: row.get(2)?,
        }),
    ).optional()?)
}

pub struct Credentials {
    pub issuer: String,
    pub subject: String,
    pub token: String,
}

impl Credentials {
    pub fn id(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("{}\0{}", self.issuer, self.subject))
        )
    }
}

impl ProfileStore {
    pub fn managed_credentials(&self, id: &str) -> Result<Credentials, StorageError> {
        Ok(self.connection.query_row(
            "SELECT issuer,subject,token FROM managed_accounts WHERE id=?",
            [id],
            |r| {
                Ok(Credentials {
                    issuer: r.get(0)?,
                    subject: r.get(1)?,
                    token: r.get(2)?,
                })
            },
        )?)
    }

    pub fn apply_managed(
        &mut self,
        auth: &Credentials,
        policy: &Policy,
    ) -> Result<(), StorageError> {
        policy.validate()?;
        let id = auth.id();
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM managed_accounts WHERE id<>?",
            [&id],
            |r| r.get(0),
        )?;
        if count >= 8 {
            return Err(StorageError::Invalid("Too many managed connections".into()));
        }
        let document = serde_json::to_string(policy)?;
        tx.execute(
            "INSERT INTO managed_accounts(id,issuer,subject,token,policy) VALUES(?,?,?,?,?)
            ON CONFLICT(id) DO UPDATE SET token=excluded.token,policy=excluded.policy",
            params![id, auth.issuer, auth.subject, auth.token, document],
        )?;
        // A replacement or withdrawal revokes queued evidence for the old scope.
        tx.execute(
            "DELETE FROM managed_assignments WHERE account=?1 AND NOT EXISTS
            (SELECT 1 FROM json_each(?2,'$.assignments') WHERE value=definition)",
            params![id, document],
        )?;
        if !policy.performance {
            tx.execute("DELETE FROM managed_outbox WHERE material IN
              (SELECT material FROM managed_assignments WHERE account=?) AND json_type(summary,'$.performance')='object'", [&id])?;
        }
        if !policy.completion {
            tx.execute("DELETE FROM managed_outbox WHERE material IN
              (SELECT material FROM managed_assignments WHERE account=?) AND json_type(summary,'$.completed') IN ('true','false')", [&id])?;
        }
        for a in &policy.assignments {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM managed_assignments
                WHERE account=? AND assignment=?)",
                params![id, a.id],
                |r| r.get(0),
            )?;
            if exists {
                continue;
            }
            // Never reuse personal material, even if its text and target are identical.
            let command_id =
                tx.query_row("SELECT 'managed:'||hex(randomblob(24))", [], |r| r.get(0))?;
            let create = MaterialCreate {
                command_id,
                distinct: true,
                media_imports: vec![],
                content: MaterialContent {
                    package_id: a.key.package_id.clone(),
                    item_id: Some(a.key.item_id.clone()),
                    package_revision: None,
                    phrase: a.phrase.clone(),
                    meaning: a.meaning.clone(),
                    sense: None,
                    sound: String::new(),
                    context: String::new(),
                    notes: String::new(),
                    examples: vec![],
                    source: None,
                    attachments: vec![],
                },
            };
            let MaterialWriteResult::Saved { material, .. } =
                material::create_in_transaction(&tx, &create, &[])?
            else {
                return Err(StorageError::Conflict);
            };
            tx.execute("INSERT INTO managed_assignments(account,assignment,material,definition) VALUES(?,?,?,?)",
                params![id,a.id,material.id.0,serde_json::to_string(a)?])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn managed_accounts(&self) -> Result<Vec<ManagedAccount>, StorageError> {
        let mut accounts = vec![];
        let mut stmt = self.connection.prepare(
            "SELECT id,issuer,policy,detail,
          (SELECT count(*) FROM managed_outbox JOIN managed_assignments USING(material)
           WHERE account=managed_accounts.id) FROM managed_accounts ORDER BY rowid",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let p: Policy = serde_json::from_str(&row.get::<_, String>(2)?)?;
            let assignments = self
                .connection
                .prepare(
                    "SELECT json_extract(definition,'$.title'),material,completed
                FROM managed_assignments WHERE account=? ORDER BY assignment",
                )?
                .query_map([&id], |r| {
                    Ok(ManagedAssignment {
                        title: r.get(0)?,
                        material_id: MaterialId(r.get(1)?),
                        completed: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            accounts.push(ManagedAccount {
                id,
                issuer: row.get(1)?,
                institution: p.institution,
                role: p.role,
                required: p.required,
                completion: p.completion,
                performance: p.performance,
                detail: row.get(3)?,
                pending: row.get(4)?,
                assignments,
            });
        }
        Ok(accounts)
    }

    pub fn managed_consent(&mut self, id: &str, detail: bool) -> Result<(), StorageError> {
        let tx = self.connection.transaction()?;
        tx.execute(
            "UPDATE managed_accounts SET detail=? WHERE id=?",
            params![detail, id],
        )?;
        if !detail {
            tx.execute(
                "UPDATE managed_outbox SET detail=NULL WHERE material IN
                (SELECT material FROM managed_assignments WHERE account=?)",
                [id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn disconnect_managed(&mut self, id: &str) -> Result<(), StorageError> {
        self.connection
            .execute("DELETE FROM managed_accounts WHERE id=?", [id])?;
        Ok(())
    }

    pub fn managed_queue(&self, id: &str) -> Result<Vec<serde_json::Value>, StorageError> {
        let mut stmt = self.connection.prepare(
            "SELECT command,summary,q.detail FROM managed_outbox q
            JOIN managed_assignments USING(material) WHERE account=? ORDER BY sequence LIMIT 64",
        )?;
        let mut rows = stmt.query([id])?;
        let mut result = vec![];
        while let Some(row) = rows.next()? {
            let mut value: serde_json::Value = serde_json::from_str(&row.get::<_, String>(1)?)?;
            value["commandId"] = row.get::<_, String>(0)?.into();
            if let Some(detail) = row.get::<_, Option<String>>(2)? {
                value["attempt"] = serde_json::from_str(&detail)?;
            }
            result.push(value);
        }
        Ok(result)
    }

    pub fn acknowledge_managed(
        &mut self,
        id: &str,
        events: &[serde_json::Value],
    ) -> Result<(), StorageError> {
        let tx = self.connection.transaction()?;
        for event in events {
            tx.execute(
                "DELETE FROM managed_outbox WHERE command=? AND material IN
                (SELECT material FROM managed_assignments WHERE account=?)",
                params![event["commandId"].as_str(), id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// Only an explicit, single-assignment practice session is reportable. Never serialize
/// the admission, response, source, session, personal claims or captured input.
pub(crate) fn record(
    db: &Connection,
    session: &ReviewSession,
    encounter: &ReviewEncounterId,
    command: &str,
) -> Result<(), StorageError> {
    let SessionMode::Practice { items } = &session.mode else {
        return Ok(());
    };
    let [item] = items.as_slice() else {
        return Ok(());
    };
    if item.source.is_some() {
        return Ok(());
    }
    let material = &item.material_id.0;
    let scope: Option<(String, String, String, bool)> = db
        .query_row(
            "SELECT account,definition,policy,detail FROM managed_assignments a
         JOIN managed_accounts c ON c.id=a.account JOIN materials m ON m.id=a.material
         WHERE a.material=? AND m.revision=1",
            [material],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((account, definition, policy, detail)) = scope else {
        return Ok(());
    };
    let a: Assignment = serde_json::from_str(&definition)?;
    let p: Policy = serde_json::from_str(&policy)?;
    let (answer, conditions): (String, String) = db.query_row(
        "SELECT answer,json_extract(projection,'$.conditions') FROM review_encounters WHERE id=?",
        [&encounter.0],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let admission = review_read::admission(db, encounter)?;
    if admission.subject.material() != Some((&item.material_id, 1))
        || admission.package_id != a.key.package_id
        || admission.source.is_some()
    {
        return Ok(());
    }
    let completed = session.state == ReviewSessionState::Complete;
    db.execute(
        "UPDATE managed_assignments SET completed=? WHERE material=?",
        params![completed, material],
    )?;
    let mut event = serde_json::json!({"assignment":a.id});
    if p.completion {
        event["completed"] = completed.into();
    }
    let mut extra = None;
    if p.performance {
        db.execute("DELETE FROM managed_attempts WHERE attempt=?", [&answer])?;
        let parts = &admission.question.parts;
        if let Some(part) = parts
            .iter()
            .find(|part| admission.listed_key(part).as_ref() == Some(&a.key))
        {
            // Nothing after an undo: what was taken back is not reported.
            // A teacher reads the same verdict as the learner does in Progress.
            let result: Option<(Option<bool>, bool)> = db
                .query_row(
                    "SELECT proof,helped FROM result
                WHERE id=? AND link=? AND got NOT IN ('skip','unjudged')",
                    params![answer, part.link.to_string()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let active = result.is_some();
            let (value, helped) = result.unwrap_or_default();
            if active {
                db.execute(
                    "INSERT INTO managed_attempts VALUES(?,?,?)",
                    params![material, answer, value],
                )?;
            }
            let (total,assessed_count,fluent):(u32,u32,u32)=db.query_row(
                "SELECT count(*),count(assessed),coalesce(sum(assessed),0) FROM managed_attempts WHERE material=?",
                [material],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            event["performance"] = serde_json::json!({"key":a.key,"total":total,"assessed":assessed_count,"fluent":fluent});
            if detail {
                let c: ReviewConditions = serde_json::from_str(&conditions)?;
                extra = Some(
                    serde_json::json!({"active":active,"assessed":value,
                    "assisted":helped||!c.scaffolds.is_empty(),"timesShown":c.times_shown})
                    .to_string(),
                );
            }
        }
    }
    if p.completion || event.get("performance").is_some() {
        let id = format!("{:x}", Sha256::digest(format!("{account}:{command}")));
        db.execute(
            "INSERT INTO managed_outbox(command,material,summary,detail) VALUES(?,?,?,?)",
            params![id, material, event.to_string(), extra],
        )?;
    }
    Ok(())
}
