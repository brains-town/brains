//! Edge CRUD operations

use crate::{Result, SqliteStorage, error::SqliteError};
use brains_plugin_traits::EdgeRecord;
use rusqlite::{OptionalExtension, params};

impl SqliteStorage {
    /// Insert a new edge
    ///
    /// # Errors
    /// Returns an error if the database insert fails.
    pub async fn insert_edge(&self, edge: &EdgeRecord) -> Result<()> {
        let edge = edge.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO edges (
                    id,
                    from_id,
                    to_id,
                    from_type,
                    to_type,
                    edge_type,
                    strength,
                    created_at,
                    last_reinforced,
                    access_count
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    edge.id,
                    edge.from_id,
                    edge.to_id,
                    edge.from_type,
                    edge.to_type,
                    edge.edge_type,
                    edge.strength,
                    edge.created_at,
                    edge.last_reinforced,
                    edge.access_count.cast_signed(),
                ],
            )?;
            Ok(())
        })
        .await
    }

    /// Get an edge by ID
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_edge(&self, id: &str) -> Result<Option<EdgeRecord>> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let record = conn
                .query_row(
                    "SELECT id, from_id, to_id, from_type, to_type, edge_type, strength, \
                            created_at, last_reinforced, access_count
                     FROM edges WHERE id = ?1",
                    params![id],
                    |row| {
                        Ok(EdgeRecord {
                            id: row.get(0)?,
                            from_id: row.get(1)?,
                            to_id: row.get(2)?,
                            from_type: row.get(3)?,
                            to_type: row.get(4)?,
                            edge_type: row.get(5)?,
                            strength: row.get(6)?,
                            created_at: row.get(7)?,
                            last_reinforced: row.get(8)?,
                            access_count: row.get::<_, i64>(9)?.cast_unsigned(),
                        })
                    },
                )
                .optional()?;
            Ok(record)
        })
        .await
    }

    /// Update an existing edge
    ///
    /// # Errors
    /// Returns an error if the update fails or the edge is missing.
    pub async fn update_edge(&self, edge: &EdgeRecord) -> Result<()> {
        let edge = edge.clone();
        self.with_conn(move |conn| {
            let affected = conn.execute(
                "UPDATE edges
                 SET from_id = ?2,
                     to_id = ?3,
                     from_type = ?4,
                     to_type = ?5,
                     edge_type = ?6,
                     strength = ?7,
                     last_reinforced = ?8,
                     access_count = ?9
                 WHERE id = ?1",
                params![
                    edge.id,
                    edge.from_id,
                    edge.to_id,
                    edge.from_type,
                    edge.to_type,
                    edge.edge_type,
                    edge.strength,
                    edge.last_reinforced,
                    edge.access_count.cast_signed(),
                ],
            )?;

            if affected == 0 {
                return Err(SqliteError::NotFound("edge not found".to_string()));
            }

            Ok(())
        })
        .await
    }

    /// Delete an edge by ID
    ///
    /// # Errors
    /// Returns an error if the delete fails or the edge is missing.
    pub async fn delete_edge(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let affected = conn.execute("DELETE FROM edges WHERE id = ?1", params![id])?;
            if affected == 0 {
                return Err(SqliteError::NotFound("edge not found".to_string()));
            }
            Ok(())
        })
        .await
    }

    /// Get edges from a node
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_edges_from(&self, node_id: &str, node_type: &str) -> Result<Vec<EdgeRecord>> {
        let node_id = node_id.to_string();
        let node_type = node_type.to_string();
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, from_id, to_id, from_type, to_type, edge_type, strength, \
                        created_at, last_reinforced, access_count
                 FROM edges WHERE from_id = ?1 AND from_type = ?2",
            )?;
            let rows = stmt.query_map(params![node_id, node_type], |row| {
                Ok(EdgeRecord {
                    id: row.get(0)?,
                    from_id: row.get(1)?,
                    to_id: row.get(2)?,
                    from_type: row.get(3)?,
                    to_type: row.get(4)?,
                    edge_type: row.get(5)?,
                    strength: row.get(6)?,
                    created_at: row.get(7)?,
                    last_reinforced: row.get(8)?,
                    access_count: row.get::<_, i64>(9)?.cast_unsigned(),
                })
            })?;

            let mut edges = Vec::new();
            for row in rows {
                edges.push(row?);
            }

            Ok(edges)
        })
        .await
    }

    /// Get edges to a node
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn get_edges_to(&self, node_id: &str, node_type: &str) -> Result<Vec<EdgeRecord>> {
        let node_id = node_id.to_string();
        let node_type = node_type.to_string();
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, from_id, to_id, from_type, to_type, edge_type, strength, \
                        created_at, last_reinforced, access_count
                 FROM edges WHERE to_id = ?1 AND to_type = ?2",
            )?;
            let rows = stmt.query_map(params![node_id, node_type], |row| {
                Ok(EdgeRecord {
                    id: row.get(0)?,
                    from_id: row.get(1)?,
                    to_id: row.get(2)?,
                    from_type: row.get(3)?,
                    to_type: row.get(4)?,
                    edge_type: row.get(5)?,
                    strength: row.get(6)?,
                    created_at: row.get(7)?,
                    last_reinforced: row.get(8)?,
                    access_count: row.get::<_, i64>(9)?.cast_unsigned(),
                })
            })?;

            let mut edges = Vec::new();
            for row in rows {
                edges.push(row?);
            }

            Ok(edges)
        })
        .await
    }

    /// List edges with pagination (for maintenance tasks).
    ///
    /// # Errors
    /// Returns an error if the query fails.
    pub async fn list_edges(&self, limit: usize, offset: usize) -> Result<Vec<EdgeRecord>> {
        let limit = i64::try_from(limit.max(1)).unwrap_or(i64::MAX);
        let offset = i64::try_from(offset).unwrap_or(0);
        self.with_conn(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, from_id, to_id, from_type, to_type, edge_type, strength, \
                        created_at, last_reinforced, access_count
                 FROM edges
                 ORDER BY last_reinforced ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows = stmt.query_map(params![limit, offset], |row| {
                Ok(EdgeRecord {
                    id: row.get(0)?,
                    from_id: row.get(1)?,
                    to_id: row.get(2)?,
                    from_type: row.get(3)?,
                    to_type: row.get(4)?,
                    edge_type: row.get(5)?,
                    strength: row.get(6)?,
                    created_at: row.get(7)?,
                    last_reinforced: row.get(8)?,
                    access_count: row.get::<_, i64>(9)?.cast_unsigned(),
                })
            })?;

            let mut edges = Vec::new();
            for row in rows {
                edges.push(row?);
            }

            Ok(edges)
        })
        .await
    }
}
