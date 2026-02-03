//! Graph index plugin for Brains.

use async_trait::async_trait;
use brains_plugin_traits::{Direction, GraphIndex, Neighbor, PluginError, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, params};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use tokio::task::spawn_blocking;

/// SQLite-backed graph index.
#[derive(Clone)]
pub struct SqliteGraphIndex {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteGraphIndex {
    /// Open or create a graph index at the given database path.
    ///
    /// # Errors
    /// Returns an error if the database cannot be opened or initialized.
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).map_err(|error| map_db_error(&error))?;
        initialize_connection(&conn)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    /// Create an in-memory graph index (useful for tests).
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
impl GraphIndex for SqliteGraphIndex {
    async fn neighbors(
        &self,
        node_id: &str,
        node_type: &str,
        direction: Direction,
        limit: usize,
    ) -> Result<Vec<Neighbor>> {
        let node_id = node_id.to_string();
        let node_type = node_type.to_string();
        let limit_query = i64::try_from(limit).unwrap_or(i64::MAX);
        self.with_conn(move |conn| {
            let mut neighbors = Vec::new();
            let mut seen = HashSet::new();

            match direction {
                Direction::Outgoing => {
                    load_outgoing(
                        conn,
                        &node_id,
                        &node_type,
                        limit_query,
                        &mut neighbors,
                        &mut seen,
                    )?;
                }
                Direction::Incoming => {
                    load_incoming(
                        conn,
                        &node_id,
                        &node_type,
                        limit_query,
                        &mut neighbors,
                        &mut seen,
                    )?;
                }
                Direction::Both => {
                    load_outgoing(
                        conn,
                        &node_id,
                        &node_type,
                        limit_query,
                        &mut neighbors,
                        &mut seen,
                    )?;
                    load_incoming(
                        conn,
                        &node_id,
                        &node_type,
                        limit_query,
                        &mut neighbors,
                        &mut seen,
                    )?;
                }
            }

            neighbors.sort_by(|a, b| {
                b.strength
                    .partial_cmp(&a.strength)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.edge_id.cmp(&b.edge_id))
            });
            if neighbors.len() > limit {
                neighbors.truncate(limit);
            }

            Ok(neighbors)
        })
        .await
    }
}

fn load_outgoing(
    conn: &Connection,
    node_id: &str,
    node_type: &str,
    limit: i64,
    neighbors: &mut Vec<Neighbor>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let mut stmt = conn
        .prepare(
            "SELECT id, to_id, to_type, edge_type, strength \
             FROM edges \
             WHERE from_id = ?1 AND from_type = ?2 \
             ORDER BY strength DESC \
             LIMIT ?3",
        )
        .map_err(|error| map_db_error(&error))?;
    let rows = stmt
        .query_map(params![node_id, node_type, limit], |row| {
            Ok(Neighbor {
                edge_id: row.get(0)?,
                node_id: row.get(1)?,
                node_type: row.get(2)?,
                edge_type: row.get(3)?,
                strength: row.get(4)?,
            })
        })
        .map_err(|error| map_db_error(&error))?;

    for row in rows {
        let neighbor = row.map_err(|error| map_db_error(&error))?;
        if seen.insert(neighbor.edge_id.clone()) {
            neighbors.push(neighbor);
        }
    }
    Ok(())
}

fn load_incoming(
    conn: &Connection,
    node_id: &str,
    node_type: &str,
    limit: i64,
    neighbors: &mut Vec<Neighbor>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let mut stmt = conn
        .prepare(
            "SELECT id, from_id, from_type, edge_type, strength \
             FROM edges \
             WHERE to_id = ?1 AND to_type = ?2 \
             ORDER BY strength DESC \
             LIMIT ?3",
        )
        .map_err(|error| map_db_error(&error))?;
    let rows = stmt
        .query_map(params![node_id, node_type, limit], |row| {
            Ok(Neighbor {
                edge_id: row.get(0)?,
                node_id: row.get(1)?,
                node_type: row.get(2)?,
                edge_type: row.get(3)?,
                strength: row.get(4)?,
            })
        })
        .map_err(|error| map_db_error(&error))?;

    for row in rows {
        let neighbor = row.map_err(|error| map_db_error(&error))?;
        if seen.insert(neighbor.edge_id.clone()) {
            neighbors.push(neighbor);
        }
    }
    Ok(())
}

fn initialize_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|error| map_db_error(&error))?;
    Ok(())
}

fn map_db_error(error: &rusqlite::Error) -> PluginError {
    PluginError::Query(error.to_string())
}
