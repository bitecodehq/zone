use chrono::{DateTime, Utc};
use serde::Serialize;

use super::auto_merge::AutoMerge;
use super::checks::Checks;
use super::mergeable::Mergeable;
use super::review::Review;
use super::state::State;
use super::threads::Threads;

/// A pull request as GitHub described it when last asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub title: String,
    pub state: State,
    pub draft: bool,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub checks: Checks,
    pub mergeable: Mergeable,
    pub auto_merge: AutoMerge,
    /// Why it cannot be moved between draft and ready for review, if it cannot.
    pub draft_unavailable: Option<String>,
    /// Why it cannot be merged now, if it cannot.
    pub merge_unavailable: Option<String>,
    /// Its review threads, settled or open alike, unless GitHub would not list
    /// them all.
    pub threads: Option<Threads>,
    /// How many comments its conversation carries, GitHub's bots included,
    /// unless GitHub could not be asked.
    pub comments: Option<u32>,
    /// Zone's independent review of its head, unless that is turned off or it
    /// is no longer open.
    pub review: Option<Review>,
    pub observed_at: DateTime<Utc>,
}

impl Status {
    pub fn open(&self) -> bool {
        self.state == State::Open
    }

    /// Whether this pull request could be merged as it stands: open and out of
    /// draft, every check passing, nothing in the way of the merge, no review
    /// thread left unresolved, and its head reviewed with nothing found.
    ///
    /// Every part of that has to have been read. Checks that could not be
    /// reached, or threads GitHub would not list in full, leave this false,
    /// because unread is not the same as clean.
    pub fn ready_to_merge(&self) -> bool {
        self.open()
            && !self.draft
            && self.checks == Checks::Passing
            && self.mergeable == Mergeable::Clean
            && self.threads.is_some_and(|threads| threads.open == 0)
            && self.review.as_ref().is_none_or(Review::clears)
    }

    /// This status with Zone's `review` of its head.
    pub fn reviewed(mut self, review: Option<Review>) -> Self {
        self.review = review;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::auto_projects::Finding;
    use crate::db::chat_pull_request_reviews::{Phase, Verdict};

    fn ready() -> Status {
        Status {
            title: "Add widgets".to_string(),
            state: State::Open,
            draft: false,
            additions: 10,
            deletions: 2,
            changed_files: 3,
            checks: Checks::Passing,
            mergeable: Mergeable::Clean,
            auto_merge: AutoMerge::unavailable(AutoMerge::UNREAD),
            draft_unavailable: None,
            merge_unavailable: None,
            threads: Some(Threads {
                open: 0,
                resolved: 4,
            }),
            comments: Some(2),
            review: None,
            observed_at: Utc::now(),
        }
    }

    #[test]
    fn passing_checks_a_clean_merge_and_no_open_threads_is_ready() {
        assert!(ready().ready_to_merge());
    }

    #[test]
    fn the_comment_count_never_decides_whether_it_is_ready_to_merge() {
        for comments in [None, Some(0), Some(2), Some(1000)] {
            assert!(
                Status {
                    comments,
                    ..ready()
                }
                .ready_to_merge(),
                "{comments:?} comments changed readiness"
            );
        }
    }

    #[test]
    fn anything_short_of_all_three_is_not_ready() {
        for (reason, status) in [
            (
                "a draft",
                Status {
                    draft: true,
                    ..ready()
                },
            ),
            (
                "checks still running",
                Status {
                    checks: Checks::Pending,
                    ..ready()
                },
            ),
            (
                "checks failing",
                Status {
                    checks: Checks::Failing,
                    ..ready()
                },
            ),
            (
                "no checks at all",
                Status {
                    checks: Checks::None,
                    ..ready()
                },
            ),
            (
                "merge conflicts",
                Status {
                    mergeable: Mergeable::Conflicted,
                    ..ready()
                },
            ),
            (
                "a blocked merge",
                Status {
                    mergeable: Mergeable::Blocked,
                    ..ready()
                },
            ),
            (
                "an open review thread",
                Status {
                    threads: Some(Threads {
                        open: 1,
                        resolved: 0,
                    }),
                    ..ready()
                },
            ),
            (
                "threads that could not be listed in full",
                Status {
                    threads: None,
                    ..ready()
                },
            ),
            (
                "already merged",
                Status {
                    state: State::Merged,
                    ..ready()
                },
            ),
            (
                "a head Zone has not reviewed",
                Status {
                    review: Some(Review::unreviewed()),
                    ..ready()
                },
            ),
            (
                "a head whose review found something",
                Status {
                    review: Some(objecting()),
                    ..ready()
                },
            ),
        ] {
            assert!(!status.ready_to_merge(), "{reason} read as ready to merge");
        }
    }

    fn objecting() -> Review {
        Review {
            phase: Phase::Reviewed,
            reviewer: Some("gemma3:27b".to_string()),
            verdict: Some(Verdict::RequestChanges),
            summary: Some("The total ignores tax.".to_string()),
            findings: vec![Finding {
                id: "r1-1".to_string(),
                severity: "major".to_string(),
                file: None,
                line: None,
                title: "Tax is ignored".to_string(),
                detail: String::new(),
                thread_id: None,
                reviewer: None,
            }],
            reason: None,
            reviewed_at: Some(Utc::now()),
        }
    }

    #[test]
    fn a_head_a_bot_reviewed_or_zone_approved_is_ready() {
        for phase in [Phase::Bot, Phase::Reviewed] {
            let review = Review {
                phase,
                verdict: Some(Verdict::Approve),
                ..Review::unreviewed()
            };
            assert!(
                Status {
                    review: Some(review),
                    ..ready()
                }
                .ready_to_merge(),
                "{phase:?}"
            );
        }
    }
}
