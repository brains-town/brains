//! Note CRUD operations

use crate::{Result, SqliteStorage, error::SqliteError};
use brains_plugin_traits::NoteRecord;
use rusqlite::{OptionalExtension, params};

impl SqliteStorage {
    /// Insert a new note
    pub async fn insert_note(&self, note: &NoteRecord) -> Result<()> {
        let note = note.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO notes (
                    id,
                    content,
                    summary,
                    context_id,
                    location,
                    confidence,
                    metadata_json,
                    created_at,
                    updated_at,
                    last_accessed,
                    access_count
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    note.id,
                    note.content,
                    note.summary,
                    note.context_id,
                    note.location,
                    note.confidence,
                    note.metadata_json,
                    note.created_at,
                    note.updated_at,
                    note.last_accessed,
                    note.access_count as i64,
                ],
            )?;
            Ok(())
        })
        .await
    }

    /// Get a note by ID
    pub async fn get_note(&self, id: &str) -> Result<Option<NoteRecord>> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let record = conn
                .query_row(
                    "SELECT id, content, summary, context_id, location, confidence, metadata_json, \
                            created_at, updated_at, last_accessed, access_count
                     FROM notes WHERE id = ?1",
                    params![id],
                    |row| {
                        Ok(NoteRecord {
                            id: row.get(0)?,
                            content: row.get(1)?,
                            summary: row.get(2)?,
                            context_id: row.get(3)?,
                            location: row.get(4)?,
                            confidence: row.get(5)?,
                            metadata_json: row.get(6)?,
                            created_at: row.get(7)?,
                            updated_at: row.get(8)?,
                            last_accessed: row.get(9)?,
                            access_count: row.get::<_, i64>(10)? as u64,
                        })
                    },
                )
                .optional()?;
            Ok(record)
        })
        .await
    }

    /// Update an existing note
    pub async fn update_note(&self, note: &NoteRecord) -> Result<()> {
        let note = note.clone();
        self.with_conn(move |conn| {
            let affected = conn.execute(
                "UPDATE notes
                 SET content = ?2,
                     summary = ?3,
                     context_id = ?4,
                     location = ?5,
                     confidence = ?6,
                     metadata_json = ?7,
                     updated_at = ?8,
                     last_accessed = ?9,
                     access_count = ?10
                 WHERE id = ?1",
                params![
                    note.id,
                    note.content,
                    note.summary,
                    note.context_id,
                    note.location,
                    note.confidence,
                    note.metadata_json,
                    note.updated_at,
                    note.last_accessed,
                    note.access_count as i64,
                ],
            )?;

            if affected == 0 {
                return Err(SqliteError::NotFound("note not found".to_string()));
            }

            Ok(())
        })
        .await
    }

    /// Delete a note by ID
    pub async fn delete_note(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let affected = conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
            if affected == 0 {
                return Err(SqliteError::NotFound("note not found".to_string()));
            }
            Ok(())
        })
        .await
    }

    /// List notes with pagination
    pub async fn list_notes(&self, limit: usize, offset: usize) -> Result<Vec<NoteRecord>> {
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, content, summary, context_id, location, confidence, metadata_json, \
                        created_at, updated_at, last_accessed, access_count
                 FROM notes
                 ORDER BY created_at DESC
                 LIMIT ?1 OFFSET ?2",
            )?;

            let rows = stmt.query_map(params![limit as i64, offset as i64], |row| {
                Ok(NoteRecord {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    summary: row.get(2)?,
                    context_id: row.get(3)?,
                    location: row.get(4)?,
                    confidence: row.get(5)?,
                    metadata_json: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                    last_accessed: row.get(9)?,
                    access_count: row.get::<_, i64>(10)? as u64,
                })
            })?;

            let mut notes = Vec::new();
            for row in rows {
                notes.push(row?);
            }

            Ok(notes)
        })
        .await
    }
}
