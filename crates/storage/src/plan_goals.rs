//! Saved Plan scopes: one per package outcome, behind a revision fence and command receipts.
use crate::{ProfileStore, StorageError, material_validation::bounded, plan};
use mlearn_core::*;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

impl ProfileStore {
    pub fn plan_goals(&self) -> Result<Vec<PlanGoal>, StorageError> {
        let mut statement = self.connection.prepare("SELECT document FROM plan_goals ORDER BY package_id,outcome_id LIMIT 64")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    /// Saves one goal per outcome behind its revision fence; retries return the same goal.
    pub fn save_plan_goal(&mut self, command: &PlanGoalSave) -> Result<PlanGoal, StorageError> {
        bounded(&command.command_id, 128)?;
        let goal = &command.goal;
        goal.validate().map_err(StorageError::Invalid)?;
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let digest = Sha256::digest(serde_json::to_vec(command)?).to_vec();
        let stored = |tx: &Connection| -> Result<Option<PlanGoal>, StorageError> {
            tx.query_row("SELECT document FROM plan_goals WHERE package_id=?1 AND outcome_id=?2",
                params![goal.package_id, goal.outcome_id], |row| row.get::<_, String>(0))
                .optional()?.map(|json| serde_json::from_str(&json)).transpose().map_err(Into::into)
        };
        if let Some(previous) = receipt(&tx, &command.command_id)? {
            if previous != digest {
                return Err(StorageError::Invalid("Command identity reused for different contents".into()));
            }
            return stored(&tx)?.ok_or(StorageError::Conflict);
        }
        let (_, _, outcome) = plan::outcome(&tx, &goal.package_id, &goal.outcome_id)?;
        if goal.groups.iter().any(|id| !outcome.groups.iter().any(|group| &group.id == id)) {
            return Err(StorageError::Invalid("A selected group is not part of this outcome".into()));
        }
        let current = stored(&tx)?.map_or(0, |value| value.revision);
        if current != goal.revision {
            return Err(StorageError::Conflict);
        }
        let saved = PlanGoal { revision: current + 1, ..goal.clone() };
        tx.execute("INSERT INTO plan_goals(package_id,outcome_id,document) VALUES(?1,?2,?3)
            ON CONFLICT(package_id,outcome_id) DO UPDATE SET document=excluded.document",
            params![saved.package_id, saved.outcome_id, serde_json::to_string(&saved)?])?;
        tx.execute("INSERT INTO plan_receipts(command_id,digest) VALUES(?1,?2)", params![command.command_id, digest])?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn remove_plan_goal(&mut self, command_id: &str, package_id: &str, outcome_id: &str) -> Result<(), StorageError> {
        bounded(command_id, 128)?;
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let digest = Sha256::digest(format!("remove:{package_id}:{outcome_id}").as_bytes()).to_vec();
        match receipt(&tx, command_id)? {
            Some(previous) if previous == digest => return Ok(()),
            Some(_) => return Err(StorageError::Invalid("Command identity reused for different contents".into())),
            None => {}
        }
        tx.execute("DELETE FROM plan_goals WHERE package_id=?1 AND outcome_id=?2", params![package_id, outcome_id])?;
        tx.execute("INSERT INTO plan_receipts(command_id,digest) VALUES(?1,?2)", params![command_id, digest])?;
        tx.commit()?;
        Ok(())
    }
}

fn receipt(db: &Connection, command_id: &str) -> Result<Option<Vec<u8>>, StorageError> {
    Ok(db.query_row("SELECT digest FROM plan_receipts WHERE command_id=?1", [command_id], |row| row.get(0)).optional()?)
}
