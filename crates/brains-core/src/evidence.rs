//! Evidence - proof that grounds memory in reality

use crate::EvidenceId;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Type of evidence
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    GitCommit { repo: String, sha: String },
    File { path: String, hash: Option<String> },
    Url { url: String },
    Code { file: String, line_start: u32, line_end: u32 },
    Terminal { command: String, output_hash: Option<String> },
}

/// Evidence - proof that grounds memory in reality
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    pub id: EvidenceId,
    pub kind: EvidenceKind,
    pub validated: bool,
    pub last_checked: Option<DateTime<Utc>>,
    pub validation_failures: u32,
}

impl Evidence {
    /// Create new evidence
    #[must_use]
    pub fn new(kind: EvidenceKind) -> Self {
        Self {
            id: EvidenceId::new(),
            kind,
            validated: false,
            last_checked: None,
            validation_failures: 0,
        }
    }

    /// Create git commit evidence
    #[must_use]
    pub fn git_commit(repo: impl Into<String>, sha: impl Into<String>) -> Self {
        Self::new(EvidenceKind::GitCommit {
            repo: repo.into(),
            sha: sha.into(),
        })
    }

    /// Create file evidence
    #[must_use]
    pub fn file(path: impl Into<String>) -> Self {
        Self::new(EvidenceKind::File {
            path: path.into(),
            hash: None,
        })
    }

    /// Create URL evidence
    #[must_use]
    pub fn url(url: impl Into<String>) -> Self {
        Self::new(EvidenceKind::Url { url: url.into() })
    }

    /// Mark as validated
    pub fn mark_validated(&mut self) {
        self.validated = true;
        self.last_checked = Some(Utc::now());
    }

    /// Record a validation failure
    pub fn record_failure(&mut self) {
        self.validated = false;
        self.last_checked = Some(Utc::now());
        self.validation_failures += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_git_evidence() {
        let ev = Evidence::git_commit("myrepo", "abc123");
        match &ev.kind {
            EvidenceKind::GitCommit { repo, sha } => {
                assert_eq!(repo, "myrepo");
                assert_eq!(sha, "abc123");
            }
            _ => panic!("wrong kind"),
        }
    }
}
