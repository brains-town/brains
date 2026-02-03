//! Storage abstraction for brains-core

use crate::{
    Cue, CueId, Edge, EdgeId, EdgeType, Error, Evidence, NodeType, Note, NoteId, NoteLocation,
    Result,
};
use async_trait::async_trait;
use brains_plugin_traits::{CueRecord, EdgeRecord, EvidenceRecord, NoteRecord};
use chrono::{DateTime, TimeZone, Utc};

/// Filters for listing notes
#[derive(Debug, Clone, Default)]
pub struct NoteFilter {
    pub context_id: Option<String>,
    pub location: Option<String>,
    pub min_confidence: Option<f64>,
    pub limit: usize,
    pub offset: usize,
}

impl NoteFilter {
    #[must_use]
    pub fn new() -> Self {
        Self { limit: 100, ..Default::default() }
    }

    #[must_use]
    pub fn with_context(mut self, context_id: impl Into<String>) -> Self {
        self.context_id = Some(context_id.into());
        self
    }

    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }
}

/// Filters for listing cues
#[derive(Debug, Clone, Default)]
pub struct CueFilter {
    pub text: Option<String>,
    pub canonical_only: Option<bool>,
    pub limit: usize,
    pub offset: usize,
}

impl CueFilter {
    #[must_use]
    pub fn new() -> Self {
        Self { limit: 100, ..Default::default() }
    }

    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }
}

/// Storage trait for brains-core
///
/// This wraps plugin storage with domain type conversions.
#[async_trait]
pub trait Storage: Send + Sync {
    async fn insert_note(&self, note: &Note) -> Result<()>;
    async fn get_note(&self, id: &str) -> Result<Option<Note>>;
    async fn update_note(&self, note: &Note) -> Result<()>;
    async fn delete_note(&self, id: &str) -> Result<()>;
    async fn list_notes(&self, filter: &NoteFilter) -> Result<Vec<Note>>;

    async fn insert_cue(&self, cue: &Cue) -> Result<()>;
    async fn get_cue(&self, id: &str) -> Result<Option<Cue>>;
    async fn get_cue_by_text(&self, text: &str) -> Result<Option<Cue>>;
    async fn update_cue(&self, cue: &Cue) -> Result<()>;
    async fn delete_cue(&self, id: &str) -> Result<()>;
    async fn list_cues(&self, filter: &CueFilter) -> Result<Vec<Cue>>;

    async fn add_cue_alias(&self, cue_id: &str, alias: &str) -> Result<()>;
    async fn get_cue_aliases(&self, cue_id: &str) -> Result<Vec<String>>;
    async fn get_notes_for_cue(&self, cue_id: &str) -> Result<Vec<NoteId>>;
    async fn get_cues_for_note(&self, note_id: &str) -> Result<Vec<CueId>>;
    async fn link_cue_note(&self, cue_id: &str, note_id: &str) -> Result<()>;

    async fn insert_edge(&self, edge: &Edge) -> Result<()>;
    async fn get_edge(&self, id: &str) -> Result<Option<Edge>>;
    async fn update_edge(&self, edge: &Edge) -> Result<()>;
    async fn delete_edge(&self, id: &str) -> Result<()>;
    async fn list_edges(&self, limit: usize, offset: usize) -> Result<Vec<Edge>>;

    async fn insert_evidence(&self, evidence: &Evidence) -> Result<()>;
    async fn get_evidence(&self, id: &str) -> Result<Option<Evidence>>;
    async fn update_evidence(&self, evidence: &Evidence) -> Result<()>;
    async fn delete_evidence(&self, id: &str) -> Result<()>;
    async fn list_evidence_for_note(&self, note_id: &str) -> Result<Vec<Evidence>>;
    async fn list_evidence(&self, limit: usize, offset: usize) -> Result<Vec<Evidence>>;

    async fn init(&self) -> Result<()>;
    async fn close(&self) -> Result<()>;
}

fn parse_timestamp(value: i64, field: &str) -> Result<DateTime<Utc>> {
    Utc.timestamp_opt(value, 0)
        .single()
        .ok_or_else(|| Error::InvalidInput(format!("invalid {field} timestamp: {value}")))
}

fn parse_optional_timestamp(value: Option<i64>, field: &str) -> Result<Option<DateTime<Utc>>> {
    match value {
        Some(value) => Ok(Some(parse_timestamp(value, field)?)),
        None => Ok(None),
    }
}

fn parse_note_location(raw: &str) -> Result<NoteLocation> {
    match raw.to_lowercase().as_str() {
        "working" => Ok(NoteLocation::Working),
        "archive" => Ok(NoteLocation::Archive),
        "vault" => Ok(NoteLocation::Vault),
        other => Err(Error::InvalidInput(format!("invalid note location: {other}"))),
    }
}

fn parse_node_type(raw: &str) -> Result<NodeType> {
    raw.parse()
}

fn parse_edge_type(raw: &str) -> Result<EdgeType> {
    raw.parse()
}

fn node_type_to_string(node_type: NodeType) -> &'static str {
    node_type.as_str()
}

fn edge_type_to_string(edge_type: EdgeType) -> &'static str {
    edge_type.as_str()
}

