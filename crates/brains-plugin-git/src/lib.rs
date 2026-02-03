//! Git evidence resolver for Brains.

use brains_plugin_traits::{EvidenceResolver, PluginError, Result, ValidationResult};
use std::path::{Path, PathBuf};

/// Git evidence resolver.
#[derive(Debug, Clone)]
pub struct GitEvidenceResolver {
    default_repo_path: Option<PathBuf>,
}

impl GitEvidenceResolver {
    /// Create a resolver with an optional default repo path.
    #[must_use]
    pub fn new(default_repo_path: Option<PathBuf>) -> Self {
        Self { default_repo_path }
    }

    fn find_repo(&self, path: Option<&Path>) -> Result<gix::Repository> {
        let path = path
            .map(Path::to_path_buf)
            .or_else(|| self.default_repo_path.clone())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        gix::discover(path).map_err(|error| PluginError::NotFound(error.to_string()))
    }
}

#[async_trait::async_trait]
impl EvidenceResolver for GitEvidenceResolver {
    fn kind(&self) -> &'static str {
        "git_commit"
    }

    async fn validate(&self, reference: &str) -> Result<ValidationResult> {
        let (sha, repo_path) = parse_git_reference(reference)?;
        let default_repo = self.default_repo_path.clone();
        let sha_string = sha.clone();

        tokio::task::spawn_blocking(move || {
            let resolver = GitEvidenceResolver { default_repo_path: default_repo };
            let repo = resolver.find_repo(repo_path.as_deref())?;

            let oid = gix::ObjectId::from_hex(sha.as_bytes())
                .map_err(|_| PluginError::InvalidInput(format!("invalid git sha: {sha}")))?;
            let commit = repo
                .find_commit(oid)
                .map_err(|_| PluginError::NotFound(format!("commit not found: {sha}")))?;

            let message = commit
                .message_raw()
                .map(|bytes| String::from_utf8_lossy(bytes).to_string())
                .unwrap_or_default();

            Ok(ValidationResult {
                valid: true,
                message: Some(message),
                content_hash: Some(sha_string),
            })
        })
        .await
        .map_err(|error| PluginError::Internal(error.to_string()))?
    }

    async fn resolve(&self, reference: &str) -> Result<Option<String>> {
        let result = self.validate(reference).await?;
        if result.valid { Ok(result.message) } else { Ok(None) }
    }
}

fn parse_git_reference(reference: &str) -> Result<(String, Option<PathBuf>)> {
    let reference = reference.strip_prefix("git:").unwrap_or(reference);
    if reference.trim().is_empty() {
        return Err(PluginError::InvalidInput("git reference is empty".to_string()));
    }

    if let Some((sha, repo)) = reference.split_once('@') {
        if sha.trim().is_empty() {
            return Err(PluginError::InvalidInput("git sha is empty".to_string()));
        }
        Ok((sha.to_string(), Some(PathBuf::from(repo))))
    } else {
        Ok((reference.to_string(), None))
    }
}
