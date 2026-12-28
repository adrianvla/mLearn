use crate::{
    ProfileStore, StorageError,
    exchange::{ExchangeEntry, membership, memberships, parse_format},
    imported::of_item,
    material_read::read_material,
    material_validation::bounded,
};
use mlearn_core::{ExternalStorageRef, Material, MaterialId, MaterialOrigin};
use rusqlite::params;

const ORIGIN_REVIEWS: usize = 500;

impl ProfileStore {
    pub fn material_origins(&self, id: &MaterialId) -> Result<Vec<MaterialOrigin>, StorageError> {
        bounded(&id.0, 512)?;
        let mut statement = self.connection.prepare(
            "SELECT origin,format,imported_at,payload FROM exchange_origins WHERE material_id=?1 ORDER BY imported_at,origin LIMIT 16",
        )?;
        let rows = statement
            .query_map([&id.0], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let copied = of_item(&self.connection, id)?;
        rows.into_iter()
            .map(|(origin, format, imported_at_ms, payload)| {
                let payload: serde_json::Value = serde_json::from_str(&payload)?;
                let unmapped = payload
                    .get("unmapped")
                    .and_then(|value| value.as_object())
                    .map(|fields| fields.keys().take(32).cloned().collect())
                    .unwrap_or_default();
                let newest = copied.iter().rev().filter(|(from, _, _)| *from == origin);
                let newest = newest.take(ORIGIN_REVIEWS);
                let reviews = newest.map(|(_, _, review)| review.clone()).collect();
                Ok(MaterialOrigin {
                    format: parse_format(&format)?,
                    origin_id: origin,
                    imported_at_ms,
                    reviews,
                    unmapped,
                    // The exchange owner names fields for learners; storage only reads them back.
                    kept: Vec::new(),
                })
            })
            .collect()
    }

    pub fn material_ids(&self) -> Result<Vec<MaterialId>, StorageError> {
        let mut statement = self.connection.prepare_cached("SELECT id FROM materials")?;
        let ids = statement.query_map([], |row| Ok(MaterialId(row.get(0)?)))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    pub fn exchange_export_page(
        &self,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<ExchangeEntry>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT id FROM materials WHERE id>?1 ORDER BY id LIMIT ?2")?;
        let ids = statement
            .query_map(params![after.unwrap_or(""), limit], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut origins = self
            .connection
            .prepare("SELECT origin,format,payload FROM exchange_origins WHERE material_id=?1 ORDER BY origin")?;
        ids.into_iter()
            .map(|id| {
                let material = read_material(&self.connection, &MaterialId(id.clone()))?;
                let origins = origins
                    .query_map([&id], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .map(|(origin, format, payload)| {
                        Ok((
                            origin,
                            parse_format(&format)?,
                            serde_json::from_str(&payload)?,
                        ))
                    })
                    .collect::<Result<Vec<_>, StorageError>>()?;
                let reviews = of_item(&self.connection, &MaterialId(id))?;
                Ok(ExchangeEntry {
                    material,
                    origins,
                    reviews,
                })
            })
            .collect()
    }

    pub fn external_memberships(
        &self,
        material_id: &MaterialId,
    ) -> Result<Vec<(ExternalStorageRef, String)>, StorageError> {
        memberships(&self.connection, &material_id.0)
    }

    pub fn linked_count(&self, provider_id: &str) -> Result<u32, StorageError> {
        Ok(self.connection.query_row(
            "SELECT count(*) FROM external_memberships m JOIN materials t ON t.id=m.material_id WHERE m.provider_id=?1",
            [provider_id],
            |r| r.get(0),
        )?)
    }

    pub fn unlinked_materials(
        &self,
        provider_id: &str,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Material>, StorageError> {
        let mut statement = self.connection.prepare(
            "SELECT id FROM materials t WHERE id>?2 AND excluded=0 AND NOT EXISTS(
               SELECT 1 FROM external_memberships m WHERE m.material_id=t.id AND m.provider_id=?1)
             ORDER BY id LIMIT ?3",
        )?;
        let ids = statement
            .query_map(params![provider_id, after.unwrap_or(""), limit], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        ids.into_iter()
            .map(|id| read_material(&self.connection, &MaterialId(id)))
            .collect()
    }

    pub fn record_membership(
        &mut self,
        material_id: &MaterialId,
        provider: &ExternalStorageRef,
        remote_id: &str,
    ) -> Result<(), StorageError> {
        membership(&self.connection, &material_id.0, provider, remote_id)
    }
}
