//! Edge strength policies.

use crate::Edge;

/// Reinforcement policy for graph edges.
#[derive(Debug, Clone, Copy)]
pub struct EdgeReinforcement {
    pub base_amount: f64,
    pub depth_decay: f64,
}

impl Default for EdgeReinforcement {
    fn default() -> Self {
        Self { base_amount: 0.1, depth_decay: 0.7 }
    }
}

impl EdgeReinforcement {
    #[must_use]
    pub fn amount_for_depth(&self, depth: usize) -> f64 {
        if depth == 0 {
            return 0.0;
        }
        let depth = depth.saturating_sub(1) as i32;
        (self.base_amount * self.depth_decay.powi(depth)).clamp(0.0, 1.0)
    }

    /// Reinforce an edge based on traversal depth.
    pub fn reinforce(&self, edge: &mut Edge, depth: usize) {
        let amount = self.amount_for_depth(depth);
        edge.reinforce(amount);
    }
}
