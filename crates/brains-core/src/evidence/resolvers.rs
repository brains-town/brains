//! Evidence resolvers for file/url references.

use crate::EvidenceRef;
use brains_plugin_traits::{EvidenceResolver, PluginError, Result, ValidationResult};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// Resolve and validate local file evidence.
#[derive(Debug, Default, Clone)]
pub struct FileEvidenceResolver;

#[async_trait::async_trait]
impl EvidenceResolver for FileEvidenceResolver {
    fn kind(&self) -> &'static str {
        "file"
    }

    async fn validate(&self, reference: &str) -> Result<ValidationResult> {
        let EvidenceRef::File { path, hash } = EvidenceRef::parse(reference)
            .ok_or_else(|| PluginError::InvalidInput("invalid file reference".to_string()))?
        else {
            return Err(PluginError::InvalidInput("invalid file reference".to_string()));
        };

        let path = PathBuf::from(path);
        let content = tokio::fs::read(&path)
            .await
            .map_err(|error| PluginError::NotFound(error.to_string()))?;

        let mut hasher = Sha256::new();
        hasher.update(content);
        let digest = hasher.finalize();
        let computed = format!("{digest:x}");

        if let Some(expected) = hash {
            if !computed.eq_ignore_ascii_case(&expected) {
                return Ok(ValidationResult {
                    valid: false,
                    message: Some("file hash mismatch".to_string()),
                    content_hash: Some(computed),
                });
            }
        }

        Ok(ValidationResult {
            valid: true,
            message: Some(path.display().to_string()),
            content_hash: Some(computed),
        })
    }

    async fn resolve(&self, reference: &str) -> Result<Option<String>> {
        let EvidenceRef::File { path, .. } = EvidenceRef::parse(reference)
            .ok_or_else(|| PluginError::InvalidInput("invalid file reference".to_string()))?
        else {
            return Err(PluginError::InvalidInput("invalid file reference".to_string()));
        };

        let content = tokio::fs::read_to_string(path)
            .await
            .map_err(|error| PluginError::NotFound(error.to_string()))?;
        Ok(Some(content))
    }
}
