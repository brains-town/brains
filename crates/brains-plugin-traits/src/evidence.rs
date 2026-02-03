//! Evidence resolver trait

use crate::Result;
use async_trait::async_trait;

/// Evidence validation result
#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub valid: bool,
    pub message: Option<String>,
    pub content_hash: Option<String>,
}

/// Evidence resolver trait
///
/// Implementations validate and resolve evidence references.
#[async_trait]
pub trait EvidenceResolver: Send + Sync {
    /// The kind of evidence this resolver handles (e.g., "`git_commit`", "`file`", "`url`")
    fn kind(&self) -> &'static str;

    /// Validate an evidence reference
    async fn validate(&self, reference: &str) -> Result<ValidationResult>;

    /// Resolve an evidence reference to its content (if applicable)
    async fn resolve(&self, reference: &str) -> Result<Option<String>>;
}
