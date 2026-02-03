//! Retrieval pipeline types and scoring structures.

use crate::graph::{GraphNode, GraphTraversal};
use crate::{Cue, Note, Result};
use brains_plugin_traits::{GraphIndex, KeywordMatch as PluginKeywordMatch};
use chrono::{DateTime, Duration, Utc};
use std::cmp::Ordering;
use std::collections::HashMap;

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
    pub graph_score: Option<f64>,
    pub snippet: Option<String>,
    pub score: f64,
}

/// Weighting for the unified ranker.
#[derive(Debug, Clone, Copy)]
pub struct SearchWeights {
    pub cue: f64,
    pub keyword: f64,
    pub graph: f64,
    pub recency: f64,
    pub confidence: f64,
}

impl Default for SearchWeights {
    fn default() -> Self {
        Self { cue: 0.45, keyword: 0.25, graph: 0.2, recency: 0.05, confidence: 0.05 }
    }
}

/// A graph-derived candidate note.
#[derive(Debug, Clone)]
pub struct GraphCandidate {
    pub note_id: String,
    pub score: f64,
    pub path: Vec<GraphNode>,
    pub edge_ids: Vec<String>,
    pub depth: usize,
}

/// Generate cue candidates from a query using exact, alias, and fuzzy matching.
#[must_use]
pub fn cue_candidates(query: &str, cues: &[Cue], max_distance: usize) -> Vec<CueMatch> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    for cue in cues {
        if cue.text.eq_ignore_ascii_case(&query) {
            matches.push(CueMatch {
                cue: cue.clone(),
                matched_text: cue.text.clone(),
                kind: CueMatchKind::Exact,
                score: 1.0,
            });
            continue;
        }

        if let Some(alias) = cue.aliases.iter().find(|alias| alias.eq_ignore_ascii_case(&query)) {
            matches.push(CueMatch {
                cue: cue.clone(),
                matched_text: alias.clone(),
                kind: CueMatchKind::Alias,
                score: 0.9,
            });
            continue;
        }

        let mut best: Option<(String, usize)> = None;
        for text in std::iter::once(cue.text.as_str()).chain(cue.aliases.iter().map(String::as_str))
        {
            let distance = strsim::levenshtein(&query, &text.to_lowercase());
            if distance <= max_distance {
                match best {
                    Some((_, best_distance)) if distance >= best_distance => {}
                    _ => {
                        best = Some((text.to_string(), distance));
                    }
                }
            }
        }

        if let Some((matched_text, distance)) = best {
            let max_len = query.len().max(matched_text.len()).max(1);
            let max_len = u32::try_from(max_len).unwrap_or(u32::MAX);
            let distance = u32::try_from(distance).unwrap_or(u32::MAX);
            let score = (1.0 - (f64::from(distance) / f64::from(max_len))).clamp(0.0, 0.8);
            matches.push(CueMatch {
                cue: cue.clone(),
                matched_text,
                kind: CueMatchKind::Fuzzy,
                score,
            });
        }
    }

    matches.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.cue.text.cmp(&b.cue.text))
    });
    matches
}

/// Convert keyword matches into candidate records, keeping the best score per note.
#[must_use]
pub fn keyword_candidates(matches: Vec<PluginKeywordMatch>) -> Vec<KeywordCandidate> {
    let mut by_note: HashMap<String, KeywordCandidate> = HashMap::new();
    for candidate in matches {
        let entry = by_note.entry(candidate.note_id.clone()).or_insert_with(|| KeywordCandidate {
            note_id: candidate.note_id.clone(),
            score: candidate.score,
            snippet: candidate.snippet.clone(),
        });
        if candidate.score > entry.score {
            entry.score = candidate.score;
            entry.snippet = candidate.snippet;
        }
    }

    let mut candidates: Vec<KeywordCandidate> = by_note.into_values().collect();
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.note_id.cmp(&b.note_id))
    });
    candidates
}

/// Use the best cue match score as the cue component.
#[must_use]
pub fn best_cue_score(matches: &[CueMatch]) -> f64 {
    matches.iter().map(|m| m.score).fold(0.0, f64::max)
}

/// Combine cue and keyword scores with recency and confidence weights.
#[must_use]
pub fn rank_score(
    cue_score: f64,
    keyword_score: f64,
    graph_score: f64,
    recency_score: f64,
    confidence_score: f64,
    weights: SearchWeights,
) -> f64 {
    (weights.cue * cue_score)
        + (weights.keyword * keyword_score)
        + (weights.graph * graph_score)
        + (weights.recency * recency_score)
        + (weights.confidence * confidence_score)
}

/// Compute a recency score based on last access time.
#[must_use]
pub fn recency_score(note: &Note, now: DateTime<Utc>) -> f64 {
    let age = now.signed_duration_since(note.last_accessed);
    let age_seconds = age.num_seconds().max(0);
    let age_seconds = u32::try_from(age_seconds).unwrap_or(u32::MAX);
    let seconds_per_day = u32::try_from(Duration::days(1).num_seconds()).unwrap_or(u32::MAX);
    let age_days = f64::from(age_seconds) / f64::from(seconds_per_day);
    let decay_days = 30.0;
    (-age_days / decay_days).exp()
}

/// Normalize the note confidence into a 0-1 score.
#[must_use]
pub fn confidence_score(note: &Note) -> f64 {
    note.confidence.clamp(0.0, 1.0)
}

/// Expand graph neighbors from seed nodes into candidate notes.
///
/// # Errors
/// Returns an error if graph traversal fails.
pub async fn graph_candidates<G: GraphIndex>(
    graph: G,
    seeds: &[GraphNode],
    max_hops: usize,
    min_strength: f64,
    limit: usize,
) -> Result<Vec<GraphCandidate>> {
    if max_hops == 0 || seeds.is_empty() {
        return Ok(Vec::new());
    }

    let traversal = GraphTraversal::new(graph);
    let mut by_note: HashMap<String, GraphCandidate> = HashMap::new();

    for seed in seeds {
        let results = traversal.bfs(seed, max_hops, min_strength, None).await?;
        for result in results {
            let GraphNode::Note(note_id) = result.node else {
                continue;
            };

            let depth = result.depth.max(1);
            let depth = u32::try_from(depth).unwrap_or(u32::MAX);
            let score = (result.cumulative_strength / f64::from(depth)).clamp(0.0, 1.0);
            let entry = by_note.entry(note_id.to_string()).or_insert_with(|| GraphCandidate {
                note_id: note_id.to_string(),
                score,
                path: result.path.clone(),
                edge_ids: result.edge_ids.clone(),
                depth: result.depth,
            });

            if score > entry.score {
                entry.score = score;
                entry.path.clone_from(&result.path);
                entry.edge_ids.clone_from(&result.edge_ids);
                entry.depth = result.depth;
            }
        }
    }

    let mut candidates: Vec<GraphCandidate> = by_note.into_values().collect();
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.note_id.cmp(&b.note_id))
    });
    if candidates.len() > limit {
        candidates.truncate(limit);
    }
    Ok(candidates)
}
