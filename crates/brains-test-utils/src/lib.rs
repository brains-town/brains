//! Test utilities for Brains

/// Generate a random test ID
pub fn random_id() -> String {
    format!("test_{}", rand_id())
}

fn rand_id() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}
