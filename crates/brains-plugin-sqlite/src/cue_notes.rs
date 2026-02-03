//! Cue-note linking operations

use crate::{Result, SqliteStorage};
use rusqlite::params;

impl SqliteStorage {
    /// Link a cue to a note
    ///
    /// # Errors
    /// Returns an error if the insert fails.
    pub async fn link_cue_note(&self, cue_id: &str, note_id: &str) -> Result<()> {
        let cue_id = cue_id.to_string();
        let note_id = note_id.to_string();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT OR IGNORE INTO cue_notes (cue_id, note_id) VALUES (?1, ?2)",
                params![cue_id, note_id],
            )?;
            Ok(())
        })
        .await
    }

    /// Unlink a cue from a note
    ///
    /// # Errors
    /// Returns an error if the delete fails.
    pub async fn unlink_cue_note(&self, cue_id: &str, note_id: &str) -> Result<()> {
        let cue_id = cue_id.to_string();
        let note_id = note_id.to_string();
        self.with_conn(move |conn| {
            conn.execute(
                "DELETE FROM cue_notes WHERE cue_id = ?1 AND note_id = ?2",
                params![cue_id, note_id],
            )?;
            Ok(())
        })
        .await
    }

    /// Get note IDs linked to a cue
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_notes_for_cue(&self, cue_id: &str) -> Result<Vec<String>> {
        let cue_id = cue_id.to_string();
        self.with_conn(move |conn| {
            let mut stmt =
                conn.prepare("SELECT note_id FROM cue_notes WHERE cue_id = ?1 ORDER BY note_id")?;
            let rows = stmt.query_map(params![cue_id], |row| row.get(0))?;

            let mut note_ids = Vec::new();
            for row in rows {
                note_ids.push(row?);
            }

            Ok(note_ids)
        })
        .await
    }

    /// Get cue IDs linked to a note
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_cues_for_note(&self, note_id: &str) -> Result<Vec<String>> {
        let note_id = note_id.to_string();
        self.with_conn(move |conn| {
            let mut stmt =
                conn.prepare("SELECT cue_id FROM cue_notes WHERE note_id = ?1 ORDER BY cue_id")?;
            let rows = stmt.query_map(params![note_id], |row| row.get(0))?;

            let mut cue_ids = Vec::new();
            for row in rows {
                cue_ids.push(row?);
            }

            Ok(cue_ids)
        })
        .await
    }
}
