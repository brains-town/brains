//! SQLite error types

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SqliteError {
    #[error("not found: {0}")]
    NotFound(String),

    #[error("already exists: {0}")]
    AlreadyExists(String),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("migration error: {0}")]
    Migration(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("task join error: {0}")]
    TaskJoin(String),
}

impl From<SqliteError> for brains_plugin_traits::PluginError {
    fn from(e: SqliteError) -> Self {
        match e {
            SqliteError::NotFound(msg) => Self::NotFound(msg),
            SqliteError::AlreadyExists(msg) => Self::AlreadyExists(msg),
            SqliteError::Database(e) => Self::Query(e.to_string()),
            SqliteError::Json(e) => Self::InvalidInput(e.to_string()),
            SqliteError::Migration(msg) => Self::Internal(msg),
            SqliteError::Io(e) => Self::Io(e),
            SqliteError::TaskJoin(msg) => Self::Internal(msg),
        }
    }
}
