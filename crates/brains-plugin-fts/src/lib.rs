//! Full-text search plugin for Brains.

use async_trait::async_trait;
use brains_plugin_traits::{KeywordIndex, KeywordMatch, PluginError, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, params};
use std::path::Path;
use std::sync::Arc;
use tokio::task::spawn_blocking;

/// SQLite-backed FTS index using FTS5.
pub struct FtsIndex {
    conn: Arc<Mutex<Connection>>,
}

impl FtsIndex {
    /// Open or create a FTS index at the given database path.
    ///
    /// # Errors
    /// Returns an error if the database cannot be opened or initialized.
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).map_err(|error| map_db_error(&error))?;
        initialize_connection(&conn)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    /// Create an in-memory FTS index (useful for tests).
    ///
    /// # Errors
    /// Returns an error if the database cannot be initialized.
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|error| map_db_error(&error))?;
        initialize_connection(&conn)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    async fn with_conn<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        spawn_blocking(move || {
            let conn = conn.lock();
            f(&conn)
        })
        .await
        .map_err(|error| PluginError::Internal(error.to_string()))?
    }
}

#[async_trait]
impl KeywordIndex for FtsIndex {
    async fn index_note(&self, note_id: &str, content: &str, summary: Option<&str>) -> Result<()> {
        let note_id = note_id.to_string();
        let content = content.to_string();
        let summary = summary.unwrap_or("").to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![note_id])
                .map_err(|error| map_db_error(&error))?;
            conn.execute(
                "INSERT INTO notes_fts (note_id, content, summary) VALUES (?1, ?2, ?3)",
                params![note_id, content, summary],
            )
            .map_err(|error| map_db_error(&error))?;
            Ok(())
        })
        .await
    }

    async fn remove_note(&self, note_id: &str) -> Result<()> {
        let note_id = note_id.to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![note_id])
                .map_err(|error| map_db_error(&error))?;
            Ok(())
        })
        .await
    }

    async fn search(&self, query: &str, limit: usize) -> Result<Vec<KeywordMatch>> {
        let query = query.trim().to_string();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.with_conn(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT note_id, bm25(notes_fts) AS score, \
                        snippet(notes_fts, 1, '[', ']', '...', 10) AS snippet \
                 FROM notes_fts \
                 WHERE notes_fts MATCH ?1 \
                 ORDER BY score \
                 LIMIT ?2",
                )
                .map_err(|error| map_db_error(&error))?;
            let rows = stmt
                .query_map(params![query, limit], |row| {
                    let raw_score: f64 = row.get(1)?;
                    let score = 1.0 / (1.0 + raw_score.max(0.0));
                    Ok(KeywordMatch { note_id: row.get(0)?, score, snippet: row.get(2)? })
                })
                .map_err(|error| map_db_error(&error))?;

            let mut matches = Vec::new();
            for row in rows {
                matches.push(row.map_err(|error| map_db_error(&error))?);
            }
            Ok(matches)
        })
        .await
    }
}

fn initialize_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|error| map_db_error(&error))?;

    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
            note_id UNINDEXED,
            content,
            summary
        );",
    )
    .map_err(|error| map_db_error(&error))?;
    Ok(())
}

fn map_db_error(error: &rusqlite::Error) -> PluginError {
    PluginError::Query(error.to_string())
}
