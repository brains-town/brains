//! Common imports for plugin development

pub use crate::async_trait;
pub use crate::{
    CueRecord, Direction, EdgeRecord, EvidenceRecord, EvidenceResolver, GraphIndex, KeywordIndex,
    KeywordMatch, Neighbor, NoteRecord, PluginError, Storage, ValidationResult, VectorIndex,
    VectorMatch,
};

/// Result type for plugin operations
pub type Result<T> = std::result::Result<T, PluginError>;
