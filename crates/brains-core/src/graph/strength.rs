//! Edge strength policies.

use crate::Edge;
use chrono::{DateTime, Duration, Utc};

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
        let depth = depth.saturating_sub(1);
        let depth = i32::try_from(depth).unwrap_or(i32::MAX);
        (self.base_amount * self.depth_decay.powi(depth)).clamp(0.0, 1.0)
    }

    /// Reinforce an edge based on traversal depth.
    pub fn reinforce(&self, edge: &mut Edge, depth: usize) {
        let amount = self.amount_for_depth(depth);
        edge.reinforce(amount);
    }
}

/// Decay policy for graph edges.
#[derive(Debug, Clone, Copy)]
pub struct EdgeDecay {
    pub half_life_days: f64,
    pub max_decay: f64,
}

impl Default for EdgeDecay {
    fn default() -> Self {
        Self { half_life_days: 30.0, max_decay: 0.2 }
    }
}

impl EdgeDecay {
    #[must_use]
    pub fn amount_for_age(&self, last_reinforced: DateTime<Utc>, now: DateTime<Utc>) -> f64 {
        let age = now.signed_duration_since(last_reinforced);
        let age_seconds = age.num_seconds().max(0);
        let age_seconds = u32::try_from(age_seconds).unwrap_or(u32::MAX);
        let seconds_per_day = Duration::days(1).num_seconds();
        let seconds_per_day = u32::try_from(seconds_per_day).unwrap_or(u32::MAX);
        let age_days = f64::from(age_seconds) / f64::from(seconds_per_day);
        let normalized = (age_days / self.half_life_days).clamp(0.0, 1.0);
        (self.max_decay * normalized).clamp(0.0, self.max_decay)
    }

    /// Apply decay to an edge based on time since last reinforcement.
    pub fn apply(&self, edge: &mut Edge, now: DateTime<Utc>) {
        let amount = self.amount_for_age(edge.last_reinforced, now);
        edge.decay(amount);
    }
}