/// Convert a domain note into a storage record.
///
/// # Errors
/// Returns an error if the note metadata cannot be serialized to JSON.
pub fn note_to_record(note: &Note) -> Result<NoteRecord> {
    let metadata_json =
        serde_json::to_string(&note.metadata).map_err(|e| Error::Internal(e.to_string()))?;

    Ok(NoteRecord {
        id: note.id.to_string(),
        content: note.content.clone(),
        summary: note.summary.clone(),
        context_id: note.context_id.clone(),
        location: note.location.to_string(),
        confidence: note.confidence,
        metadata_json,
        created_at: note.created_at.timestamp(),
        updated_at: note.updated_at.timestamp(),
        last_accessed: note.last_accessed.timestamp(),
        access_count: note.access_count,
    })
}

/// Convert a storage record into a domain note.
///
/// # Errors
/// Returns an error if JSON metadata or timestamps are invalid.
pub fn note_from_record(record: NoteRecord) -> Result<Note> {
    let metadata = serde_json::from_str(&record.metadata_json)
        .map_err(|e| Error::InvalidInput(e.to_string()))?;

    Ok(Note {
        id: NoteId::from_string(record.id),
        content: record.content,
        summary: record.summary,
        context_id: record.context_id,
        location: parse_note_location(&record.location)?,
        confidence: record.confidence,
        metadata,
        cue_ids: Vec::new(),
        evidence: Vec::new(),
        created_at: parse_timestamp(record.created_at, "created_at")?,
        updated_at: parse_timestamp(record.updated_at, "updated_at")?,
        last_accessed: parse_timestamp(record.last_accessed, "last_accessed")?,
        access_count: record.access_count,
    })
}

/// Convert a domain cue into a storage record.
///
/// # Errors
/// Returns an error if the cue cannot be represented as a record.
pub fn cue_to_record(cue: &Cue) -> Result<CueRecord> {
    Ok(CueRecord {
        id: cue.id.to_string(),
        text: cue.text.clone(),
        canonical: cue.canonical,
        confidence: cue.confidence,
        created_at: cue.created_at.timestamp(),
        last_accessed: cue.last_accessed.timestamp(),
        access_count: cue.access_count,
    })
}

/// Convert a storage record into a domain cue.
///
/// # Errors
/// Returns an error if timestamps or types are invalid.
pub fn cue_from_record(record: CueRecord) -> Result<Cue> {
    Ok(Cue {
        id: CueId::from_string(record.id),
        text: record.text,
        canonical: record.canonical,
        aliases: Vec::new(),
        note_ids: Vec::new(),
        confidence: record.confidence,
        created_at: parse_timestamp(record.created_at, "created_at")?,
        last_accessed: parse_timestamp(record.last_accessed, "last_accessed")?,
        access_count: record.access_count,
    })
}

/// Convert a domain edge into a storage record.
///
/// # Errors
/// Returns an error if the edge cannot be represented as a record.
pub fn edge_to_record(edge: &Edge) -> Result<EdgeRecord> {
    Ok(EdgeRecord {
        id: edge.id.to_string(),
        from_id: edge.from_id.clone(),
        to_id: edge.to_id.clone(),
        from_type: node_type_to_string(edge.from_type).to_string(),
        to_type: node_type_to_string(edge.to_type).to_string(),
        edge_type: edge_type_to_string(edge.edge_type).to_string(),
        strength: edge.strength,
        created_at: edge.created_at.timestamp(),
        last_reinforced: edge.last_reinforced.timestamp(),
        access_count: edge.access_count,
    })
}

/// Convert a storage record into a domain edge.
///
/// # Errors
/// Returns an error if timestamps or types are invalid.
pub fn edge_from_record(record: EdgeRecord) -> Result<Edge> {
    Ok(Edge {
        id: EdgeId::from_string(record.id),
        from_id: record.from_id,
        to_id: record.to_id,
        from_type: parse_node_type(&record.from_type)?,
        to_type: parse_node_type(&record.to_type)?,
        edge_type: parse_edge_type(&record.edge_type)?,
        strength: record.strength,
        created_at: parse_timestamp(record.created_at, "created_at")?,
        last_reinforced: parse_timestamp(record.last_reinforced, "last_reinforced")?,
        access_count: record.access_count,
    })
}

/// Convert a domain evidence into a storage record.
///
/// # Errors
/// Returns an error if the evidence kind is invalid.
pub fn evidence_to_record(evidence: &Evidence) -> Result<EvidenceRecord> {
    Ok(EvidenceRecord {
        id: evidence.id.to_string(),
        note_id: evidence.note_id.to_string(),
        kind: evidence.kind.kind_str().to_string(),
        reference: evidence.reference.clone(),
        content_hash: evidence.content_hash.clone(),
        validated: evidence.validated,
        last_checked: evidence.last_checked.map(|dt| dt.timestamp()),
        validation_failures: evidence.validation_failures,
    })
}

/// Convert a storage record into a domain evidence.
///
/// # Errors
/// Returns an error if the evidence kind or timestamps are invalid.
pub fn evidence_from_record(record: EvidenceRecord) -> Result<Evidence> {
    let kind = crate::EvidenceKind::from_record(
        &record.kind,
        &record.reference,
        record.content_hash.clone(),
    )?;

    Ok(Evidence {
        id: crate::EvidenceId::from_string(record.id),
        note_id: NoteId::from_string(record.note_id),
        kind,
        reference: record.reference,
        content_hash: record.content_hash,
        validated: record.validated,
        last_checked: parse_optional_timestamp(record.last_checked, "last_checked")?,
        validation_failures: record.validation_failures,
    })
}
