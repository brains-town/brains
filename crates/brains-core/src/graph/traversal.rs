//! Graph traversal algorithms.

use crate::graph::types::{GraphNode, TraversalResult};
use crate::{EdgeType, Error, Result};
use brains_plugin_traits::{Direction, GraphIndex};
use std::collections::{HashSet, VecDeque};

/// Graph traversal helper.
pub struct GraphTraversal<G> {
    graph: G,
}

impl<G> GraphTraversal<G>
where
    G: GraphIndex,
{
    #[must_use]
    pub fn new(graph: G) -> Self {
        Self { graph }
    }

    /// Breadth-first traversal from a seed node.
    ///
    /// # Errors
    /// Returns an error if graph queries fail or neighbor data is invalid.
    pub async fn bfs(
        &self,
        seed: &GraphNode,
        max_depth: usize,
        min_strength: f64,
        edge_types: Option<&[EdgeType]>,
    ) -> Result<Vec<TraversalResult>> {
        self.traverse(seed, max_depth, min_strength, edge_types, true).await
    }

    /// Depth-first traversal from a seed node.
    ///
    /// # Errors
    /// Returns an error if graph queries fail or neighbor data is invalid.
    pub async fn dfs(
        &self,
        seed: &GraphNode,
        max_depth: usize,
        min_strength: f64,
        edge_types: Option<&[EdgeType]>,
    ) -> Result<Vec<TraversalResult>> {
        self.traverse(seed, max_depth, min_strength, edge_types, false).await
    }

    async fn traverse(
        &self,
        seed: &GraphNode,
        max_depth: usize,
        min_strength: f64,
        edge_types: Option<&[EdgeType]>,
        bfs: bool,
    ) -> Result<Vec<TraversalResult>> {
        let mut visited: HashSet<GraphNode> = HashSet::new();
        let mut frontier: VecDeque<(GraphNode, usize, Vec<GraphNode>, Vec<String>, f64)> =
            VecDeque::new();
        let mut results = Vec::new();

        visited.insert(seed.clone());
        frontier.push_back((seed.clone(), 0, vec![seed.clone()], Vec::new(), 1.0));

        while let Some((node, depth, path, edge_ids, cumulative)) = if bfs {
            frontier.pop_front()
        } else {
            frontier.pop_back()
        } {
            if depth >= max_depth {
                continue;
            }

            let neighbors = self
                .graph
                .neighbors(
                    node.id(),
                    node.node_type().as_str(),
                    Direction::Both,
                    200,
                )
                .await
                .map_err(|error| Error::Storage(error.to_string()))?;

            for neighbor in neighbors {
                if neighbor.strength < min_strength {
                    continue;
                }
                if !edge_type_allowed(&neighbor.edge_type, edge_types) {
                    continue;
                }

                let neighbor_node = GraphNode::from_raw(&neighbor.node_id, &neighbor.node_type)?;
                if !visited.insert(neighbor_node.clone()) {
                    continue;
                }

                let mut new_path = path.clone();
                new_path.push(neighbor_node.clone());
                let mut new_edge_ids = edge_ids.clone();
                new_edge_ids.push(neighbor.edge_id.clone());
                let new_strength = cumulative * neighbor.strength;

                results.push(TraversalResult {
                    node: neighbor_node.clone(),
                    depth: depth + 1,
                    path: new_path.clone(),
                    edge_ids: new_edge_ids.clone(),
                    cumulative_strength: new_strength,
                });

                frontier.push_back((neighbor_node, depth + 1, new_path, new_edge_ids, new_strength));
            }
        }

        Ok(results)
    }
}

fn edge_type_allowed(edge_type: &str, filter: Option<&[EdgeType]>) -> bool {
    let Some(filter) = filter else {
        return true;
    };

    filter.iter().any(|allowed| edge_type.eq_ignore_ascii_case(allowed.as_str()))
}
