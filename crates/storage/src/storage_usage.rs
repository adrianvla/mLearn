use crate::{ProfileStore, StorageError};
use mlearn_core::{StorageCategory, StorageUsage};
use std::collections::BTreeMap;

fn category(table: &str) -> StorageCategory {
    use StorageCategory::*;
    match table {
        "history_blocks" | "history_replay" => Archive,
        "history_activity" | "history_review" => Summaries,
        "history_latest" => Learner,
        "review_attempts" | "review_observations" => ReviewLog,
        "review_work" | "review_encounters" | "review_sessions" | "review_disclosures"
        | "review_receipts" | "review_captures" => Presentation,
        "conversation_traces" => Traces,
        "claims" | "retrieval_checkpoints" | "review_schedules" | "knowledge_revision" => Learner,
        "collection_catalogs"
        | "collection_targets"
        | "collection_levels"
        | "collection_scopes"
        | "collection_capabilities" => Catalogs,
        "plugins" => Packages,
        "authored_media" => Material,
        name if name.starts_with("material") => Material,
        name if name.starts_with("document") => Documents,
        name if name.starts_with("conversation") => Conversations,
        _ => Other,
    }
}

impl ProfileStore {
    /// Live profile B-trees (including secondary indexes), authored media,
    /// document resources and unique installed artifacts. Excludes free pages,
    /// WAL, source containers and original files outside the profile.
    pub fn storage_usage(&self, installed_bytes: u64) -> Result<Vec<StorageUsage>, StorageError> {
        use StorageCategory::*;
        let mut totals = BTreeMap::from([
            (Packages, installed_bytes),
            (ReviewLog, 0),
            (Presentation, 0),
            (Traces, 0),
            (Summaries, 0),
            (Archive, 0),
        ]);
        let mut stmt = self.connection.prepare(
            "SELECT coalesce(s.tbl_name,d.name),d.pgsize FROM dbstat d
             LEFT JOIN sqlite_schema s ON s.name=d.name WHERE d.aggregate=TRUE
             UNION ALL SELECT 'authored_media',coalesce(sum(json_extract(document,'$.byteLength')),0)
               FROM authored_media
             UNION ALL SELECT 'document_resources',coalesce(sum(json_extract(location,'$.byteLength')),0)
               FROM document_resources",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let table: String = row.get(0)?;
            let total = totals.entry(category(&table)).or_default();
            *total = total
                .checked_add(row.get::<_, u64>(1)?)
                .ok_or_else(|| StorageError::Invalid("Storage size overflow".into()))?;
        }
        Ok(totals
            .into_iter()
            .map(|(category, bytes)| {
                let budget_bytes = match category {
                    ReviewLog => Some(64 << 20),
                    Presentation => Some(128 << 20),
                    Traces => Some(4 << 20),
                    Summaries => Some(64 << 20),
                    Archive | Packages | Catalogs | Material | Documents | Learner
                    | Conversations | Other => None,
                };
                StorageUsage {
                    category,
                    bytes,
                    budget_bytes,
                    over_budget: budget_bytes.is_some_and(|budget| bytes > budget),
                }
            })
            .collect())
    }
}
