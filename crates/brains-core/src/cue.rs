//! Cue - short lookup key for fast retrieval

use crate::{CueId, NoteId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Cue - short lookup key for fast retrieval
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cue {
    pub id: CueId,
    pub text: String,
    pub canonical: bool,
    pub aliases: Vec<String>,
    pub note_ids: Vec<NoteId>,
    pub confidence: f64,
    pub created_at: DateTime<Utc>,
    pub last_accessed: DateTime<Utc>,
    pub access_count: u64,
}

impl Cue {
    /// Create a new canonical cue
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: CueId::new(),
            text: text.into(),
            canonical: true,
            aliases: Vec::new(),
            note_ids: Vec::new(),
            confidence: 0.5,
            created_at: now,
            last_accessed: now,
            access_count: 0,
        }
    }

    /// Add an alias
    pub fn add_alias(&mut self, alias: impl Into<String>) {
        let alias = alias.into();
        if !self.aliases.contains(&alias) && alias != self.text {
            self.aliases.push(alias);
        }
    }

    /// Link to a note
    pub fn link_note(&mut self, note_id: NoteId) {
        if !self.note_ids.contains(&note_id) {
            self.note_ids.push(note_id);
        }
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
    fn test_cue_creation() {
        let mut cue = Cue::new("auth-error");
        cue.add_alias("authentication-error");
        cue.add_alias("login-bug");

        assert_eq!(cue.text, "auth-error");
        assert!(cue.canonical);
        assert_eq!(cue.aliases.len(), 2);
    }

    #[test]
    fn test_cue_no_duplicate_alias() {
        let mut cue = Cue::new("test");
        cue.add_alias("alias1");
        cue.add_alias("alias1"); // duplicate
        cue.add_alias("test");   // same as text

        assert_eq!(cue.aliases.len(), 1);
    }
}
