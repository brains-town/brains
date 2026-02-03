//! Evidence CRUD operations.

use crate::{Result, SqliteStorage, error::SqliteError};
use brains_plugin_traits::EvidenceRecord;
use rusqlite::{OptionalExtension, params};

impl SqliteStorage {
    /// Insert new evidence.
    ///
    /// # Errors
    /// Returns an error if the insert fails.
    pub async fn insert_evidence(&self, evidence: &EvidenceRecord) -> Result<()> {
        let evidence = evidence.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO evidence (
                    id,
                    note_id,
                    kind,
                    reference,
                    content_hash,
                    validated,
                    last_checked,
                    validation_failures
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    evidence.id,
                    evidence.note_id,
                    evidence.kind,
                    evidence.reference,
                    evidence.content_hash,
                    evidence.validated,
                    evidence.last_checked,
                    i64::from(evidence.validation_failures),
                ],
            )?;
            Ok(())
        })
        .await
    }

    /// Get evidence by ID.
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_evidence(&self, id: &str) -> Result<Option<EvidenceRecord>> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let record = conn
                .query_row(
                    "SELECT id, note_id, kind, reference, content_hash, validated, last_checked, \
                        validation_failures
                     FROM evidence WHERE id = ?1",
                    params![id],
                    |row| {
                        let failures: i64 = row.get(7)?;
                        let validation_failures = u32::try_from(failures).map_err(|error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                failures,
                                rusqlite::types::Type::Integer,
                                Box::new(error),
                            )
                        })?;
                        Ok(EvidenceRecord {
                            id: row.get(0)?,
                            note_id: row.get(1)?,
                            kind: row.get(2)?,
                            reference: row.get(3)?,
                            content_hash: row.get(4)?,
                            validated: row.get(5)?,
                            last_checked: row.get(6)?,
                            validation_failures,
                        })
                    },
                )
                .optional()?;
            Ok(record)
        })
        .await
    }

    /// Update evidence.
    ///
    /// # Errors
    /// Returns an error if the update fails.
    pub async fn update_evidence(&self, evidence: &EvidenceRecord) -> Result<()> {
        let evidence = evidence.clone();
        self.with_conn(move |conn| {
            let affected = conn.execute(
                "UPDATE evidence
                 SET note_id = ?2,
                     kind = ?3,
                     reference = ?4,
                     content_hash = ?5,
                     validated = ?6,
                     last_checked = ?7,
                     validation_failures = ?8
                 WHERE id = ?1",
                params![
                    evidence.id,
                    evidence.note_id,
                    evidence.kind,
                    evidence.reference,
                    evidence.content_hash,
                    evidence.validated,
                    evidence.last_checked,
                    i64::from(evidence.validation_failures),
                ],
            )?;
            if affected == 0 {
                return Err(SqliteError::NotFound("evidence not found".to_string()));
            }
            Ok(())
        })
        .await
    }

    /// Delete evidence by ID.
    ///
    /// # Errors
    /// Returns an error if the delete fails or the evidence is missing.
    pub async fn delete_evidence(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let affected = conn.execute("DELETE FROM evidence WHERE id = ?1", params![id])?;
            if affected == 0 {
                return Err(SqliteError::NotFound("evidence not found".to_string()));
            }
            Ok(())
        })
        .await
    }

    /// List evidence for a note.
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn list_evidence_for_note(&self, note_id: &str) -> Result<Vec<EvidenceRecord>> {
        let note_id = note_id.to_string();
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, note_id, kind, reference, content_hash, validated, last_checked, \
                        validation_failures
                 FROM evidence
                 WHERE note_id = ?1
                 ORDER BY last_checked DESC",
            )?;
            let rows = stmt.query_map(params![note_id], |row| {
                let failures: i64 = row.get(7)?;
                let validation_failures = u32::try_from(failures).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        failures,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })?;
                Ok(EvidenceRecord {
                    id: row.get(0)?,
                    note_id: row.get(1)?,
                    kind: row.get(2)?,
                    reference: row.get(3)?,
                    content_hash: row.get(4)?,
                    validated: row.get(5)?,
                    last_checked: row.get(6)?,
                    validation_failures,
                })
            })?;

            let mut records = Vec::new();
            for row in rows {
                records.push(row?);
            }
            Ok(records)
        })
        .await
    }

    /// List evidence with pagination.
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn list_evidence(&self, limit: usize, offset: usize) -> Result<Vec<EvidenceRecord>> {
        let limit = i64::try_from(limit.max(1)).unwrap_or(i64::MAX);
        let offset = i64::try_from(offset).unwrap_or(0);
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, note_id, kind, reference, content_hash, validated, last_checked, \
                        validation_failures
                 FROM evidence
                 ORDER BY last_checked DESC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows = stmt.query_map(params![limit, offset], |row| {
                let failures: i64 = row.get(7)?;
                let validation_failures = u32::try_from(failures).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        failures,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })?;
                Ok(EvidenceRecord {
                    id: row.get(0)?,
                    note_id: row.get(1)?,
                    kind: row.get(2)?,
                    reference: row.get(3)?,
                    content_hash: row.get(4)?,
                    validated: row.get(5)?,
                    last_checked: row.get(6)?,
                    validation_failures,
                })
            })?;

            let mut records = Vec::new();
            for row in rows {
                records.push(row?);
            }
            Ok(records)
        })
        .await
    }
}
