//! Index traits for search operations

use crate::Result;
use async_trait::async_trait;

/// A search result from keyword search
#[derive(Debug, Clone)]
pub struct KeywordMatch {
    pub note_id: String,
    pub score: f64,
    pub snippet: Option<String>,
}

/// Keyword/full-text search index trait
#[async_trait]
pub trait KeywordIndex: Send + Sync {
    /// Index a note's content
    async fn index_note(&self, note_id: &str, content: &str, summary: Option<&str>) -> Result<()>;

    /// Remove a note from the index
    async fn remove_note(&self, note_id: &str) -> Result<()>;

    /// Search for notes matching a query
    async fn search(&self, query: &str, limit: usize) -> Result<Vec<KeywordMatch>>;
}

/// Direction for graph traversal
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Outgoing,
    Incoming,
    Both,
}

/// Graph neighbor result
#[derive(Debug, Clone)]
pub struct Neighbor {
    pub node_id: String,
    pub node_type: String,
    pub edge_id: String,
    pub edge_type: String,
    pub strength: f64,
}

/// Graph index trait for edge traversal
#[async_trait]
pub trait GraphIndex: Send + Sync {
    /// Get neighbors of a node
    async fn neighbors(
        &self,
        node_id: &str,
        node_type: &str,
        direction: Direction,
        limit: usize,
    ) -> Result<Vec<Neighbor>>;

    /// Find path between two nodes (optional)
    async fn path(
        &self,
        from_id: &str,
        from_type: &str,
        to_id: &str,
        to_type: &str,
        max_hops: usize,
    ) -> Result<Option<Vec<String>>> {
        // Default: not implemented
        let _ = (from_id, from_type, to_id, to_type, max_hops);
        Ok(None)
    }
}

/// Vector search result
#[derive(Debug, Clone)]
pub struct VectorMatch {
    pub note_id: String,
    pub similarity: f64,
}

/// Vector index trait (optional)
#[async_trait]
pub trait VectorIndex: Send + Sync {
    /// Upsert an embedding for a note
    async fn upsert(&self, note_id: &str, embedding: &[f32]) -> Result<()>;

    /// Remove an embedding
    async fn remove(&self, note_id: &str) -> Result<()>;

    /// Search for similar notes
    async fn search(&self, embedding: &[f32], limit: usize) -> Result<Vec<VectorMatch>>;
}
