//! Rebuildable package metadata, never an authority for learner state.
use crate::{ProfileStore, StorageError, material_validation::bounded};
use mlearn_core::{CollectionCatalogPage, CollectionDescription, CollectionTarget};
use rusqlite::{OptionalExtension, params};
use std::collections::BTreeSet;

fn namespaced(package: &str, id: &str) -> Result<(), StorageError> {
    bounded(id, 512)?;
    if !id.starts_with(&format!("{package}:")) {
        return Err(StorageError::Invalid(
            "Catalog metadata must use its package namespace".into(),
        ));
    }
    Ok(())
}

fn target(
    package: &str,
    entry: &CollectionTarget,
    description: &CollectionDescription,
) -> Result<String, StorageError> {
    bounded(&entry.summary.target_id, 512)?;
    bounded(&entry.summary.title, 2048)?;
    // Metadata-only targets remain browsable without creating learner keys.
    // Capability membership, not catalog membership, controls their projections.
    if entry.summary.summary.len() > 4096
        || entry.main.len() > 32
        || entry.scopes.len() > 128
        || entry.levels.len() > 256
    {
        return Err(StorageError::Invalid(
            "Catalog target exceeds bounds".into(),
        ));
    }
    if let Some(sound) = &entry.summary.sound {
        bounded(sound, 2048)?;
    }
    if !description.kinds.iter().any(|kind| kind.id == entry.kind) {
        return Err(StorageError::Invalid(
            "Undeclared catalog target kind".into(),
        ));
    }
    if entry
        .main
        .keys()
        .any(|id| !description.capabilities.iter().any(|value| &value.id == id))
    {
        return Err(StorageError::Invalid(
            "Invalid catalog target capability".into(),
        ));
    }
    let mut scopes = BTreeSet::new();
    for id in &entry.scopes {
        if !description.scopes.iter().any(|value| &value.id == id) || !scopes.insert(id) {
            return Err(StorageError::Invalid("Invalid catalog target scope".into()));
        }
    }
    let mut memberships = BTreeSet::new();
    for level in &entry.levels {
        if !description
            .levels
            .iter()
            .any(|choice| choice.scale_id == level.scale_id && choice.level == level.level)
            || !memberships.insert((&level.scale_id, &level.level))
        {
            return Err(StorageError::Invalid(
                "Invalid catalog level membership".into(),
            ));
        }
    }
    if let Some(presentation) = &entry.summary.presentation
        && let Some(levels) = &presentation.levels
    {
        let mut keys = BTreeSet::new();
        for level in levels {
            if !description.levels.contains(level)
                || !memberships.contains(&(&level.scale_id, &level.level))
                || !keys.insert((&level.scale_id, &level.level))
            {
                return Err(StorageError::Invalid("Invalid catalog target level".into()));
            }
        }
    }
    for key in entry.extensions.keys() {
        bounded(key, 512)?;
        if !key.contains(':') {
            return Err(StorageError::Invalid(
                "Catalog extension keys must be namespaced".into(),
            ));
        }
    }
    namespaced(package, &entry.kind)?;
    let json = serde_json::to_string(entry)?;
    if json.len() > 16384 {
        return Err(StorageError::Invalid(
            "Catalog target exceeds byte budget".into(),
        ));
    }
    Ok(json)
}

