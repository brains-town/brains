//! Brains Core - Domain model and retrieval logic for the Brains memory system.

pub mod error;

pub use error::Error;

/// Result type alias using brains-core Error
pub type Result<T> = std::result::Result<T, Error>;
