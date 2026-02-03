//! Evidence resolvers for file/url references.

use crate::EvidenceRef;
use brains_plugin_traits::{EvidenceResolver, PluginError, Result, ValidationResult};
use reqwest::header::ETAG;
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

        if let Some(expected) = hash
            && !computed.eq_ignore_ascii_case(&expected)
        {
            return Ok(ValidationResult {
                valid: false,
                message: Some("file hash mismatch".to_string()),
                content_hash: Some(computed),
            });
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

/// Resolve and validate URL evidence.
#[derive(Debug, Clone)]
pub struct UrlEvidenceResolver {
    client: reqwest::Client,
}

impl Default for UrlEvidenceResolver {
    fn default() -> Self {
        Self { client: reqwest::Client::new() }
    }
}

#[async_trait::async_trait]
impl EvidenceResolver for UrlEvidenceResolver {
    fn kind(&self) -> &'static str {
        "url"
    }

    async fn validate(&self, reference: &str) -> Result<ValidationResult> {
        let EvidenceRef::Url { url } = EvidenceRef::parse(reference)
            .ok_or_else(|| PluginError::InvalidInput("invalid url reference".to_string()))?
        else {
            return Err(PluginError::InvalidInput("invalid url reference".to_string()));
        };

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|error| PluginError::Connection(error.to_string()))?;

        if !response.status().is_success() {
            return Ok(ValidationResult {
                valid: false,
                message: Some(format!("status {}", response.status())),
                content_hash: None,
            });
        }

        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(ToString::to_string);

        Ok(ValidationResult {
            valid: true,
            message: Some("reachable".to_string()),
            content_hash: etag,
        })
    }

    async fn resolve(&self, _reference: &str) -> Result<Option<String>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    fn temp_path(prefix: &str) -> PathBuf {
        let file_name = format!("{prefix}-{}.txt", uuid::Uuid::new_v4());
        std::env::temp_dir().join(file_name)
    }

    #[tokio::test]
    async fn file_resolver_validates_hash() {
        let path = temp_path("brains-evidence");
        let content = b"evidence for validation";

        tokio::fs::write(&path, content).await.expect("write temp evidence file");

        let mut hasher = Sha256::new();
        hasher.update(content);
        let expected = format!("{:x}", hasher.finalize());
        let reference = format!("file:{}#{}", path.display(), expected);

        let resolver = FileEvidenceResolver;
        let result = resolver.validate(&reference).await.expect("validate file evidence");

        assert!(result.valid, "expected file evidence to validate");
        assert_eq!(result.content_hash.as_deref(), Some(expected.as_str()));

        let _ = tokio::fs::remove_file(&path).await;
    }

    #[tokio::test]
    async fn file_resolver_detects_mismatch() {
        let path = temp_path("brains-evidence-mismatch");
        let content = b"evidence with mismatch";

        tokio::fs::write(&path, content).await.expect("write temp evidence file");

        let reference = format!("file:{}#deadbeef", path.display());
        let resolver = FileEvidenceResolver;
        let result = resolver.validate(&reference).await.expect("validate file evidence mismatch");

        assert!(!result.valid, "expected file evidence to report mismatch");
        assert!(result.content_hash.is_some());

        let _ = tokio::fs::remove_file(&path).await;
    }
}
