//! Stable identifiers for Brains entities

use serde::{Deserialize, Serialize};
use std::fmt;

/// Generate a new unique ID with prefix
fn generate_id(prefix: &str) -> String {
    format!("{}_{}", prefix, uuid::Uuid::now_v7().simple())
}

macro_rules! define_id {
    ($name:ident, $prefix:literal) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub struct $name(String);

        impl $name {
            #[must_use]
            pub fn new() -> Self {
                Self(generate_id($prefix))
            }

            #[must_use]
            pub fn from_string(s: impl Into<String>) -> Self {
                Self(s.into())
            }

            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                Self(s)
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self(s.to_string())
            }
        }
    };
}

define_id!(NoteId, "note");
define_id!(CueId, "cue");
define_id!(EdgeId, "edge");
define_id!(EvidenceId, "ev");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_note_id_generation() {
        let id = NoteId::new();
        assert!(id.as_str().starts_with("note_"));
    }

    #[test]
    fn test_cue_id_from_string() {
        let id = CueId::from_string("cue_test123");
        assert_eq!(id.as_str(), "cue_test123");
    }
}
