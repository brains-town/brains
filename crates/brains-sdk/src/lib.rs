//! Brains SDK - Build plugins for the Brains memory system
//!
//! This SDK provides traits and utilities for building Brains plugins.
//!
//! # Plugin Types
//!
//! - **Storage**: Persistence backends (`SQLite`, Postgres, etc.)
//! - **`KeywordIndex`**: Full-text search (FTS5, Tantivy, etc.)
//! - **`GraphIndex`**: Edge traversal and path finding
//! - **`VectorIndex`**: Semantic similarity search
//! - **`EvidenceResolver`**: Validate evidence references (git, files, URLs)
//!
//! # Example
//!
//! ```rust,ignore
//! use brains_sdk::prelude::*;
//!
//! pub struct MyStorage;
//!
//! #[async_trait]
//! impl Storage for MyStorage {
//!     // ... implement storage methods
//! }
//! ```

pub mod prelude;
pub mod testing;

// Re-export everything from plugin traits
pub use brains_plugin_traits::*;

// Re-export async_trait for convenience
pub use async_trait::async_trait;
