use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::db::auto_projects::Finding;
use crate::db::chat_pull_request_reviews::{Phase, ReviewRow, Verdict};

/// Zone's independent review of a pull request's head, as its status shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Review {
    pub phase: Phase,
    pub reviewer: Option<String>,
    pub verdict: Option<Verdict>,
    pub summary: Option<String>,
    pub findings: Vec<Finding>,
    /// Why a failed review reached no verdict.
    pub reason: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
}

impl Review {
    pub const WAITING: &str = "Zone has not reviewed its head yet.";
    pub const REVIEWING: &str = "Zone is reviewing its head.";
    pub const FAILED: &str = "Zone could not review its head.";

    /// A head no status read has found passing its checks yet, or one whose
    /// review could not be read, which is never taken as reviewed.
    pub fn unreviewed() -> Self {
        Self {
            phase: Phase::Waiting,
            reviewer: None,
            verdict: None,
            summary: None,
            findings: Vec::new(),
            reason: None,
            reviewed_at: None,
        }
    }

    /// Whether the head may merge as far as review goes: a bot reviewed it,
    /// or Zone's review approved it and raised nothing.
    pub fn clears(&self) -> bool {
        match self.phase {
            Phase::Bot => true,
            Phase::Reviewed => self.verdict == Some(Verdict::Approve) && self.findings.is_empty(),
            Phase::Waiting | Phase::Reviewing | Phase::Failed => false,
        }
    }

    /// Whether Zone's review of the head asked for anything to change.
    pub fn objects(&self) -> bool {
        self.phase == Phase::Reviewed && !self.clears()
    }

    /// Why the head may not merge yet, as far as review goes.
    pub fn holding(&self) -> Option<String> {
        match self.phase {
            Phase::Bot => None,
            Phase::Reviewed if self.clears() => None,
            Phase::Reviewed => Some(format!("Zone's review of its head {}.", self.found())),
            Phase::Waiting => Some(Self::WAITING.to_string()),
            Phase::Reviewing => Some(Self::REVIEWING.to_string()),
            Phase::Failed => Some(Self::FAILED.to_string()),
        }
    }

    /// What the review found, in words.
    pub fn found(&self) -> String {
        match self.findings.len() {
            0 if self.verdict == Some(Verdict::Approve) => "found nothing to change".to_string(),
            0 => "requested changes".to_string(),
            1 => "found 1 finding".to_string(),
            count => format!("found {count} findings"),
        }
    }
}

impl From<ReviewRow> for Review {
    fn from(row: ReviewRow) -> Self {
        Self {
            phase: row.phase(),
            verdict: row.verdict(),
            reviewer: row.reviewer,
            summary: row.summary,
            findings: row.findings.0,
            reason: row.reason,
            reviewed_at: row.reviewed_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding() -> Finding {
        Finding {
            id: "r1-1".to_string(),
            severity: "major".to_string(),
            file: Some("src/cart.ts".to_string()),
            line: Some(3),
            title: "Tax is ignored".to_string(),
            detail: "Add it to the total.".to_string(),
            thread_id: None,
            reviewer: None,
        }
    }

    fn reviewed(verdict: Verdict, findings: Vec<Finding>) -> Review {
        Review {
            phase: Phase::Reviewed,
            reviewer: Some("gemma3:27b".to_string()),
            verdict: Some(verdict),
            summary: Some("Read it.".to_string()),
            findings,
            reason: None,
            reviewed_at: Some(Utc::now()),
        }
    }

    #[test]
    fn only_a_bot_or_a_clean_approval_clears_a_head() {
        assert!(
            Review {
                phase: Phase::Bot,
                ..Review::unreviewed()
            }
            .clears()
        );
        assert!(reviewed(Verdict::Approve, Vec::new()).clears());
        for (reason, review) in [
            (
                "an approval with a finding",
                reviewed(Verdict::Approve, vec![finding()]),
            ),
            (
                "a request with nothing listed",
                reviewed(Verdict::RequestChanges, Vec::new()),
            ),
            ("a review not yet run", Review::unreviewed()),
            (
                "a review still running",
                Review {
                    phase: Phase::Reviewing,
                    ..Review::unreviewed()
                },
            ),
            (
                "a review that failed",
                Review {
                    phase: Phase::Failed,
                    ..Review::unreviewed()
                },
            ),
        ] {
            assert!(!review.clears(), "{reason} cleared the head");
            assert!(review.holding().is_some(), "{reason} gave no reason");
        }
    }

    #[test]
    fn only_a_finished_review_objects() {
        assert!(reviewed(Verdict::Approve, vec![finding()]).objects());
        assert!(reviewed(Verdict::RequestChanges, Vec::new()).objects());
        assert!(!reviewed(Verdict::Approve, Vec::new()).objects());
        assert!(!Review::unreviewed().objects());
    }

    #[test]
    fn findings_are_counted_in_words() {
        assert_eq!(
            reviewed(Verdict::RequestChanges, vec![finding(), finding()]).found(),
            "found 2 findings"
        );
        assert_eq!(
            reviewed(Verdict::Approve, vec![finding()]).found(),
            "found 1 finding"
        );
        assert_eq!(
            reviewed(Verdict::Approve, Vec::new()).found(),
            "found nothing to change"
        );
    }
}
