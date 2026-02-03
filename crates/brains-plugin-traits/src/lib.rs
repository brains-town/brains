//! Plugin trait definitions for Brains
//!
//! These traits define the contract between brains-core and plugins.
//! Plugins implement these traits to provide storage, indexing, and evidence resolution.

pub mod error;
pub mod evidence;
pub mod index;
pub mod records;
pub mod storage;

pub use error::PluginError;
pub use evidence::{EvidenceResolver, ValidationResult};
pub use index::{
    Direction, GraphIndex, KeywordIndex, KeywordMatch, Neighbor, VectorIndex, VectorMatch,
};
pub use records::{CueRecord, EdgeRecord, EvidenceRecord, NoteRecord};
pub use storage::Storage;

/// Result type for plugin operations
pub type Result<T> = std::result::Result<T, PluginError>;
