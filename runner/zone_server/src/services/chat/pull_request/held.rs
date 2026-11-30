//! Auto-merge while Zone reviews every head.
//!
//! GitHub merges on its own as soon as the checks branch protection requires
//! pass, and Zone's review only starts after that, so GitHub's auto-merge
//! would merge a head nobody reviewed. With the review on, Zone holds the merge
//! itself instead: asking for auto-merge records that Zone should merge, and a
//! status read that finds the pull request ready, its head's review included,
//! merges it at the head it read. GitHub's own auto-merge found on a head that
//! has not cleared its review is turned off, and Zone holds the merge for it.

use uuid::Uuid;

use super::auto_merge::AutoMerge;
use super::changes;
use super::error::Error;
use super::open::Open;
use super::reviewer::PULL_REQUEST_REVIEW;
use super::status::Status;
use crate::db::chat_pull_requests::{self, PullRequestRow};
use crate::services::chat::notice;
use crate::state::AppState;

/// `status` with auto-merge as Zone offers it on `row`: held when Zone holds
/// the merge, and with only what also stops Zone merging it standing in the
/// way of asking for that. Zone merges through the merge API rather than
/// GitHub's auto-merge, so the repository's auto-merge setting and the token's
/// right to set it do not stand, and a head still held back by its review
/// cannot be merged now whatever GitHub says. Cancelling a merge Zone holds
/// needs nothing from GitHub, so nothing stands in its way.
pub fn present(mut status: Status, row: &PullRequestRow) -> Status {
    let Some(review) = &status.review else {
        return status;
    };
    let holding = !review.clears();
    status.auto_merge.held = row.auto_merge;
    if status.auto_merge.enabled {
        return status;
    }
    let stands = match status.auto_merge.unavailable.as_deref() {
        _ if status.auto_merge.held => false,
        Some(AutoMerge::MERGEABLE) => !holding,
        Some(AutoMerge::DRAFT | AutoMerge::SETTLED) => true,
        _ => false,
    };
    if !stands {
        status.auto_merge.unavailable = None;
    }
    status
}

/// Lets go of a merge Zone held for `row` once Zone no longer reviews every
/// head, and says so, so that turning the review back on never merges a pull
/// request on a wish nobody holds any more.
pub async fn forsake(state: &AppState, row: &mut PullRequestRow, status: &Status) {
    if state.config().auto.chat_review || !row.auto_merge {
        return;
    }
    match chat_pull_requests::set_auto_merge(state.db(), row.chat_id, row.id, false).await {
        Ok(Some(released)) => *row = released,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(pull_request = %row.id, %error, "could not let go of a merge Zone held");
            return;
        }
    }
    if status.open() {
        say(
            state,
            row,
            &format!(
                "Zone no longer holds the merge of {name}, since it no longer reviews every head. \
                 Turn on Merge when ready again to have GitHub merge it.",
                name = name(row),
            ),
        )
        .await;
    }
}

/// Why GitHub's own auto-merge has to come off `status`, if it does.
pub fn holding(status: &Status) -> Option<String> {
    if !status.open() || !status.auto_merge.enabled {
        return None;
    }
    status.review.as_ref().and_then(|review| review.holding())
}

/// `status` with GitHub's own auto-merge turned off when its head's review
/// holds it back, and Zone holding the merge in its place. One that could not
/// be turned off is left as GitHub reported it, for the next read to try again.
pub async fn hold(
    state: &AppState,
    workspace_id: Uuid,
    row: &mut PullRequestRow,
    mut status: Status,
) -> Status {
    let Some(reason) = holding(&status) else {
        return status;
    };
    let held = row.auto_merge;
    if let Err(error) = super::release(state, workspace_id, row).await {
        tracing::warn!(pull_request = %row.id, %error, "could not turn off auto-merge on a head its review holds back");
        return status;
    }
    match chat_pull_requests::set_auto_merge(state.db(), row.chat_id, row.id, true).await {
        Ok(Some(held)) => *row = held,
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(pull_request = %row.id, %error, "could not hold a pull request's merge for its review");
        }
    }
    status.auto_merge.enabled = false;
    status.auto_merge.held = row.auto_merge;
    if held {
        return status;
    }
    say(
        state,
        row,
        &format!(
            "Turned off GitHub's auto-merge on {name}, since GitHub would merge it as soon as its \
             checks pass. {reason} Zone merges it itself once its review of the head finds nothing \
             to change.",
            name = name(row),
        ),
    )
    .await;
    status
}

