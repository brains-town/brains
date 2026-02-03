//! Graph node types and traversal results.

use crate::{CueId, Error, NodeType, NoteId, Result};
use std::fmt;
use std::str::FromStr;

/// A node in the graph (either a cue or a note).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GraphNode {
    Cue(CueId),
    Note(NoteId),
}

impl GraphNode {
    /// Create a node from raw id + node type.
    ///
    /// # Errors
    /// Returns an error if the node type is invalid.
    pub fn from_parts(node_id: impl Into<String>, node_type: NodeType) -> Self {
        match node_type {
            NodeType::Cue => GraphNode::Cue(CueId::from_string(node_id.into())),
            NodeType::Note => GraphNode::Note(NoteId::from_string(node_id.into())),
        }
    }

    /// Parse a node from a string like `cue:abc` or `note:def`.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let (prefix, id) = value.split_once(':')?;
        let node_type = NodeType::from_str(prefix).ok()?;
        Some(Self::from_parts(id, node_type))
    }

    /// Convert from raw fields (`node_id`, `node_type` string).
    ///
    /// # Errors
    /// Returns an error if the node type is invalid.
    pub fn from_raw(node_id: &str, node_type: &str) -> Result<Self> {
        let parsed = NodeType::from_str(node_type)?;
        Ok(Self::from_parts(node_id, parsed))
    }

    /// Get the node id.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            GraphNode::Cue(id) => id.as_str(),
            GraphNode::Note(id) => id.as_str(),
        }
    }

    /// Get the node type.
    #[must_use]
    pub fn node_type(&self) -> NodeType {
        match self {
            GraphNode::Cue(_) => NodeType::Cue,
            GraphNode::Note(_) => NodeType::Note,
        }
    }
}

impl fmt::Display for GraphNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.node_type().as_str(), self.id())
    }
}

/// Result of a traversal.
#[derive(Debug, Clone)]
pub struct TraversalResult {
    pub node: GraphNode,
    pub depth: usize,
    pub path: Vec<GraphNode>,
    pub edge_ids: Vec<String>,
    pub cumulative_strength: f64,
}

impl TraversalResult {
    /// Validate that a traversal result has a consistent path.
    ///
    /// # Errors
    /// Returns an error if the path is empty or does not end at the node.
    pub fn validate(&self) -> Result<()> {
        let last = self
            .path
            .last()
            .ok_or_else(|| Error::InvalidInput("traversal path is empty".to_string()))?;
        if last != &self.node {
            return Err(Error::InvalidInput("traversal path does not match node".to_string()));
        }
        if self.edge_ids.len() + 1 != self.path.len() {
            return Err(Error::InvalidInput(
                "traversal edge path length does not match node path".to_string(),
            ));
        }
        Ok(())
    }
}
