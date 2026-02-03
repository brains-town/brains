//! Evidence - proof that grounds memory in reality.

use crate::{EvidenceId, NoteId, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

mod resolvers;

pub use resolvers::{FileEvidenceResolver, UrlEvidenceResolver};

/// Type of evidence
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    GitCommit { repo: Option<String>, sha: String },
    File { path: String, hash: Option<String> },
    Url { url: String },
    Code { file: String, line_start: u32, line_end: u32 },
    Terminal { command: String, output_hash: Option<String> },
}

impl EvidenceKind {
    #[must_use]
    pub fn kind_str(&self) -> &'static str {
        match self {
            EvidenceKind::GitCommit { .. } => "git_commit",
            EvidenceKind::File { .. } => "file",
            EvidenceKind::Url { .. } => "url",
            EvidenceKind::Code { .. } => "code",
            EvidenceKind::Terminal { .. } => "terminal",
        }
    }

    /// Build evidence kind from persisted record fields.
    ///
    /// # Errors
    /// Returns an error if the kind is unknown or the reference format is invalid.
    pub fn from_record(kind: &str, reference: &str, content_hash: Option<String>) -> Result<Self> {
        if let Some(parsed) = EvidenceRef::parse(reference) {
            return Ok(parsed.into());
        }

        match kind {
            "git_commit" => Ok(parse_git_reference(reference)),
            "file" => Ok(parse_file_reference(reference)),
            "url" => Ok(EvidenceKind::Url { url: reference.to_string() }),
            "code" => parse_code_reference(reference),
            "terminal" => Ok(EvidenceKind::Terminal {
                command: reference.to_string(),
                output_hash: content_hash,
            }),
            other => Err(crate::Error::InvalidInput(format!("invalid evidence kind: {other}"))),
        }
    }
}

/// Evidence - proof that grounds memory in reality
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    pub id: EvidenceId,
    pub note_id: NoteId,
    pub kind: EvidenceKind,
    pub reference: String,
    pub content_hash: Option<String>,
    pub validated: bool,
    pub last_checked: Option<DateTime<Utc>>,
    pub validation_failures: u32,
}

impl Evidence {
    /// Create new evidence
    pub fn new(note_id: NoteId, kind: EvidenceKind, reference: impl Into<String>) -> Self {
        Self {
            id: EvidenceId::new(),
            note_id,
            kind,
            reference: reference.into(),
            content_hash: None,
            validated: false,
            last_checked: None,
            validation_failures: 0,
        }
    }

    /// Create git commit evidence
    pub fn git_commit(note_id: NoteId, sha: impl Into<String>, repo: Option<String>) -> Self {
        let sha = sha.into();
        let reference = format_git_reference(&sha, repo.as_deref());
        Self::new(note_id, EvidenceKind::GitCommit { repo, sha }, reference)
    }

    /// Create file evidence
    pub fn file(note_id: NoteId, path: impl Into<String>, hash: Option<String>) -> Self {
        let path = path.into();
        let reference = format_file_reference(&path, hash.as_deref());
        Self::new(note_id, EvidenceKind::File { path, hash }, reference)
    }

    /// Create URL evidence
    pub fn url(note_id: NoteId, url: impl Into<String>) -> Self {
        let url = url.into();
        let reference = format!("url:{url}");
        Self::new(note_id, EvidenceKind::Url { url }, reference)
    }

    /// Create evidence from a reference string.
    ///
    /// # Errors
    /// Returns an error if the reference format is invalid.
    pub fn from_reference(note_id: NoteId, reference: impl Into<String>) -> Result<Self> {
        let reference = reference.into();
        let parsed = EvidenceRef::parse(&reference)
            .ok_or_else(|| crate::Error::InvalidInput("invalid evidence reference".to_string()))?;
        Ok(Self::new(note_id, parsed.into(), reference))
    }

    /// Mark as validated
    pub fn mark_validated(&mut self, content_hash: Option<String>) {
        self.validated = true;
        self.content_hash = content_hash;
        self.last_checked = Some(Utc::now());
    }