/// Has Zone merge `open`'s pull request once it is ready, or with `false`
/// leaves merging it to whoever does, turning GitHub's own auto-merge off with
/// it, or wherever it would merge a head the review has not cleared.
pub async fn set(
    state: &AppState,
    open: &Open,
    row: &PullRequestRow,
    enabled: bool,
) -> Result<(), Error> {
    if enabled && let Some(reason) = &open.status.auto_merge.unavailable {
        return Err(Error::Refused(reason.clone()));
    }
    chat_pull_requests::set_auto_merge(state.db(), row.chat_id, row.id, enabled)
        .await
        .map_err(|error| {
            tracing::error!(pull_request = %row.id, %error, "could not change auto-merge");
            Error::Unsaved
        })?
        .ok_or(Error::Unsaved)?;
    if open.status.auto_merge.enabled && (!enabled || holding(&open.status).is_some()) {
        changes::set_auto_merge(open, false).await?;
    }
    Ok(())
}

/// Merges `row` when Zone holds its merge and `status` reads it ready, its
/// head's review included, and says so in the chat. A merge GitHub refuses is
/// left for the next read, which finds the pull request as it then stands.
pub async fn merge(state: &AppState, workspace_id: Uuid, row: &PullRequestRow, status: &Status) {
    if !status.auto_merge.held || !status.ready_to_merge() {
        return;
    }
    match super::merge_reviewed(state, workspace_id, row).await {
        Ok(()) => {
            say(
                state,
                row,
                &format!(
                    "Merged {name}: its checks passed and its head is reviewed with nothing left \
                     to change.",
                    name = name(row),
                ),
            )
            .await;
        }
        Err(error) => {
            tracing::info!(pull_request = %row.id, %error, "a pull request Zone holds the merge of did not merge");
        }
    }
}

fn name(row: &PullRequestRow) -> String {
    format!(
        "[{owner}/{repo}#{number}]({url})",
        owner = row.owner,
        repo = row.repo,
        number = row.number,
        url = row.url,
    )
}

