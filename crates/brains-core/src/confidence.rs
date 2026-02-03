//! Confidence scoring utilities.

use crate::{Evidence, Note};
use chrono::{DateTime, Duration, Utc};

/// Policy for evidence-based confidence scoring.
#[derive(Debug, Clone, Copy)]
pub struct ConfidencePolicy {
    pub base: f64,
    pub valid_evidence_boost: f64,
    pub failure_penalty: f64,
    pub min: f64,
    pub max: f64,
}

impl Default for ConfidencePolicy {
    fn default() -> Self {
        Self { base: 0.5, valid_evidence_boost: 0.08, failure_penalty: 0.1, min: 0.1, max: 1.0 }
    }
}

/// Compute confidence from evidence signals.
#[must_use]
pub fn confidence_from_evidence(
    note: &Note,
    evidence: &[Evidence],
    policy: ConfidencePolicy,
) -> f64 {
    if evidence.is_empty() {
        return note.confidence.clamp(policy.min, policy.max);
    }

    let valid_count = evidence.iter().filter(|e| e.validated).count();
    let valid_count = u32::try_from(valid_count).unwrap_or(u32::MAX);
    let valid_count = f64::from(valid_count);
    let failures = evidence.iter().map(|e| f64::from(e.validation_failures)).sum::<f64>();

    let mut score = policy.base + (valid_count * policy.valid_evidence_boost);
    score -= failures * policy.failure_penalty;
    score.clamp(policy.min, policy.max)
}

/// Policy for confidence decay.
#[derive(Debug, Clone, Copy)]
pub struct ConfidenceDecay {
    pub half_life_days: f64,
    pub min: f64,
}

impl Default for ConfidenceDecay {
    fn default() -> Self {
        Self { half_life_days: 60.0, min: 0.1 }
    }
}

/// Apply confidence decay based on last access time.
#[must_use]
pub fn decay_confidence(
    confidence: f64,
    last_accessed: DateTime<Utc>,
    now: DateTime<Utc>,
    policy: ConfidenceDecay,
) -> f64 {
    let age_seconds = now.signed_duration_since(last_accessed).num_seconds().max(0);
    let age_seconds = u32::try_from(age_seconds).unwrap_or(u32::MAX);
    let seconds_per_day = Duration::days(1).num_seconds();
    let seconds_per_day = u32::try_from(seconds_per_day).unwrap_or(u32::MAX);
    let age_days = f64::from(age_seconds) / f64::from(seconds_per_day);

    if policy.half_life_days <= 0.0 {
        return confidence.clamp(policy.min, 1.0);
    }

    let decay_factor = (-std::f64::consts::LN_2 * age_days / policy.half_life_days).exp();
    (confidence * decay_factor).clamp(policy.min, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Evidence, EvidenceKind, NoteId};

    #[test]
    fn confidence_increases_with_valid_evidence() {
        let note = Note::new("test", "ctx");
        let mut evidence = Evidence::new(
            NoteId::from_string("note_1"),
            EvidenceKind::Url { url: "https://example.com".to_string() },
            "url:https://example.com",
        );
        evidence.mark_validated(Some("etag".to_string()));

        let score = confidence_from_evidence(&note, &[evidence], ConfidencePolicy::default());
        assert!(score > note.confidence);
    }

    #[test]
    fn decay_reduces_confidence() {
        let now = Utc::now();
        let past = now - Duration::days(120);
        let decayed = decay_confidence(1.0, past, now, ConfidenceDecay::default());
        assert!(decayed < 1.0);
    }
}
