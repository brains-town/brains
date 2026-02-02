//! Note - the full memory content

use crate::{CueId, Evidence, NoteId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Where the note lives in the lifecycle
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteLocation {
    #[default]
    Working,
    Archive,
    Vault,
}

impl std::fmt::Display for NoteLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Working => write!(f, "working"),
            Self::Archive => write!(f, "archive"),
            Self::Vault => write!(f, "vault"),
        }
    }
}

/// Note - the full memory content
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: NoteId,
    pub content: String,
    pub summary: Option<String>,
    pub context_id: String,
    pub location: NoteLocation,
    pub confidence: f64,
    pub metadata: HashMap<String, String>,
    pub cue_ids: Vec<CueId>,
    pub evidence: Vec<Evidence>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_accessed: DateTime<Utc>,
    pub access_count: u64,
}

impl Note {
    /// Create a new note with content
    #[must_use]
    pub fn new(content: impl Into<String>, context_id: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: NoteId::new(),
            content: content.into(),
            summary: None,
            context_id: context_id.into(),
            location: NoteLocation::Working,
            confidence: 0.5,
            metadata: HashMap::new(),
            cue_ids: Vec::new(),
            evidence: Vec::new(),
            created_at: now,
            updated_at: now,
            last_accessed: now,
            access_count: 0,
        }
    }

    /// Builder: set summary
    #[must_use]
    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Builder: set location
    #[must_use]
    pub fn with_location(mut self, location: NoteLocation) -> Self {
        self.location = location;
        self
    }

    /// Builder: set confidence
    #[must_use]
    pub fn with_confidence(mut self, confidence: f64) -> Self {
        self.confidence = confidence.clamp(0.0, 1.0);
        self
    }

    /// Builder: add metadata
    #[must_use]
    pub fn with_meta(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    /// Record an access
    pub fn touch(&mut self) {
        self.last_accessed = Utc::now();
        self.access_count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_note_creation() {
        let note = Note::new("test content", "project:test")
            .with_summary("a test note")
            .with_confidence(0.8);

        assert_eq!(note.content, "test content");
        assert_eq!(note.summary.as_deref(), Some("a test note"));
        assert!((note.confidence - 0.8).abs() < f64::EPSILON);
        assert_eq!(note.location, NoteLocation::Working);
    }
}
