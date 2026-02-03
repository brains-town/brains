//! Retrieval pipeline types and scoring structures.

use crate::{Cue, Note};

/// The kind of cue match that produced a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueMatchKind {
    Exact,
    Alias,
    Fuzzy,
}

/// A cue match used to retrieve notes.
#[derive(Debug, Clone)]
pub struct CueMatch {
    pub cue: Cue,
    pub matched_text: String,
    pub kind: CueMatchKind,
    pub score: f64,
}

/// A keyword/FTS candidate match.
#[derive(Debug, Clone)]
pub struct KeywordCandidate {
    pub note_id: String,
    pub score: f64,
    pub snippet: Option<String>,
}

/// A combined search candidate.
#[derive(Debug, Clone)]
pub struct SearchCandidate {
    pub note: Note,
    pub matched_cues: Vec<CueMatch>,
    pub keyword_score: Option<f64>,
    pub snippet: Option<String>,
    pub score: f64,
}

/// Weighting for the unified ranker.
#[derive(Debug, Clone, Copy)]
pub struct SearchWeights {
    pub cue: f64,
    pub keyword: f64,
    pub recency: f64,
    pub confidence: f64,
}

impl Default for SearchWeights {
    fn default() -> Self {
        Self { cue: 0.5, keyword: 0.3, recency: 0.1, confidence: 0.1 }
    }
}