impl ProfileStore {
    /// Which end of which kind of link each ability of a package is about.
    pub fn keep_abilities(
        &mut self,
        package: &str,
        abilities: &[mlearn_core::package::Ability],
    ) -> Result<(), StorageError> {
        let tx = self.connection.transaction()?;
        tx.execute("DELETE FROM ability WHERE package=?1", [package])?;
        for ability in abilities {
            tx.execute(
                "INSERT INTO ability VALUES(?1,?2,?3,?4,?5)",
                params![
                    package,
                    ability.id,
                    ability.label,
                    ability.kind,
                    ability.end.to_string()
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Starts or resumes an authenticated immutable package catalog projection.
    pub fn begin_collection_catalog(
        &mut self,
        package_id: &str,
        revision: &str,
        metadata: &CollectionDescription,
        total: u32,
    ) -> Result<(u32, Option<String>), StorageError> {
        bounded(package_id, 512)?;
        bounded(revision, 256)?;
        if total > 1_000_000 {
            return Err(StorageError::Invalid(
                "Catalog target count exceeds bounds".into(),
            ));
        }
        metadata
            .validate(package_id)
            .map_err(StorageError::Invalid)?;
        let json = serde_json::to_string(metadata)?;
        let tx = self.connection.transaction()?;
        let existing: Option<(String, String, u32, u32, Option<String>)> = tx.query_row(
            "SELECT revision,description,total,processed,package_cursor FROM collection_catalogs WHERE package_id=?1",
            [package_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
        ).optional()?;
        if let Some((old_revision, old_description, old_total, processed, cursor)) = existing
            && old_revision == revision
        {
            if old_description != json || old_total != total {
                return Err(StorageError::Invalid(
                    "Immutable catalog metadata changed".into(),
                ));
            }
            return Ok((processed, cursor));
        }
        tx.execute(
            "DELETE FROM collection_catalogs WHERE package_id=?1",
            [package_id],
        )?;
        tx.execute(
            "INSERT INTO collection_catalogs VALUES(?1,?2,?3,?4,0,NULL)",
            params![package_id, revision, json, total],
        )?;
        tx.commit()?;
        Ok((0, None))
    }

    /// Commits a bounded, contiguous page atomically, including its resume cursor.
    pub fn put_collection_catalog_page(
        &mut self,
        package_id: &str,
        revision: &str,
        offset: u32,
        after: Option<&str>,
        page: &CollectionCatalogPage,
    ) -> Result<(), StorageError> {
        if page.items.len() > 64 || serde_json::to_vec(page)?.len() > 262144 {
            return Err(StorageError::Invalid("Catalog page exceeds bounds".into()));
        }
        let count = u32::try_from(page.items.len())
            .ok()
            .and_then(|items| items.checked_add(page.left_out))
            .ok_or_else(|| StorageError::Invalid("Catalog page exceeds bounds".into()))?;
        let next = offset
            .checked_add(count)
            .ok_or_else(|| StorageError::Invalid("Catalog offset exceeds bounds".into()))?;
        if next > page.total
            || (count == 0 && offset != page.total)
            || page.next.is_some() != (next < page.total)
            || page
                .next
                .as_deref()
                .is_some_and(|cursor| Some(cursor) == after)
        {
            return Err(StorageError::Invalid(
                "Invalid catalog page continuity".into(),
            ));
        }
        if let Some(cursor) = &page.next {
            bounded(cursor, 4096)?;
        }
        let tx = self.connection.transaction()?;
        let (stored_revision, json, total, processed, cursor): (String, String, u32, u32, Option<String>) =
            tx.query_row(
                "SELECT revision,description,total,processed,package_cursor FROM collection_catalogs WHERE package_id=?1",
                [package_id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
            )?;
        if stored_revision != revision
            || total != page.total
            || processed != offset
            || cursor.as_deref() != after
        {
            return Err(StorageError::Conflict);
        }
        let metadata: CollectionDescription = serde_json::from_str(&json)?;
        for (index, entry) in page.items.iter().enumerate() {
            let json = target(package_id, entry, &metadata)?;
            let search = format!(
                "{}\n{}\n{}",
                entry.summary.title,
                entry.summary.sound.as_deref().unwrap_or(""),
                entry.summary.summary
            )
            .to_lowercase();
            let ordinal = offset
                + u32::try_from(index)
                    .map_err(|_| StorageError::Invalid("Catalog offset exceeds bounds".into()))?;
            tx.execute(
                "INSERT INTO collection_targets VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    package_id,
                    entry.summary.target_id,
                    ordinal,
                    json,
                    search,
                    entry.summary.title.to_lowercase(),
                    entry.kind
                ],
            )?;
            for (capability, link) in &entry.main {
                let link = self.names.links.same(link);
                tx.execute(
                    "INSERT INTO collection_capabilities VALUES(?1,?2,?3,?4,?5)",
                    params![
                        package_id,
                        entry.summary.target_id,
                        capability,
                        link.to_string(),
                        !entry.unasked.contains(capability)
                    ],
                )?;
            }
            for scope in &entry.scopes {
                tx.execute(
                    "INSERT INTO collection_scopes VALUES(?1,?2,?3)",
                    params![package_id, entry.summary.target_id, scope],
                )?;
            }
            for level in &entry.levels {
                tx.execute(
                    "INSERT INTO collection_levels VALUES(?1,?2,?3,?4)",
                    params![
                        package_id,
                        entry.summary.target_id,
                        level.scale_id,
                        level.level
                    ],
                )?;
            }
        }
        tx.execute(
            "UPDATE collection_catalogs SET processed=?2,package_cursor=?3 WHERE package_id=?1",
            params![package_id, next, page.next],
        )?;
        tx.commit()?;
        Ok(())
    }
}