    /// Record a validation failure
    pub fn record_failure(&mut self) {
        self.validated = false;
        self.last_checked = Some(Utc::now());
        self.validation_failures += 1;
    }

    #[must_use]
    pub fn parsed_reference(&self) -> Option<EvidenceRef> {
        EvidenceRef::parse(&self.reference)
    }
}

/// Parsed evidence reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceRef {
    Git { sha: String, repo_path: Option<String> },
    File { path: String, hash: Option<String> },
    Url { url: String },
}

impl EvidenceRef {
    /// Parse from string like "git:abc123" or "<file:/path/to/file#sha256>".
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let (prefix, rest) = value.split_once(':')?;
        match prefix {
            "git" => {
                let (sha, repo) = split_repo(rest);
                Some(EvidenceRef::Git { sha, repo_path: repo })
            }
            "file" => {
                let (path, hash) = split_hash(rest);
                Some(EvidenceRef::File { path, hash })
            }
            "url" => Some(EvidenceRef::Url { url: rest.to_string() }),
            _ => None,
        }
    }
}

impl From<EvidenceRef> for EvidenceKind {
    fn from(reference: EvidenceRef) -> Self {
        match reference {
            EvidenceRef::Git { sha, repo_path } => EvidenceKind::GitCommit { repo: repo_path, sha },
            EvidenceRef::File { path, hash } => EvidenceKind::File { path, hash },
            EvidenceRef::Url { url } => EvidenceKind::Url { url },
        }
    }
}

fn split_repo(value: &str) -> (String, Option<String>) {
    if let Some((sha, repo)) = value.split_once('@') {
        (sha.to_string(), Some(repo.to_string()))
    } else {
        (value.to_string(), None)
    }
}

fn split_hash(value: &str) -> (String, Option<String>) {
    if let Some((path, hash)) = value.split_once('#') {
        (path.to_string(), Some(hash.to_string()))
    } else {
        (value.to_string(), None)
    }
}

fn format_git_reference(sha: &str, repo: Option<&str>) -> String {
    match repo {
        Some(repo) => format!("git:{sha}@{repo}"),
        None => format!("git:{sha}"),
    }
}

fn format_file_reference(path: &str, hash: Option<&str>) -> String {
    match hash {
        Some(hash) => format!("file:{path}#{hash}"),
        None => format!("file:{path}"),
    }
}

fn parse_git_reference(reference: &str) -> EvidenceKind {
    let (sha, repo) = split_repo(reference);
    EvidenceKind::GitCommit { repo, sha }
}

fn parse_file_reference(reference: &str) -> EvidenceKind {
    let (path, hash) = split_hash(reference);
    EvidenceKind::File { path, hash }
}

fn parse_code_reference(reference: &str) -> Result<EvidenceKind> {
    let (file, range) = reference
        .split_once(':')
        .ok_or_else(|| crate::Error::InvalidInput("invalid code reference".to_string()))?;
    let (start, end) = range
        .split_once('-')
        .ok_or_else(|| crate::Error::InvalidInput("invalid code range".to_string()))?;
    let line_start = u32::from_str(start)
        .map_err(|_| crate::Error::InvalidInput("invalid code line start".to_string()))?;
    let line_end = u32::from_str(end)
        .map_err(|_| crate::Error::InvalidInput("invalid code line end".to_string()))?;

    Ok(EvidenceKind::Code { file: file.to_string(), line_start, line_end })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_git_evidence() {
        let ev = Evidence::git_commit(
            NoteId::from_string("note_1"),
            "abc123",
            Some("myrepo".to_string()),
        );
        match &ev.kind {
            EvidenceKind::GitCommit { repo, sha } => {
                assert_eq!(repo.as_deref(), Some("myrepo"));
                assert_eq!(sha, "abc123");
            }
            _ => panic!("wrong kind"),
        }
    }
}
