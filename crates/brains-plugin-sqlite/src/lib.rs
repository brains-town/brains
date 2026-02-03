//! `SQLite` storage plugin for Brains

mod connection;
mod cue_notes;
mod cues;
mod edges;
mod error;
mod evidence;
mod migrations;
mod notes;

pub use connection::SqliteStorage;
pub use error::SqliteError;

/// Result type for `SQLite` operations
pub type Result<T> = std::result::Result<T, SqliteError>;
