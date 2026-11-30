use crate::db::auto_projects::Finding;

use super::checks::Checks;
use super::mergeable::Mergeable;
use super::review::Review;
use super::status::Status;

/// Why a pull request wants fixing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Complaint {
    Conflicted,
    Failing,
    /// Zone's independent review of its head asked for these changes.
    Findings(Review),
}

impl Complaint {
    /// What, if anything, `status` says wants fixing. A conflict outranks a
    /// failing check, since the checks that ran did so against a merge that no
    /// longer applies, and both outrank a review, which only runs once the
    /// checks pass. Pending, passing, absent or unreadable checks on a
    /// mergeable branch are not a complaint: a run started on pending checks
    /// would be fixing a verdict that has not arrived.
    pub fn of(status: &Status) -> Option<Self> {
        if !status.open() {
            return None;
        }
        match (status.checks, status.mergeable, &status.review) {
            (_, Mergeable::Conflicted, _) => Some(Self::Conflicted),
            (Checks::Failing, _, _) => Some(Self::Failing),
            (_, _, Some(review)) if review.objects() => Some(Self::Findings(review.clone())),
            _ => None,
        }
    }

    /// Why, in the words the run is asked to act on.
    pub fn reason(&self) -> String {
        match self {
            Self::Conflicted => "it conflicts with its base branch".to_string(),
            Self::Failing => "its checks are failing".to_string(),
            Self::Findings(review) => {
                format!("Zone's independent review of its head {}", review.found())
            }
        }
    }

    /// The findings the run is asked to address, one to a line.
    pub fn brief(&self) -> Option<String> {
        let Self::Findings(review) = self else {
            return None;
        };
        let mut brief = String::new();
        if let Some(summary) = review
            .summary
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            brief.push_str(summary.trim());
            brief.push('\n');
        }
        for finding in &review.findings {
            brief.push_str("\n- ");
            brief.push_str(&line(finding));
        }
        Some(brief.trim().to_string())
    }
}

/// One finding on a line: its severity, where it is, what is wrong and what to do.
pub fn line(finding: &Finding) -> String {
    let mut line = format!("**{}**", finding.severity);
    if let Some(file) = &finding.file {
        line.push_str(&format!(" `{file}"));
        if let Some(number) = finding.line {
            line.push_str(&format!(":{number}"));
        }
        line.push('`');
    }
    line.push_str(&format!(": {}", finding.title.trim()));
    let detail = finding.detail.trim();
    if !detail.is_empty() {
        line.push_str(&format!(". {detail}"));
    }
    line
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::db::chat_pull_request_reviews::{Phase, Verdict};
    use crate::services::chat::pull_request::{AutoMerge, State};

    fn status(checks: Checks, mergeable: Mergeable, review: Option<Review>) -> Status {
        Status {
            title: "A change".to_string(),
            state: State::Open,
            draft: false,
            additions: 1,
            deletions: 0,
            changed_files: 1,
            checks,
            mergeable,
            auto_merge: AutoMerge::unavailable(AutoMerge::UNREAD),
            draft_unavailable: None,
            merge_unavailable: None,
            threads: None,
            comments: None,
            review,
            observed_at: Utc::now(),
        }
    }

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

    fn objecting() -> Review {
        Review {
            phase: Phase::Reviewed,
            reviewer: Some("gemma3:27b".to_string()),
            verdict: Some(Verdict::RequestChanges),
            summary: Some("The total ignores tax.".to_string()),
            findings: vec![finding()],
            reason: None,
            reviewed_at: Some(Utc::now()),
        }
    }

    #[test]
    fn findings_on_a_passing_head_are_a_complaint_with_the_findings_as_its_brief() {
        let complaint = Complaint::of(&status(
            Checks::Passing,
            Mergeable::Clean,
            Some(objecting()),
        ))
        .expect("findings want fixing");

        assert_eq!(
            complaint.reason(),
            "Zone's independent review of its head found 1 finding"
        );
        let brief = complaint.brief().expect("the findings");
        assert!(brief.contains("The total ignores tax."), "{brief}");
        assert!(
            brief.contains("- **major** `src/cart.ts:3`: Tax is ignored. Add it to the total."),
            "{brief}"
        );
    }

    #[test]
    fn a_conflict_and_a_failing_check_outrank_the_review() {
        assert_eq!(
            Complaint::of(&status(
                Checks::Failing,
                Mergeable::Conflicted,
                Some(objecting())
            )),
            Some(Complaint::Conflicted)
        );
        assert_eq!(
            Complaint::of(&status(
                Checks::Failing,
                Mergeable::Unstable,
                Some(objecting())
            )),
            Some(Complaint::Failing)
        );
    }

    #[test]
    fn a_review_that_found_nothing_or_has_not_finished_is_no_complaint() {
        for review in [
            None,
            Some(Review::unreviewed()),
            Some(Review {
                phase: Phase::Reviewing,
                ..Review::unreviewed()
            }),
            Some(Review {
                phase: Phase::Failed,
                ..Review::unreviewed()
            }),
            Some(Review {
                phase: Phase::Reviewed,
                verdict: Some(Verdict::Approve),
                ..Review::unreviewed()
            }),
        ] {
            assert_eq!(
                Complaint::of(&status(Checks::Passing, Mergeable::Clean, review.clone())),
                None,
                "{review:?}"
            );
        }
    }

    #[test]
    fn a_closed_pull_request_is_never_a_complaint() {
        let mut closed = status(Checks::Failing, Mergeable::Conflicted, Some(objecting()));
        closed.state = State::Closed;
        assert_eq!(Complaint::of(&closed), None);
    }

    #[test]
    fn a_finding_without_a_place_is_still_one_line() {
        let finding = Finding {
            file: None,
            line: None,
            detail: String::new(),
            ..finding()
        };
        assert_eq!(line(&finding), "**major**: Tax is ignored");
    }
}
