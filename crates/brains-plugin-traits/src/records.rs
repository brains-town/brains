//! Record types for plugin storage operations
//!
//! These are the "wire format" between core and plugins.
//! They use primitive types for maximum portability.

use serde::{Deserialize, Serialize};

/// Note record for storage operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteRecord {
    pub id: String,
    pub content: String,
    pub summary: Option<String>,
    pub context_id: String,
    pub location: String,
    pub confidence: f64,
    pub metadata_json: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_accessed: i64,
    pub access_count: u64,
}

/// Cue record for storage operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CueRecord {
    pub id: String,
    pub text: String,
    pub canonical: bool,
    pub confidence: f64,
    pub created_at: i64,
    pub last_accessed: i64,
    pub access_count: u64,
}

/// Edge record for storage operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeRecord {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub from_type: String,
    pub to_type: String,
    pub edge_type: String,
    pub strength: f64,
    pub created_at: i64,
    pub last_reinforced: i64,
    pub access_count: u64,
}

/// Evidence record for storage operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub id: String,
    pub note_id: String,
    pub kind: String,
    pub reference: String,
    pub content_hash: Option<String>,
    pub validated: bool,
    pub last_checked: Option<i64>,
    pub validation_failures: u32,
}
