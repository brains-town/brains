//! Brains Core - Domain model and retrieval logic for the Brains memory system.

pub mod cache;
pub mod confidence;
pub mod cue;
pub mod edge;
pub mod error;
pub mod evidence;
pub mod export;
pub mod graph;
pub mod id;
pub mod note;
pub mod retrieval;
pub mod storage;

// Re-exports
pub use cache::{CacheStats, CachedStorage, CueCache};
pub use confidence::{
    ConfidenceDecay, ConfidencePolicy, confidence_from_evidence, decay_confidence,
};
pub use cue::Cue;
pub use edge::{Edge, EdgeType, NodeType};
pub use error::Error;
pub use evidence::{
    Evidence, EvidenceKind, EvidenceRef, FileEvidenceResolver, UrlEvidenceResolver,
};
pub use export::{ConflictStrategy, ExportStats, Exporter, ImportStats, Importer};
pub use graph::{EdgeDecay, EdgeReinforcement, GraphNode, GraphTraversal, TraversalResult};
pub use id::{CueId, EdgeId, EvidenceId, NoteId};
pub use note::{Note, NoteLocation};
pub use retrieval::{CueMatch, CueMatchKind, KeywordCandidate, SearchCandidate, SearchWeights};
pub use storage::{CueFilter, NoteFilter, Storage};

/// Result type alias using brains-core Error
pub type Result<T> = std::result::Result<T, Error>;
