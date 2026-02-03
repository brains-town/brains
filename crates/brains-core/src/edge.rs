//! Edge - relationships between cues and notes

use crate::{EdgeId, Error};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Type of relationship
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeType {
    RelatedTo,
    SolvedBy,
    CausedBy,
    DependsOn,
    LeadsTo,
    Contradicts,
}

/// Type of node in the graph
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    Cue,
    Note,
}

impl NodeType {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeType::Cue => "cue",
            NodeType::Note => "note",
        }
    }
}

impl FromStr for NodeType {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_lowercase().as_str() {
            "cue" => Ok(NodeType::Cue),
            "note" => Ok(NodeType::Note),
            other => Err(Error::InvalidInput(format!("invalid node type: {other}"))),
        }
    }
}

impl EdgeType {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            EdgeType::RelatedTo => "related_to",
            EdgeType::SolvedBy => "solved_by",
            EdgeType::CausedBy => "caused_by",
            EdgeType::DependsOn => "depends_on",
            EdgeType::LeadsTo => "leads_to",
            EdgeType::Contradicts => "contradicts",
        }
    }
}

impl FromStr for EdgeType {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let normalized = value.to_lowercase().replace('-', "_");
        match normalized.as_str() {
            "related_to" => Ok(EdgeType::RelatedTo),
            "solved_by" => Ok(EdgeType::SolvedBy),
            "caused_by" => Ok(EdgeType::CausedBy),
            "depends_on" => Ok(EdgeType::DependsOn),
            "leads_to" => Ok(EdgeType::LeadsTo),
            "contradicts" => Ok(EdgeType::Contradicts),
            other => Err(Error::InvalidInput(format!("invalid edge type: {other}"))),
        }
    }
}

/// Edge - relationship between cues/notes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub id: EdgeId,
    pub from_id: String,
    pub to_id: String,
    pub from_type: NodeType,
    pub to_type: NodeType,
    pub edge_type: EdgeType,
    pub strength: f64,
    pub created_at: DateTime<Utc>,
    pub last_reinforced: DateTime<Utc>,
    pub access_count: u64,
}

impl Edge {
    /// Create a new edge
    #[must_use]
    pub fn new(
        from_id: impl Into<String>,
        from_type: NodeType,
        to_id: impl Into<String>,
        to_type: NodeType,
        edge_type: EdgeType,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: EdgeId::new(),
            from_id: from_id.into(),
            to_id: to_id.into(),
            from_type,
            to_type,
            edge_type,
            strength: 0.5,
            created_at: now,
            last_reinforced: now,
            access_count: 0,
        }
    }

    /// Reinforce this edge (increase strength)
    pub fn reinforce(&mut self, amount: f64) {
        self.strength = (self.strength + amount).clamp(0.0, 1.0);
        self.last_reinforced = Utc::now();
        self.access_count += 1;
    }

    /// Decay this edge (decrease strength)
    pub fn decay(&mut self, amount: f64) {
        self.strength = (self.strength - amount).clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_edge_creation() {
        let edge = Edge::new("cue_1", NodeType::Cue, "note_1", NodeType::Note, EdgeType::RelatedTo);

        assert_eq!(edge.from_type, NodeType::Cue);
        assert_eq!(edge.to_type, NodeType::Note);
        assert!((edge.strength - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn test_edge_reinforce() {
        let mut edge = Edge::new("a", NodeType::Cue, "b", NodeType::Cue, EdgeType::RelatedTo);
        edge.reinforce(0.2);

        assert!((edge.strength - 0.7).abs() < f64::EPSILON);
        assert_eq!(edge.access_count, 1);
    }
}
