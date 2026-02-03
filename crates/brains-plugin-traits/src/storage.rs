//! Storage trait for persistence backends

use crate::{CueRecord, EdgeRecord, EvidenceRecord, NoteRecord, Result};
use async_trait::async_trait;

/// Storage plugin trait
///
/// Implementations provide persistence for notes, cues, and edges.
#[async_trait]
pub trait Storage: Send + Sync {
    // ========== Notes ==========

    /// Insert a new note
    async fn insert_note(&self, note: &NoteRecord) -> Result<()>;

    /// Get a note by ID
    async fn get_note(&self, id: &str) -> Result<Option<NoteRecord>>;

    /// Update an existing note
    async fn update_note(&self, note: &NoteRecord) -> Result<()>;

    /// Delete a note by ID
    async fn delete_note(&self, id: &str) -> Result<()>;

    /// List notes with pagination
    async fn list_notes(&self, limit: usize, offset: usize) -> Result<Vec<NoteRecord>>;

    // ========== Cues ==========

    /// Insert a new cue
    async fn insert_cue(&self, cue: &CueRecord) -> Result<()>;

    /// Get a cue by ID
    async fn get_cue(&self, id: &str) -> Result<Option<CueRecord>>;

    /// Get a cue by text (exact match)
    async fn get_cue_by_text(&self, text: &str) -> Result<Option<CueRecord>>;

    /// Update an existing cue
    async fn update_cue(&self, cue: &CueRecord) -> Result<()>;

    /// Delete a cue by ID
    async fn delete_cue(&self, id: &str) -> Result<()>;

    // ========== Cue Aliases ==========

    /// Add an alias to a cue
    async fn add_cue_alias(&self, cue_id: &str, alias: &str) -> Result<()>;

    /// Get aliases for a cue
    async fn get_cue_aliases(&self, cue_id: &str) -> Result<Vec<String>>;

    /// Find cue ID by alias
    async fn find_cue_by_alias(&self, alias: &str) -> Result<Option<String>>;

    // ========== Cue-Note Links ==========

    /// Link a cue to a note
    async fn link_cue_note(&self, cue_id: &str, note_id: &str) -> Result<()>;

    /// Unlink a cue from a note
    async fn unlink_cue_note(&self, cue_id: &str, note_id: &str) -> Result<()>;

    /// Get note IDs linked to a cue
    async fn get_notes_for_cue(&self, cue_id: &str) -> Result<Vec<String>>;

    /// Get cue IDs linked to a note
    async fn get_cues_for_note(&self, note_id: &str) -> Result<Vec<String>>;

    // ========== Edges ==========

    /// Insert a new edge
    async fn insert_edge(&self, edge: &EdgeRecord) -> Result<()>;

    /// Get an edge by ID
    async fn get_edge(&self, id: &str) -> Result<Option<EdgeRecord>>;

    /// Update an existing edge
    async fn update_edge(&self, edge: &EdgeRecord) -> Result<()>;

    /// Delete an edge by ID
    async fn delete_edge(&self, id: &str) -> Result<()>;

    /// Get edges from a node
    async fn get_edges_from(&self, node_id: &str, node_type: &str) -> Result<Vec<EdgeRecord>>;

    /// Get edges to a node
    async fn get_edges_to(&self, node_id: &str, node_type: &str) -> Result<Vec<EdgeRecord>>;

    // ========== Evidence ==========

    /// Insert new evidence
    async fn insert_evidence(&self, evidence: &EvidenceRecord) -> Result<()>;

    /// Get evidence by ID
    async fn get_evidence(&self, id: &str) -> Result<Option<EvidenceRecord>>;

    /// Update existing evidence
    async fn update_evidence(&self, evidence: &EvidenceRecord) -> Result<()>;

    /// Delete evidence by ID
    async fn delete_evidence(&self, id: &str) -> Result<()>;

    /// List evidence for a note
    async fn list_evidence_for_note(&self, note_id: &str) -> Result<Vec<EvidenceRecord>>;

    /// List evidence with pagination
    async fn list_evidence(&self, limit: usize, offset: usize) -> Result<Vec<EvidenceRecord>>;

    // ========== Lifecycle ==========

    /// Initialize storage (run migrations, etc.)
    async fn init(&self) -> Result<()>;

    /// Close storage (cleanup connections)
    async fn close(&self) -> Result<()>;
}
