//! Test utilities for Brains

/// Generate a random test ID
#[must_use]
pub fn random_id() -> String {
    format!("test_{}", rand_id())
}

fn rand_id() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    u64::try_from(nanos).unwrap_or(u64::MAX)
}