async fn say(state: &AppState, row: &PullRequestRow, content: &str) {
    let metadata = serde_json::json!({
        "source": PULL_REQUEST_REVIEW,
        "pull_request_id": row.id,
        "link": row.url,
    });
    if let Some(notice) = notice::post(state.db(), row.chat_id, content, metadata).await {
        notice.publish();
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::db::auto_projects::Finding;
    use crate::db::chat_pull_request_reviews::{Phase, Verdict};
    use crate::services::chat::pull_request::{Checks, Mergeable, Review, State};

    fn status(enabled: bool, unavailable: Option<&str>, review: Option<Review>) -> Status {
        Status {
            title: "A change".to_string(),
            state: State::Open,
            draft: false,
            additions: 1,
            deletions: 0,
            changed_files: 1,
            checks: Checks::Pending,
            mergeable: Mergeable::Blocked,
            auto_merge: AutoMerge {
                enabled,
                held: false,
                unavailable: unavailable.map(str::to_string),
            },
            draft_unavailable: None,
            merge_unavailable: None,
            threads: None,
            comments: None,
            review,
            observed_at: Utc::now(),
        }
    }

    fn objecting() -> Review {
        Review {
            phase: Phase::Reviewed,
            reviewer: Some("gemma3:27b".to_string()),
            verdict: Some(Verdict::RequestChanges),
            summary: None,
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

    fn cleared() -> Review {
        Review {
            phase: Phase::Bot,
            ..Review::unreviewed()
        }
    }

    fn row(auto_merge: bool) -> PullRequestRow {
        PullRequestRow {
            id: Uuid::new_v4(),
            chat_id: Uuid::new_v4(),
            provider: chat_pull_requests::GITHUB.to_string(),
            owner: "acme".to_string(),
            repo: "widgets".to_string(),
            number: 7,
            url: "https://github.com/acme/widgets/pull/7".to_string(),
            title: None,
            source_id: None,
            dismissed_at: None,
            created_at: Utc::now(),
            auto_fix: false,
            auto_fix_run_id: None,
            auto_fix_by: None,
            auto_fix_head: None,
            auto_merge,
            auto_fixing: false,
            offline: false,
        }
    }

    #[test]
    fn githubs_auto_merge_comes_off_a_head_with_findings_or_not_yet_reviewed() {
        assert_eq!(
            holding(&status(true, None, Some(objecting()))).as_deref(),
            Some("Zone's review of its head found 1 finding.")
        );
        assert_eq!(
            holding(&status(true, None, Some(Review::unreviewed()))).as_deref(),
            Some(Review::WAITING)
        );
    }

    #[test]
    fn githubs_auto_merge_stays_on_a_cleared_head_and_when_review_is_off() {
        assert_eq!(holding(&status(true, None, Some(cleared()))), None);
        assert_eq!(holding(&status(true, None, None)), None);
        assert_eq!(holding(&status(false, None, Some(objecting()))), None);
    }

    #[test]
    fn a_pull_request_with_findings_is_never_merged_by_zone() {
        let mut ready = status(false, None, Some(objecting()));
        ready.checks = Checks::Passing;
        ready.mergeable = Mergeable::Clean;
        ready.threads = Some(super::super::threads::Threads::default());
        let ready = present(ready, &row(true));

        assert!(ready.auto_merge.held);
        assert!(!ready.ready_to_merge(), "findings hold the merge back");
    }

    #[test]
    fn a_head_still_under_review_can_be_set_to_merge_though_github_could_merge_it_now() {
        for review in [Review::unreviewed(), objecting()] {
            let offered = present(
                status(false, Some(AutoMerge::MERGEABLE), Some(review)),
                &row(false),
            );
            assert_eq!(offered.auto_merge.unavailable, None);
        }
        let cleared = present(
            status(false, Some(AutoMerge::MERGEABLE), Some(cleared())),
            &row(false),
        );
        assert_eq!(
            cleared.auto_merge.unavailable.as_deref(),
            Some(AutoMerge::MERGEABLE),
            "a cleared head that can merge now is merged now"
        );
    }

    #[test]
    fn a_merge_zone_holds_can_always_be_cancelled() {
        for reason in [
            AutoMerge::MERGEABLE,
            AutoMerge::DRAFT,
            AutoMerge::NOT_ALLOWED,
        ] {
            let held = present(
                status(false, Some(reason), Some(Review::unreviewed())),
                &row(true),
            );
            assert_eq!(held.auto_merge.unavailable, None, "{reason}");
        }
    }

    #[test]
    fn what_stops_zone_merging_it_still_stands() {
        for reason in [AutoMerge::DRAFT, AutoMerge::SETTLED] {
            let offered = present(
                status(false, Some(reason), Some(Review::unreviewed())),
                &row(false),
            );
            assert_eq!(offered.auto_merge.unavailable.as_deref(), Some(reason));
        }
        for reason in [
            AutoMerge::NOT_ALLOWED,
            AutoMerge::FORBIDDEN,
            AutoMerge::UNREAD,
        ] {
            let offered = present(
                status(false, Some(reason), Some(Review::unreviewed())),
                &row(false),
            );
            assert_eq!(offered.auto_merge.unavailable, None, "{reason}");
        }
    }

    #[test]
    fn a_held_merge_reads_as_auto_merge_on() {
        let held = present(status(false, None, Some(Review::unreviewed())), &row(true));
        assert!(held.auto_merge.held);
        assert!(held.auto_merge.on());
    }

    #[test]
    fn with_review_off_auto_merge_is_githubs_alone() {
        let off = status(false, Some(AutoMerge::MERGEABLE), None);
        assert_eq!(present(off.clone(), &row(true)), off);
    }

    #[tokio::test]
    async fn turning_the_review_off_lets_go_of_a_merge_zone_held_and_says_so() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("isolated test database"),
        )
        .await
        .expect("the test database accepts connections");
        let chat = crate::db::chats::create_chat(&pool, None, "Changes", "qwen3:8b", false, true)
            .await
            .expect("a chat");
        let recorded = chat_pull_requests::record(
            &pool,
            &chat_pull_requests::NewPullRequest {
                chat_id: chat.id,
                owner: "acme",
                repo: "widgets",
                number: 7,
                url: "https://github.com/acme/widgets/pull/7",
                title: None,
                source_id: None,
                opened_by: None,
            },
        )
        .await
        .expect("the pull request");
        let mut held = chat_pull_requests::set_auto_merge(&pool, chat.id, recorded.id, true)
            .await
            .expect("the hold")
            .expect("the pull request");
        let mut config = crate::state::test_config();
        config.auto.chat_review = false;
        let state = AppState::new(config, pool.clone(), None);

        forsake(&state, &mut held, &status(false, None, None)).await;

        assert!(
            !held.auto_merge,
            "turning the review on again merges nothing"
        );
        let told: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM messages WHERE chat_id = $1 AND content LIKE 'Zone no longer holds%'",
        )
        .bind(chat.id)
        .fetch_one(&pool)
        .await
        .expect("the count");
        assert_eq!(told, 1);
    }
}
