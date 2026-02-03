//! Graph traversal algorithms.

use crate::graph::types::{GraphNode, TraversalResult};
use crate::{EdgeType, Error, Result};
use brains_plugin_traits::{Direction, GraphIndex};
use std::collections::{HashSet, VecDeque};

type FrontierEntry = (GraphNode, usize, Vec<GraphNode>, Vec<String>, f64);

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
        let mut frontier: VecDeque<FrontierEntry> = VecDeque::new();
        let mut results = Vec::new();

        visited.insert(seed.clone());
        frontier.push_back((seed.clone(), 0, vec![seed.clone()], Vec::new(), 1.0));

        while let Some((node, depth, path, edge_ids, cumulative)) =
            if bfs { frontier.pop_front() } else { frontier.pop_back() }
        {
            if depth >= max_depth {
                continue;
            }

            let neighbors = self
                .graph
                .neighbors(node.id(), node.node_type().as_str(), Direction::Both, 200)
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

                frontier.push_back((
                    neighbor_node,
                    depth + 1,
                    new_path,
                    new_edge_ids,
                    new_strength,
                ));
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

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use brains_plugin_traits::{Direction, GraphIndex, Neighbor, Result as PluginResult};
    use std::collections::HashMap;

    #[derive(Default)]
    struct TestGraph {
        neighbors: HashMap<(String, String), Vec<Neighbor>>,
    }

    impl TestGraph {
        fn add_neighbor(&mut self, node_id: &str, node_type: &str, neighbor: Neighbor) {
            self.neighbors
                .entry((node_id.to_string(), node_type.to_string()))
                .or_default()
                .push(neighbor);
        }
    }

    #[async_trait]
    impl GraphIndex for TestGraph {
        async fn neighbors(
            &self,
            node_id: &str,
            node_type: &str,
            _direction: Direction,
            _limit: usize,
        ) -> PluginResult<Vec<Neighbor>> {
            Ok(self
                .neighbors
                .get(&(node_id.to_string(), node_type.to_string()))
                .cloned()
                .unwrap_or_default())
        }
    }

    fn build_graph() -> TestGraph {
        let mut graph = TestGraph::default();
        graph.add_neighbor(
            "cue_1",
            "cue",
            Neighbor {
                node_id: "note_1".to_string(),
                node_type: "note".to_string(),
                edge_id: "edge_1".to_string(),
                edge_type: "related_to".to_string(),
                strength: 0.9,
            },
        );
        graph.add_neighbor(
            "note_1",
            "note",
            Neighbor {
                node_id: "note_2".to_string(),
                node_type: "note".to_string(),
                edge_id: "edge_2".to_string(),
                edge_type: "related_to".to_string(),
                strength: 0.8,
            },
        );
        graph.add_neighbor(
            "note_2",
            "note",
            Neighbor {
                node_id: "note_1".to_string(),
                node_type: "note".to_string(),
                edge_id: "edge_3".to_string(),
                edge_type: "related_to".to_string(),
                strength: 0.7,
            },
        );
        graph
    }

    #[tokio::test]
    async fn bfs_traversal_respects_depth_and_cycles() {
        let graph = build_graph();
        let traversal = GraphTraversal::new(graph);
        let seed = GraphNode::parse("cue:cue_1").expect("valid seed");

        let results = traversal.bfs(&seed, 3, 0.0, None).await.expect("bfs");
        assert_eq!(results.len(), 2);

        let mut depths = HashMap::new();
        for result in &results {
            result.validate().expect("valid traversal result");
            let GraphNode::Note(note_id) = &result.node else { continue };
            depths.insert(note_id.as_str().to_string(), result.depth);
            assert_eq!(result.edge_ids.len() + 1, result.path.len());
        }

        assert_eq!(depths.get("note_1"), Some(&1));
        assert_eq!(depths.get("note_2"), Some(&2));
    }

    #[tokio::test]
    async fn dfs_traversal_returns_paths() {
        let graph = build_graph();
        let traversal = GraphTraversal::new(graph);
        let seed = GraphNode::parse("cue:cue_1").expect("valid seed");

        let results = traversal.dfs(&seed, 2, 0.0, None).await.expect("dfs");
        assert_eq!(results.len(), 2);

        for result in results {
            result.validate().expect("valid traversal result");
            assert!(!result.edge_ids.is_empty());
        }
    }
}
