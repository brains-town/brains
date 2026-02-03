//! Cue CRUD and alias operations

use crate::{Result, SqliteStorage, error::SqliteError};
use brains_plugin_traits::CueRecord;
use rusqlite::{OptionalExtension, params};

impl SqliteStorage {
    /// Insert a new cue
    ///
    /// # Errors
    /// Returns an error if the database insert fails.
    pub async fn insert_cue(&self, cue: &CueRecord) -> Result<()> {
        let cue = cue.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO cues (
                    id,
                    text,
                    canonical,
                    confidence,
                    created_at,
                    last_accessed,
                    access_count
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    cue.id,
                    cue.text,
                    cue.canonical,
                    cue.confidence,
                    cue.created_at,
                    cue.last_accessed,
                    cue.access_count.cast_signed(),
                ],
            )?;
            Ok(())
        })
        .await
    }

    /// Get a cue by ID
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_cue(&self, id: &str) -> Result<Option<CueRecord>> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let record = conn
                .query_row(
                    "SELECT id, text, canonical, confidence, created_at, last_accessed, access_count
                     FROM cues WHERE id = ?1",
                    params![id],
                    |row| {
                        Ok(CueRecord {
                            id: row.get(0)?,
                            text: row.get(1)?,
                            canonical: row.get(2)?,
                            confidence: row.get(3)?,
                            created_at: row.get(4)?,
                            last_accessed: row.get(5)?,
                            access_count: row.get::<_, i64>(6)?.cast_unsigned(),
                        })
                    },
                )
                .optional()?;
            Ok(record)
        })
        .await
    }

    /// Get a cue by text (exact match)
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_cue_by_text(&self, text: &str) -> Result<Option<CueRecord>> {
        let text = text.to_string();
        self.with_conn(move |conn| {
            let record = conn
                .query_row(
                    "SELECT id, text, canonical, confidence, created_at, last_accessed, access_count
                     FROM cues WHERE text = ?1",
                    params![text],
                    |row| {
                        Ok(CueRecord {
                            id: row.get(0)?,
                            text: row.get(1)?,
                            canonical: row.get(2)?,
                            confidence: row.get(3)?,
                            created_at: row.get(4)?,
                            last_accessed: row.get(5)?,
                            access_count: row.get::<_, i64>(6)?.cast_unsigned(),
                        })
                    },
                )
                .optional()?;
            Ok(record)
        })
        .await
    }

    /// Search cues by prefix (matches cue text or aliases).
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn search_cues(&self, query: &str, limit: usize) -> Result<Vec<CueRecord>> {
        let query = format!("{query}%");
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT cues.id, cues.text, cues.canonical, cues.confidence, \
                        cues.created_at, cues.last_accessed, cues.access_count
                 FROM cues
                 LEFT JOIN cue_aliases ON cue_aliases.canonical_cue_id = cues.id
                 WHERE cues.text LIKE ?1 OR cue_aliases.alias LIKE ?1
                 ORDER BY cues.text
                 LIMIT ?2",
            )?;

            let rows = stmt.query_map(params![query, limit], |row| {
                Ok(CueRecord {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    canonical: row.get(2)?,
                    confidence: row.get(3)?,
                    created_at: row.get(4)?,
                    last_accessed: row.get(5)?,
                    access_count: row.get::<_, i64>(6)?.cast_unsigned(),
                })
            })?;

            let mut cues = Vec::new();
            for row in rows {
                cues.push(row?);
            }

            Ok(cues)
        })
        .await
    }

    /// List cues with pagination.
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn list_cues(&self, limit: usize, offset: usize) -> Result<Vec<CueRecord>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let offset = i64::try_from(offset).unwrap_or(i64::MAX);
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, text, canonical, confidence, created_at, last_accessed, access_count
                 FROM cues
                 ORDER BY text
                 LIMIT ?1 OFFSET ?2",
            )?;

            let rows = stmt.query_map(params![limit, offset], |row| {
                Ok(CueRecord {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    canonical: row.get(2)?,
                    confidence: row.get(3)?,
                    created_at: row.get(4)?,
                    last_accessed: row.get(5)?,
                    access_count: row.get::<_, i64>(6)?.cast_unsigned(),
                })
            })?;

            let mut cues = Vec::new();
            for row in rows {
                cues.push(row?);
            }

            Ok(cues)
        })
        .await
    }

    /// Update an existing cue
    ///
    /// # Errors
    /// Returns an error if the update fails or the cue is missing.
    pub async fn update_cue(&self, cue: &CueRecord) -> Result<()> {
        let cue = cue.clone();
        self.with_conn(move |conn| {
            let affected = conn.execute(
                "UPDATE cues
                 SET text = ?2,
                     canonical = ?3,
                     confidence = ?4,
                     last_accessed = ?5,
                     access_count = ?6
                 WHERE id = ?1",
                params![
                    cue.id,
                    cue.text,
                    cue.canonical,
                    cue.confidence,
                    cue.last_accessed,
                    cue.access_count.cast_signed(),
                ],
            )?;

            if affected == 0 {
                return Err(SqliteError::NotFound("cue not found".to_string()));
            }

            Ok(())
        })
        .await
    }

    /// Delete a cue by ID
    ///
    /// # Errors
    /// Returns an error if the delete fails or the cue is missing.
    pub async fn delete_cue(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let affected = conn.execute("DELETE FROM cues WHERE id = ?1", params![id])?;
            if affected == 0 {
                return Err(SqliteError::NotFound("cue not found".to_string()));
            }
            Ok(())
        })
        .await
    }

    /// Add an alias to a cue
    ///
    /// # Errors
    /// Returns an error if the insert fails.
    pub async fn add_cue_alias(&self, cue_id: &str, alias: &str) -> Result<()> {
        let cue_id = cue_id.to_string();
        let alias = alias.to_string();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT OR IGNORE INTO cue_aliases (canonical_cue_id, alias) VALUES (?1, ?2)",
                params![cue_id, alias],
            )?;
            Ok(())
        })
        .await
    }

    /// Get aliases for a cue
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_cue_aliases(&self, cue_id: &str) -> Result<Vec<String>> {
        let cue_id = cue_id.to_string();
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT alias FROM cue_aliases WHERE canonical_cue_id = ?1 ORDER BY alias",
            )?;
            let rows = stmt.query_map(params![cue_id], |row| row.get(0))?;

            let mut aliases = Vec::new();
            for row in rows {
                aliases.push(row?);
            }

            Ok(aliases)
        })
        .await
    }

    /// Find cue ID by alias
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn find_cue_by_alias(&self, alias: &str) -> Result<Option<String>> {
        let alias = alias.to_string();
        self.with_conn(move |conn| {
            let result = conn
                .query_row(
                    "SELECT canonical_cue_id FROM cue_aliases WHERE alias = ?1",
                    params![alias],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(result)
        })
        .await
    }
}
