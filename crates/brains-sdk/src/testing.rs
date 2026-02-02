//! Testing utilities for plugin development

use crate::{CueRecord, EdgeRecord, NoteRecord};
use chrono::Utc;

/// Create a test note record
#[must_use]
pub fn test_note(id: &str, content: &str) -> NoteRecord {
    let now = Utc::now().timestamp();
    NoteRecord {
        id: id.to_string(),
        content: content.to_string(),
        summary: None,
        context_id: "test".to_string(),
        location: "working".to_string(),
        confidence: 0.5,
        metadata_json: "{}".to_string(),
        created_at: now,
        updated_at: now,
        last_accessed: now,
        access_count: 0,
    }
}

/// Create a test note record with all fields
#[must_use]
pub fn test_note_full(
    id: &str,
    content: &str,
    context_id: &str,
    location: &str,
) -> NoteRecord {
    let now = Utc::now().timestamp();
    NoteRecord {
        id: id.to_string(),
        content: content.to_string(),
        summary: Some(format!("Summary of {id}")),
        context_id: context_id.to_string(),
        location: location.to_string(),
        confidence: 0.5,
        metadata_json: "{}".to_string(),
        created_at: now,
        updated_at: now,
        last_accessed: now,
        access_count: 0,
    }
}

/// Create a test cue record
#[must_use]
pub fn test_cue(id: &str, text: &str) -> CueRecord {
    let now = Utc::now().timestamp();
    CueRecord {
        id: id.to_string(),
        text: text.to_string(),
        canonical: true,
        confidence: 0.5,
        created_at: now,
        last_accessed: now,
        access_count: 0,
    }
}

/// Create a test edge record
#[must_use]
pub fn test_edge(id: &str, from_id: &str, to_id: &str) -> EdgeRecord {
    let now = Utc::now().timestamp();
    EdgeRecord {
        id: id.to_string(),
        from_id: from_id.to_string(),
        to_id: to_id.to_string(),
        from_type: "cue".to_string(),
        to_type: "note".to_string(),
        edge_type: "related_to".to_string(),
        strength: 0.5,
        created_at: now,
        last_reinforced: now,
        access_count: 0,
    }
}

/// Create a test edge with custom types
#[must_use]
pub fn test_edge_typed(
    id: &str,
    from_id: &str,
    from_type: &str,
    to_id: &str,
    to_type: &str,
    edge_type: &str,
) -> EdgeRecord {
    let now = Utc::now().timestamp();
    EdgeRecord {
        id: id.to_string(),
        from_id: from_id.to_string(),
        to_id: to_id.to_string(),
        from_type: from_type.to_string(),
        to_type: to_type.to_string(),
        edge_type: edge_type.to_string(),
        strength: 0.5,
        created_at: now,
        last_reinforced: now,
        access_count: 0,
    }
}
